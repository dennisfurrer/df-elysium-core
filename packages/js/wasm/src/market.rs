//! `market`: batches of prices, what can be said of their source, and what follows from them. The rules
//! are the crate's; this only turns objects into its types and back.

use df_elysium_core::client::CallRequest;
use df_elysium_core::el1read::{self, Asset};
use df_elysium_core::market::{
    Batch, Checks, Consistency, Execution, Feed, FeedError, Market, MarketId, Now, Observation, Origin, Pair,
    PerpIndex, Policy, Provenance, Quote, Sample, Skew, Source, SpotIndex, Stamp, Value, View, Watch, reconcile,
};
use df_elysium_core::utils::{Dec, Round};
use js_sys::Array;
use wasm_bindgen::prelude::*;

use crate::argument::{Bad, FromJs, Properties, given};
use crate::read::request;
use crate::value::{Hex, ToJs, object, set};

/// The properties of `value`, read by `read`, and none besides.
fn all<T>(value: &JsValue, read: impl FnOnce(&mut Properties) -> Result<T, Bad>) -> Result<T, Bad> {
    let mut from = Properties::of(value)?;
    let found = read(&mut from)?;
    from.finish()?;
    Ok(found)
}

/// A list, each element of one type.
struct List<T>(Vec<T>);

impl<T: FromJs> FromJs for List<T> {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        let list: &Array = value.dyn_ref().ok_or_else(|| "not an array".to_owned())?;
        let read = |(at, value): (usize, JsValue)| T::from_js(&value).map_err(|bad| format!("[{at}]: {bad}"));
        list.iter().enumerate().map(read).collect::<Result<_, _>>().map(List)
    }
}

/// `None` for `undefined`.
struct Maybe<T>(Option<T>);

impl<T: FromJs> FromJs for Maybe<T> {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        if value.is_undefined() { Ok(Maybe(None)) } else { T::from_js(value).map(|value| Maybe(Some(value))) }
    }
}

fn perp(index: u32) -> Result<PerpIndex, Bad> {
    PerpIndex::from_id(index).ok_or_else(|| format!("{index} is not a perp index"))
}

fn spot(index: u32) -> Result<SpotIndex, Bad> {
    SpotIndex::new(index).ok_or_else(|| format!("{index} is not a spot index: leave out the 10,000 of its asset id"))
}

impl FromJs for Feed {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        all(value, |from| match from.required::<String>("kind")?.as_str() {
            "mark" => perp(from.required("perp")?).map(Feed::Mark),
            "oracle" => perp(from.required("perp")?).map(Feed::Oracle),
            "spot" => spot(from.required("spot")?).map(Feed::Spot),
            "bbo" => {
                let id: u32 = from.required("asset")?;
                let market = MarketId::from_asset(Asset::from_id(id));
                market.map(Feed::Bbo).ok_or_else(|| format!("{id} is not the asset id of a perp or a spot pair"))
            }
            other => Err(format!("kind: `{other}` is not one of `mark`, `oracle`, `spot`, `bbo`")),
        })
    }
}

impl ToJs for Feed {
    fn to_js(&self) -> JsValue {
        match self {
            Feed::Mark(perp) => object! { "kind": "mark", "perp": perp.id() },
            Feed::Oracle(perp) => object! { "kind": "oracle", "perp": perp.id() },
            Feed::Spot(spot) => object! { "kind": "spot", "spot": spot.id() },
            Feed::Bbo(market) => object! { "kind": "bbo", "asset": market.asset().map(|asset| asset.id()) },
        }
    }
}

impl FromJs for Source {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        all(value, |from| {
            Ok(Source {
                height: from.required("height")?,
                time_ms: from.required("timeMs")?,
                epoch: from.optional("epoch")?,
            })
        })
    }
}

impl ToJs for Source {
    fn to_js(&self) -> JsValue {
        object! { "height": self.height, "timeMs": self.time_ms, "epoch": self.epoch }
    }
}

impl FromJs for Execution {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        all(value, |from| Ok(Execution { block: from.required("block")?, time_ms: from.required("timeMs")? }))
    }
}

impl ToJs for Execution {
    fn to_js(&self) -> JsValue {
        object! { "block": self.block, "timeMs": self.time_ms }
    }
}

