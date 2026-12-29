use crate::market::{MarketId, Origin, PerpIndex, Provenance, Source, SpotIndex, USDC};

use super::*;

const T: u64 = 1_798_551_899_454;

fn perp(index: u32, name: &str, sz: u8) -> Market {
    Market::perp(PerpIndex::new(0, index).unwrap(), name, sz).unwrap()
}

fn quote(feed: Feed, value: Value, height: u64, pinned: bool) -> Quote {
    let source = Source { height, time_ms: T + height, epoch: Some(0) };
    let origin = if pinned { Origin::Pinned(source) } else { Origin::Reported(source) };
    Quote { feed, value, provenance: Provenance { origin, execution: None, observed_ms: None } }
}

fn mark(market: &Market, price: u64) -> Quote {
    quote(Feed::mark(market).unwrap(), Value::Price(price), 10, true)
}

fn checks() -> Checks {
    Checks::new(Policy::new(2_000), Skew::SAME_SOURCE, Now::at(T + 500))
}

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[test]
fn markets_with_different_decimals_divide_exactly() {
    // BTC keeps one decimal, HYPE four, as on testnet.
    let pair = Pair::new(perp(3, "BTC", 5), perp(135, "HYPE", 2)).unwrap();
    let (btc, hype) = (mark(pair.base(), 481_480), mark(pair.quote(), 348_340));
    let rate = |round| pair.rate(&btc, &hype, &checks(), 8, round).unwrap().rate;
    assert_eq!(rate(Round::Down), dec("1382.21278061"), "48148 / 34.834");
    assert_eq!(rate(Round::Up), dec("1382.21278062"));
    let back = pair.clone().inverse();
    assert_eq!(back.symbol(), "HYPE/BTC");
    let whole = back.rate(&hype, &btc, &checks(), 18, Round::Down).unwrap();
    assert_eq!(whole.rate, dec("0.000723477610700340"));
    assert_eq!(whole.base.value, Value::Price(348_340), "both prices come with it");
}

#[test]
fn nearest_rounds_a_half_up() {
    let of = |a, b| ratio((a, 0), (b, 0), 0, Round::Nearest);
    assert_eq!((of(3, 2), of(4, 3), of(5, 3)), (Ok(dec("2")), Ok(dec("1")), Ok(dec("2"))));
}

#[test]
fn the_edges_of_the_numbers_are_errors_not_wrong_rates() {
    assert_eq!(ratio((0, 1), (5, 1), 8, Round::Down), Err(CrossError::Zero));
    assert_eq!(ratio((5, 1), (0, 1), 8, Round::Down), Err(CrossError::Zero), "no division by zero");
    assert_eq!(ratio((1, 8), (u64::MAX, 0), 18, Round::Down), Err(CrossError::RoundsToZero));
    assert_eq!(ratio((1, 8), (u64::MAX, 0), 18, Round::Up), Ok(dec("0.000000000000000001")));
    assert_eq!(ratio((u64::MAX, 0), (1, 8), 18, Round::Down), Err(CrossError::Overflow));
    assert_eq!(ratio((u64::MAX, 0), (1, 0), 18, Round::Down).unwrap(), dec("18446744073709551615"));
    assert_eq!(ratio((1, 0), (1, 0), 19, Round::Down), Err(CrossError::TooManyPlaces(19)));
}

/// Down and up hold the exact quotient between them, one step apart at most, over many sizes and
/// decimals; and a rate times its inverse is never above one when both are rounded down.
#[test]
fn rounding_holds_the_quotient_between_down_and_up() {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |most: u32| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> (state % 50)).max(1) % (1u64 << most) + 1
    };
    for round in 0..20_000u32 {
        let (a, b) = (next(40), next(40));
        let (da, db, places) = ((round % 9) as u8, (round / 9 % 9) as u8, round % 13);
        let (down, up) = (ratio((a, da), (b, db), places, Round::Down), ratio((a, da), (b, db), places, Round::Up));
        let units = |rate: Result<Dec, CrossError>| match rate {
            Ok(rate) => rate.units_at(places, Round::Down).unwrap(),
            Err(CrossError::RoundsToZero) => 0,
            Err(error) => panic!("{a} {b} {da} {db} {places}: {error}"),
        };
        let (down, up) = (units(down), units(up));
        // rate = a * 10^(places + db) / (b * 10^da)
        let ten = |power: u32| U256::ten_to(power).unwrap();
        let above = U256::from_u64(a).checked_mul(ten(places + u32::from(db))).unwrap();
        let below = U256::from_u64(b).checked_mul(ten(u32::from(da))).unwrap();
        let times = |units: i128| below.checked_mul(U256::from_u128(units.unsigned_abs())).unwrap();
        assert!(times(down) <= above && above <= times(up), "{a} {b} {da} {db} {places}");
        assert!((0..=1).contains(&(up - down)));
        let near = units(ratio((a, da), (b, db), places, Round::Nearest));
        assert!(near == down || near == up);
    }
}

#[test]
fn an_implied_book_is_worse_than_the_middle_on_both_sides() {
    let pair = Pair::new(perp(3, "BTC", 5), perp(135, "HYPE", 2)).unwrap();
    let book = |market: &Market, bid, ask| quote(Feed::Bbo(market.id), Value::Book { bid, ask }, 10, true);
    let (btc, hype) = (book(pair.base(), 481_170, 481_280), book(pair.quote(), 348_000, 349_000));
    let implied = pair.implied_book(&btc, &hype, &checks(), 4).unwrap();
    assert_eq!((implied.bid, implied.ask), (dec("1378.7106"), dec("1382.9886")));
    let empty = book(pair.quote(), 348_000, 0);
    assert_eq!(pair.implied_book(&btc, &empty, &checks(), 4), Err(CrossError::EmptySide));
    assert_eq!(pair.rate(&btc, &hype, &checks(), 4, Round::Down), Err(CrossError::NotAPrice));
    assert_eq!(pair.implied_book(&mark(pair.base(), 1), &hype, &checks(), 4), Err(CrossError::NotABook));
}

#[test]
fn each_leg_is_checked_and_then_the_two_together() {
    let pair = Pair::new(perp(3, "BTC", 5), perp(135, "HYPE", 2)).unwrap();
    let leg = |market: &Market, height, pinned| quote(Feed::mark(market).unwrap(), Value::Price(5), height, pinned);
    let rate = |base: &Quote, quote: &Quote, checks: &Checks| pair.rate(base, quote, checks, 2, Round::Down);
    let (btc, hype) = (leg(pair.base(), 10, true), leg(pair.quote(), 12, true));
    assert_eq!(rate(&btc, &hype, &checks()), Err(CrossError::Apart(Apart::TooFar { blocks: 2, ms: 2 })));
    let loose = Checks { skew: Skew::within(2, 2), ..checks() };
    let found = rate(&btc, &hype, &loose).unwrap();
    assert_eq!((found.spread.blocks, found.spread.proven), (2, true));
    let strict_base = Checks { base: Policy::new(480), ..loose };
    assert_eq!(rate(&btc, &hype, &strict_base), Err(CrossError::Base(Unfit::Old { age_ms: 490, max_ms: 480 })));
    let strict_quote = Checks { quote: Policy::new(480), ..loose };
    assert_eq!(rate(&btc, &hype, &strict_quote), Err(CrossError::Quote(Unfit::Old { age_ms: 488, max_ms: 480 })));
    assert_eq!(rate(&leg(pair.base(), 12, false), &hype, &checks()), Err(CrossError::Apart(Apart::NotProven)));
    let oracle = quote(Feed::oracle(pair.quote()).unwrap(), Value::Price(5), 10, true);
    assert_eq!(rate(&btc, &oracle, &checks()), Err(CrossError::DifferentKinds));
    assert_eq!(rate(&hype, &btc, &checks()), Err(CrossError::OtherMarket), "the wrong way round");
}

#[test]
fn only_markets_priced_in_one_token_make_a_pair() {
    let spot = |quote| Market::spot(SpotIndex::new(1035).unwrap(), "HYPE/X", 2, quote).unwrap();
    assert!(Pair::new(perp(3, "BTC", 5), spot(USDC)).is_ok(), "a perp's mark and a spot price");
    assert_eq!(Pair::new(perp(3, "BTC", 5), spot(235)), Err(CrossError::DifferentTokens(USDC, 235)));
    let hip3 = Market::perp(PerpIndex::new(2, 0).unwrap(), "unit:ES", 2).unwrap();
    assert_eq!(Pair::new(hip3.clone(), perp(3, "BTC", 5)), Err(CrossError::UnknownToken));
    assert!(Pair::new(hip3.quoted_in(USDC), perp(3, "BTC", 5)).is_ok());
    assert_eq!(Feed::mark(&spot(USDC)), None);
    assert!(matches!(spot(USDC).id, MarketId::Spot(_)));
}