/// `price`, or `bid` and `ask`.
fn value(from: &mut Properties) -> Result<Value, Bad> {
    match (from.optional("price")?, from.optional("bid")?, from.optional("ask")?) {
        (Some(price), None, None) => Ok(Value::Price(price)),
        (None, Some(bid), Some(ask)) => Ok(Value::Book { bid, ask }),
        _ => Err("needs `price`, or `bid` and `ask`".to_owned()),
    }
}

fn set_value(object: &JsValue, value: Value) {
    let object = js_sys::Object::from(object.clone());
    match value {
        Value::Price(price) => set(&object, "price", &price.to_js()),
        Value::Book { bid, ask } => {
            set(&object, "bid", &bid.to_js());
            set(&object, "ask", &ask.to_js());
        }
    }
}

impl FromJs for Quote {
    fn from_js(js: &JsValue) -> Result<Self, Bad> {
        all(js, |from| {
            let origin = match (from.optional("source")?, from.required("pinned")?) {
                (Some(source), true) => Origin::Pinned(source),
                (Some(source), false) => Origin::Reported(source),
                (None, false) => Origin::Missing,
                (None, true) => return Err("a pinned price needs its `source`".to_owned()),
            };
            let (execution, observed_ms) = (from.optional("execution")?, from.optional("observedMs")?);
            let provenance = Provenance { origin, execution, observed_ms };
            Ok(Quote { feed: from.required("feed")?, value: value(from)?, provenance })
        })
    }
}

impl ToJs for Quote {
    fn to_js(&self) -> JsValue {
        let origin = self.provenance.origin;
        let object = object! {
            "feed": self.feed, "pinned": origin.pinned().is_some(), "source": origin.source(),
            "execution": self.provenance.execution, "observedMs": self.provenance.observed_ms,
        };
        set_value(&object, self.value);
        object
    }
}

impl FromJs for Now {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        all(value, |from| Ok(Now { time_ms: from.required("timeMs")?, newest: from.optional("newest")? }))
    }
}

/// What a check allows. Strict unless said otherwise: one HyperCore block, proven.
struct Limits {
    policy: Policy,
    skew: Skew,
}

impl FromJs for Limits {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        all(value, |from| {
            let mut policy = Policy::new(from.required("maxAgeMs")?);
            if let Some(blocks) = from.optional("maxBlocks")? {
                policy = policy.max_blocks(blocks);
            }
            if let Some(ms) = from.optional("maxAheadMs")? {
                policy = policy.max_ahead_ms(ms);
            }
            let (blocks, ms) = (from.optional("skewBlocks")?.unwrap_or(0), from.optional("skewMs")?.unwrap_or(0));
            let skew = Skew::within(blocks, ms);
            Ok(match from.optional("allowLive")?.unwrap_or(false) {
                true => Limits { policy, skew },
                false => Limits { policy: policy.pinned(), skew: skew.proven() },
            })
        })
    }
}

impl FromJs for Market {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        all(value, |from| {
            let (symbol, index, sz): (String, u32, u8) =
                (from.required("symbol")?, from.required("index")?, from.required("szDecimals")?);
            // Follows from the size's, so it is read only to be allowed.
            let _: Option<u8> = from.optional("pxDecimals")?;
            let quote: Option<u32> = from.optional("quoteToken")?;
            let market = match from.required::<String>("kind")?.as_str() {
                "perp" => Market::perp(perp(index)?, symbol, sz)
                    .map(|market| quote.map_or(market.clone(), |quote| market.quoted_in(quote))),
                "spot" => Market::spot(spot(index)?, symbol, sz, quote.ok_or("quoteToken: missing")?),
                other => return Err(format!("kind: `{other}` is not one of `perp`, `spot`")),
            };
            market.ok_or_else(|| format!("szDecimals: {sz} is more than this kind of market has"))
        })
    }
}

impl ToJs for Market {
    fn to_js(&self) -> JsValue {
        let (kind, index) = match self.id {
            MarketId::Perp(perp) => ("perp", perp.id()),
            MarketId::Spot(spot) => ("spot", spot.id()),
        };
        object! {
            "symbol": self.symbol, "kind": kind, "index": index, "szDecimals": self.sz_decimals,
            "pxDecimals": self.px_decimals(), "quoteToken": self.quote,
        }
    }
}

struct Rounding(Round);

impl FromJs for Rounding {
    fn from_js(value: &JsValue) -> Result<Self, Bad> {
        match value.as_string().as_deref() {
            Some("down") => Ok(Rounding(Round::Down)),
            Some("up") => Ok(Rounding(Round::Up)),
            Some("nearest") => Ok(Rounding(Round::Nearest)),
            _ => Err("not one of `down`, `up`, `nearest`".to_owned()),
        }
    }
}

fn why(error: impl std::fmt::Display) -> JsError {
    JsError::new(&error.to_string())
}

/// `calls` in one `eth_call`, each with its own gas.
#[wasm_bindgen]
pub fn gather(calls: JsValue) -> Result<JsValue, JsError> {
    struct Call(CallRequest);
    impl FromJs for Call {
        fn from_js(value: &JsValue) -> Result<Self, Bad> {
            // A read has other properties too, so these are not all.
            let mut from = Properties::of(value)?;
            Ok(Call(CallRequest::to(from.required("to")?, from.required::<Vec<u8>>("data")?)))
        }
    }
    let List(calls) = given::<List<Call>>("reads", &calls)?;
    let read =
        el1read::gather(calls.iter().map(|call| &call.0)).ok_or_else(|| JsError::new("too much for one call"))?;
    Ok(request(&read.call))
}

/// What each call of a [`gather`] answered.
#[wasm_bindgen]
pub fn gathered(answer: JsValue) -> Result<JsValue, JsError> {
    let read = el1read::gather([]).ok_or_else(|| JsError::new("nothing to read"))?;
    let outcomes = read.decode(&given::<Vec<u8>>("answer", &answer)?)?;
    let one = |outcome: &df_elysium_core::transfer::multicall::Outcome| {
        object! { "success": outcome.success, "data": Hex(&outcome.data) }
    };
    Ok(outcomes.iter().map(one).collect::<Array>().into())
}

fn batch(feeds: &JsValue, source: &JsValue) -> Result<(Batch, Option<Source>), JsError> {
    let List(feeds) = given::<List<Feed>>("feeds", feeds)?;
    let Maybe(source) = given::<Maybe<Source>>("source", source)?;
    let consistency = source.map_or(Consistency::Live, Consistency::At);
    Ok((Batch::new(consistency).feeds(feeds), source))
}

/// The `eth_call`s that read `feeds`, live or at `source`.
#[wasm_bindgen(js_name = marketCalls)]
pub fn market_calls(feeds: JsValue, source: JsValue) -> Result<JsValue, JsError> {
    let (batch, source) = batch(&feeds, &source)?;
    Ok(batch.parts(source).iter().map(|part| request(&part.read.call)).collect::<Array>().into())
}

/// What those calls answered.
#[wasm_bindgen(js_name = marketView)]
pub fn market_view(feeds: JsValue, source: JsValue, answers: JsValue) -> Result<JsValue, JsError> {
    let (batch, source) = batch(&feeds, &source)?;
    let List(answers) = given::<List<Vec<u8>>>("answers", &answers)?;
    let parts = batch.parts(source);
    if parts.is_empty() || parts.len() != answers.len() {
        return Err(JsError::new("one answer for each call, and at least one feed"));
    }
    let mut whole: Option<View> = None;
    for (part, answer) in parts.iter().zip(answers) {
        let view = part.view(&part.read.decode(&answer)?)?;
        whole = Some(match whole {
            Some(before) => before.join(view),
            None => view,
        });
    }
    let view = whole.ok_or_else(|| JsError::new("no answers"))?;
    let failure = |(feed, error): (Feed, &FeedError)| {
        let refusal = match error {
            FeedError::Refused(refusal) => Some(refusal.to_js()),
            _ => None,
        };
        object! { "feed": feed, "reason": error.to_string(), "refusal": refusal }
    };
    let (now, sure) = (view.now(), view.guarantees());
    Ok(object! {
        "quotes": view.quotes().map(ToJs::to_js).collect::<Vec<_>>(),
        "failures": view.failures().map(failure).collect::<Vec<_>>(),
        "health": view.health,
        "newest": view.newest,
        "now": object! { "timeMs": now.time_ms, "newest": now.newest },
        "guarantees": object! {
            "sameCall": sure.same_call, "sameElysiumBlock": sure.same_elysium_block, "sameSource": sure.same_source,
        },
    })
}

/// Why `quote` does not pass `limits` at `now`; `undefined` when it does.
#[wasm_bindgen]
pub fn unfit(quote: JsValue, limits: JsValue, now: JsValue) -> Result<JsValue, JsError> {
    let (quote, limits): (Quote, Limits) = (given("quote", &quote)?, given("limits", &limits)?);
    let checked = limits.policy.check(quote.provenance.origin, given("now", &now)?);
    Ok(checked.err().map(|unfit| unfit.to_string()).to_js())
}

/// How far apart the sources of `quotes` are, or an error when that is more than `limits` allow.
#[wasm_bindgen]
pub fn spread(quotes: JsValue, limits: JsValue) -> Result<JsValue, JsError> {
    let (List(quotes), limits): (List<Quote>, Limits) = (given("quotes", &quotes)?, given("limits", &limits)?);
    let spread = limits.skew.check(quotes.iter().map(|quote| quote.provenance.origin)).map_err(why)?;
    Ok(object! { "blocks": spread.blocks, "ms": spread.ms, "proven": spread.proven })
}

struct Legs {
    pair: Pair,
    base: Quote,
    quote: Quote,
    checks: Checks,
}

fn legs(base: &JsValue, quote: &JsValue, limits: &JsValue, now: &JsValue) -> Result<Legs, JsError> {
    struct Leg(Market, Quote);
    impl FromJs for Leg {
        fn from_js(value: &JsValue) -> Result<Self, Bad> {
            all(value, |from| Ok(Leg(from.required("market")?, from.required("quote")?)))
        }
    }
    let (Leg(base, a), Leg(quote, b)): (Leg, Leg) = (given("base", base)?, given("quote", quote)?);
    let limits: Limits = given("limits", limits)?;
    let checks = Checks::new(limits.policy, limits.skew, given("now", now)?);
    Ok(Legs { pair: Pair::new(base, quote).map_err(why)?, base: a, quote: b, checks })
}

/// `base` priced in `quote`, from a price of each.
#[wasm_bindgen(js_name = crossRate)]
pub fn cross_rate(
    base: JsValue,
    quote: JsValue,
    limits: JsValue,
    now: JsValue,
    places: JsValue,
    round: JsValue,
) -> Result<JsValue, JsError> {
    let legs = legs(&base, &quote, &limits, &now)?;
    let (places, Rounding(round)) = (given("places", &places)?, given("round", &round)?);
    let rate = legs.pair.rate(&legs.base, &legs.quote, &legs.checks, places, round).map_err(why)?;
    Ok(rate.rate.to_js())
}

/// The bid and ask the two books come to.
#[wasm_bindgen(js_name = impliedBook)]
pub fn implied_book(
    base: JsValue,
    quote: JsValue,
    limits: JsValue,
    now: JsValue,
    places: JsValue,
) -> Result<JsValue, JsError> {
    let legs = legs(&base, &quote, &limits, &now)?;
    let book = legs.pair.implied_book(&legs.base, &legs.quote, &legs.checks, given("places", &places)?).map_err(why)?;
    Ok(object! { "bid": book.bid, "ask": book.ask })
}

/// A market from its kind, index, name and decimals, with the rest filled in.
#[wasm_bindgen(js_name = marketOf)]
pub fn market_of(market: JsValue) -> Result<JsValue, JsError> {
    Ok(given::<Market>("market", &market)?.to_js())
}

/// An integer price or size of `market` as a person reads it.
#[wasm_bindgen(js_name = toDecimal)]
pub fn to_decimal(market: JsValue, raw: JsValue, size: JsValue) -> Result<JsValue, JsError> {
    let (market, raw): (Market, u64) = (given("market", &market)?, given("raw", &raw)?);
    Ok(if given("size", &size)? { market.size(raw) } else { market.price(raw) }.to_js())
}

/// A price or size as `market`'s integer: exact, or rounded when `round` says how.
#[wasm_bindgen(js_name = toRaw)]
pub fn to_raw(market: JsValue, value: JsValue, size: JsValue, round: JsValue) -> Result<JsValue, JsError> {
    let (market, value): (Market, Dec) = (given("market", &market)?, given("value", &value)?);
    let Maybe(round) = given::<Maybe<Rounding>>("round", &round)?;
    let raw = match (given("size", &size)?, round) {
        (true, None) => market.raw_size(value),
        (true, Some(Rounding(round))) => market.raw_size_rounded(value, round),
        (false, None) => market.raw_price(value),
        (false, Some(Rounding(round))) => market.raw_price_rounded(value, round),
    };
    Ok(raw.map_err(why)?.to_js())
}

/// The nearest price in the direction asked that HyperCore takes in an order.
#[wasm_bindgen(js_name = orderPrice)]
pub fn order_price(market: JsValue, price: JsValue, round: JsValue) -> Result<JsValue, JsError> {
    let (market, price): (Market, Dec) = (given("market", &market)?, given("price", &price)?);
    let Rounding(round) = given("round", &round)?;
    Ok(market.order_price(price, round).to_js())
}

impl FromJs for Observation {
    fn from_js(js: &JsValue) -> Result<Self, Bad> {
        all(js, |from| {
            let stamp = match (from.optional("height")?, from.optional("blockTimeMs")?) {
                (Some(height), None) => Stamp::Height(height),
                (None, Some(ms)) => Stamp::BlockTime(ms),
                (None, None) => Stamp::None,
                _ => return Err("`height` or `blockTimeMs`, not both".to_owned()),
            };
            Ok(Observation { value: value(from)?, stamp, received_ms: from.required("receivedMs")? })
        })
    }
}

/// A point of `priceRange` or `bboRange`: `value`, or `bid` and `ask`, with its block.
impl FromJs for Sample {
    fn from_js(js: &JsValue) -> Result<Self, Bad> {
        all(js, |from| {
            let value = match from.optional("value")? {
                Some(price) => Value::Price(price),
                None => Value::Book { bid: from.required("bid")?, ask: from.required("ask")? },
            };
            let source = Source { height: from.required("height")?, time_ms: from.required("timeMs")?, epoch: None };
            Ok(Sample { value, source })
        })
    }
}

impl ToJs for Sample {
    fn to_js(&self) -> JsValue {
        let object = object! { "height": self.source.height, "timeMs": self.source.time_ms };
        match self.value {
            Value::Price(price) => set(&js_sys::Object::from(object.clone()), "value", &price.to_js()),
            book => set_value(&object, book),
        }
        object
    }
}

/// Compares a stream's price with the chain's.
#[wasm_bindgen(js_name = reconcileWith)]
pub fn reconcile_with(seen: JsValue, chain: JsValue, tolerance: JsValue) -> Result<JsValue, JsError> {
    use df_elysium_core::market::{Basis, Status, Why};
    let (seen, List(chain)): (Observation, List<Sample>) = (given("seen", &seen)?, given("chain", &chain)?);
    let report = reconcile(&seen, &chain, given("toleranceBps", &tolerance)?);
    let (status, why) = match report.status {
        Status::Equal => ("equal", None),
        Status::Close => ("close", None),
        Status::Diverged => ("diverged", None),
        Status::Seen => ("seen", None),
        Status::NotSeen => ("notSeen", None),
        Status::NotComparable(why) => ("notComparable", Some(why)),
        _ => ("unknown", None),
    };
    let why = why.map(|why| match why {
        Why::NoSamples => "noSamples",
        Why::TooOld => "tooOld",
        Why::NotYet => "notYet",
        Why::NoSuchBlock => "noSuchBlock",
        Why::EmptySide => "emptySide",
        _ => "unknown",
    });
    let basis = report.basis.map(|basis| match basis {
        Basis::Height => "height",
        Basis::BlockTime => "blockTime",
        Basis::Window => "window",
    });
    Ok(object! {
        "status": status, "why": why, "basis": basis, "sample": report.sample, "apartBps": report.apart_bps,
        "behindChainMs": report.behind_chain_ms, "deliveryMs": report.delivery_ms,
    })
}

/// The first change on the chain after `last` that a stream should have sent by now.
#[wasm_bindgen]
pub fn missed(last: JsValue, chain: JsValue, grace_ms: JsValue) -> Result<JsValue, JsError> {
    let mut watch = Watch::new();
    watch.saw(given("last", &last)?);
    let List(chain) = given::<List<Sample>>("chain", &chain)?;
    Ok(watch.missed(&chain, given("graceMs", &grace_ms)?).to_js())
}
