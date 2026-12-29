/**
 * HyperCore prices for more than one market at a time, each with its source. **Testnet only.**
 *
 * Prices of one `eth_call`, multicall included, can be from different HyperCore blocks: near the head a
 * node answers with live data. {@link prices} with `'sameSource'` reads every price at one block. In a
 * transaction, a contract's reads are all from the block's pin.
 *
 * The rules are those of the Rust crate's `market`, compiled in.
 */
import type { AccessList, Client, Hex } from 'viem';
import { call } from 'viem/actions';
import { accessList as declare, health, perpAssetInfo, spotInfo, tokenInfo, type Health, type Integer, type Refusal } from './el1read.js';
import { gather, type Gathered } from './gather.js';
import { read, type Read } from './read.js';
import * as wasm from './wasm.js';

/** One price of one market. `asset` is a unified asset id, `spot` a pair's index without the 10,000. */
export type Feed =
  | { kind: 'mark'; perp: number }
  | { kind: 'oracle'; perp: number }
  | { kind: 'spot'; spot: number }
  | { kind: 'bbo'; asset: number };

/** A HyperCore block: where a price is from. Heights of two epochs do not compare. */
export type Source = { height: bigint; timeMs: bigint; epoch?: bigint };

export type Quote = {
  feed: Feed;
  /** Read at `source`, so certainly from it. If `false`, `source` is only what the same call reported. */
  pinned: boolean;
  source?: Source;
  /** The Elysium block the call ran in. It does not say how old the price is. */
  execution?: { block: bigint; timeMs: bigint };
  /** When the answer got here, by this program's clock. No check uses it. */
  observedMs?: bigint;
  /** The market's integer, of `mark`, `oracle` and `spot`. {@link price} scales it. */
  price?: bigint;
  /** Of `bbo`: `0n` when nobody quotes the side. */
  bid?: bigint;
  ask?: bigint;
};

/** What a check compares with: a clock that keeps going, and for `maxBlocks` the newest HyperCore block. */
export type Now = { timeMs: bigint; newest?: Source };

export type View = {
  quotes: Quote[];
  /** The feeds without a price. One that fails does not affect the others. */
  failures: { feed: Feed; reason: string; refusal?: Refusal }[];
  health: Health;
  /** The newest HyperCore block, for the next `prices`: `{ at: view.newest }` saves a request. */
  newest?: Source;
  /** The Elysium block's time and `newest`: how fresh the prices were when the call ran. */
  now: Now;
  /** Three separate things. Only `sameSource` means that the prices are from one HyperCore block. */
  guarantees: { sameCall: boolean; sameElysiumBlock: boolean; sameSource: boolean };
  /** How many requests it took. */
  requests: number;
};

/**
 * - `'sameSource'`: every price from one HyperCore block. 16 a request, and one more to find the block.
 * - `{ at }`: from this block, one of the latest 100.
 * - `'live'`: whatever the node has, 128 a request. The prices can be from different blocks.
 */
export type Consistency = 'sameSource' | 'live' | { at: Source };

const newestOf = ({ coreHeight, coreTimeMs, epoch }: Health): Source => {
  if (coreHeight === 0n) throw new Error('no HyperCore block is pinned');
  return { height: coreHeight, timeMs: coreTimeMs, epoch };
};

/** Reads `feeds`, each once. viem's transport retries when the node says there were too many requests. */
export async function prices(client: Client, feeds: readonly Feed[], consistency: Consistency = 'sameSource'): Promise<View> {
  const list = [...feeds];
  const source =
    consistency === 'live' ? undefined : consistency === 'sameSource' ? newestOf(await read(client, health())) : consistency.at;
  const calls = wasm.marketCalls(list, source) as { data: Hex; gas: bigint }[];
  const answers: Hex[] = [];
  for (const one of calls) {
    answers.push((await call(client, one as Parameters<typeof call>[1])).data ?? '0x');
  }
  const view = wasm.marketView(list, source, answers) as Omit<View, 'requests'>;
  const observedMs = BigInt(Date.now());
  for (const quote of view.quotes) quote.observedMs = observedMs;
  return { ...view, requests: calls.length + (consistency === 'sameSource' ? 1 : 0) };
}

/** What a check allows. Without more than `maxAgeMs`: prices proven to be from one HyperCore block. */
export type Limits = {
  /** The most time from the price's HyperCore block to now. */
  maxAgeMs: Integer;
  /** The most HyperCore blocks behind the newest one. */
  maxBlocks?: Integer;
  /** How far the source may be ahead of the clock. 1,000 when not given. */
  maxAheadMs?: Integer;
  /** How far apart the prices may be, both 0 when not given. */
  skewBlocks?: Integer;
  skewMs?: Integer;
  /** Take live prices too. The limits then hold for the blocks the calls reported, not for the prices. */
  allowLive?: boolean;
};

/** Every price of `view`, or an error when one is missing, too old or from another block, or the data is not live. */
export function strict(view: View, limits: Limits, now: Now = view.now): Quote[] {
  if (view.health.status !== 'live') throw new Error(`the HyperCore data is ${view.health.status}`);
  const [failed] = view.failures;
  if (failed) throw new Error(`${nameOf(failed.feed)}: ${failed.reason}`);
  for (const quote of view.quotes) {
    const why = unfit(quote, limits, now);
    if (why) throw new Error(`${nameOf(quote.feed)}: ${why}`);
  }
  spread(view.quotes, limits);
  return view.quotes;
}

/** The prices that pass on their own, and why each other feed did not. It does not compare them with each other. */
export function bestEffort(view: View, limits: Limits, now: Now = view.now) {
  const usable: Quote[] = [];
  const rest: { feed: Feed; reason: string }[] = view.failures.map(({ feed, reason }) => ({ feed, reason }));
  for (const quote of view.quotes) {
    const reason = unfit(quote, limits, now);
    if (reason) rest.push({ feed: quote.feed, reason });
    else usable.push(quote);
  }
  return { usable, rest };
}

/** Why a price does not pass at `now`; `undefined` when it does. */
export const unfit = (quote: Quote, limits: Limits, now: Now) => wasm.unfit(quote, limits, now) as string | undefined;

/** How far apart prices are. Throws when that is more than `limits` allow. */
export const spread = (quotes: readonly Quote[], limits: Limits) =>
  wasm.spread([...quotes], limits) as { blocks: bigint; ms: bigint; proven: boolean };

const keyOf = (feed: Feed) => `${feed.kind}:${'perp' in feed ? feed.perp : 'spot' in feed ? feed.spot : feed.asset}`;
const nameOf = (feed: Feed) => keyOf(feed).replace(':', ' ');
const same = (a: Feed, b: Feed) => keyOf(a) === keyOf(b);

/** The price of `feed` in a view, `undefined` when it has none. */
export const quoteOf = (view: Pick<View, 'quotes'>, feed: Feed) => view.quotes.find((quote) => same(quote.feed, feed));

const liveRead = (feed: Feed) =>
  (wasm.readCall as (name: string, args: unknown[]) => Pick<Read<unknown>, 'to' | 'data'>)(
    { mark: 'markPx', oracle: 'oraclePx', spot: 'spotPx', bbo: 'bbo' }[feed.kind],
    ['perp' in feed ? feed.perp : 'spot' in feed ? feed.spot : feed.asset],
  );
/** What a transaction declares when its contract reads these feeds. Throws when that is too much for one. */
export const accessList = (feeds: readonly Feed[]): AccessList => declare(feeds.map(liveRead));

// Markets

export type Market = {
  /** `BTC`, `test:ABC` on a HIP-3 dex, or `HYPE/USDC` for a spot pair. */
  symbol: string;
  kind: 'perp' | 'spot';
  /** What reads take: `dex * 10000 + index` of a perp, or a spot pair's index. */
  index: number;
  szDecimals: number;
  pxDecimals: number;
  /** The token its prices are in, 0 for USDC. Not known for a HIP-3 dex: set it yourself. */
  quoteToken?: number;
};
/** A market from what you know of it. A perp of dex 0 is priced in USDC. */
export const marketOf = (of: Omit<Market, 'pxDecimals'>) => wasm.marketOf(of) as Market;

const needs = (market: Market, kind: Market['kind']) => {
  if (market.kind !== kind) throw new Error(`${market.symbol} is not a ${kind}`);
  return market.index;
};
export const mark = (market: Market): Feed => ({ kind: 'mark', perp: needs(market, 'perp') });
export const oracle = (market: Market): Feed => ({ kind: 'oracle', perp: needs(market, 'perp') });
export const spot = (market: Market): Feed => ({ kind: 'spot', spot: needs(market, 'spot') });
export const bbo = (market: Market): Feed => ({
  kind: 'bbo',
  asset: market.kind === 'spot' ? 10_000 + market.index : (wasm.perpAsset(market.index) as number),
});

export type Rounding = 'down' | 'up' | 'nearest';
/** An integer price as a person reads it, exactly. */
export const price = (market: Market, raw: Integer) => wasm.toDecimal(market, raw, false) as string;
/** An integer size as a person reads it, exactly. */
export const size = (market: Market, raw: Integer) => wasm.toDecimal(market, raw, true) as string;
/** A price as the market's integer. One with too many decimals throws, unless `round` says what to do. */
export const rawPrice = (market: Market, price: string, round?: Rounding) => wasm.toRaw(market, price, false, round) as bigint;
export const rawSize = (market: Market, size: string, round?: Rounding) => wasm.toRaw(market, size, true, round) as bigint;
/** The nearest price in this direction that HyperCore takes in an order: five digits, or a whole number. */
export const orderPrice = (market: Market, price: string, round: Rounding) => wasm.orderPrice(market, price, round) as string;

/**
 * Markets by name. An index is only good on the network it was read on: BTC is perp 3 on testnet and
 * perp 0 on mainnet.
 */
export class Markets {
  readonly #all: Market[];
  constructor(markets: Iterable<Market> = []) {
    this.#all = [...markets];
  }
  perp(symbol: string): Market {
    return this.#find('perp', symbol);
  }
  /** By the names of its tokens: `HYPE/USDC`. */
  spot(symbol: string): Market {
    return this.#find('spot', symbol);
  }
  /** These and the others. */
  with(others: Iterable<Market>): Markets {
    return new Markets([...this.#all, ...others]);
  }
  [Symbol.iterator](): Iterator<Market> {
    return this.#all[Symbol.iterator]();
  }
  #find(kind: Market['kind'], symbol: string): Market {
    const found = this.#all.filter((one) => one.kind === kind && one.symbol === symbol);
    const [one] = found;
    if (!one) throw new Error(`no ${kind} is named ${symbol}`);
    // Spot tokens can share a name.
    if (new Set(found.map(({ index }) => index)).size > 1) {
      throw new Error(`${symbol} is the name of several markets: ${found.map(({ index }) => index).join(', ')}`);
    }
    return one;
  }
}

/** Reads names in few requests, halving one whose answer is longer than the node allows. */
async function named<T>(client: Client, reads: Read<T>[]): Promise<Gathered<T>[]> {
  if (reads.length === 0) return [];
  const halves = async (at: number) => [...(await named(client, reads.slice(0, at))), ...(await named(client, reads.slice(at)))];
  if (reads.length > 64) return halves(64);
  try {
    return (await read(client, gather(reads))) as Gathered<T>[];
  } catch (error) {
    if (reads.length > 1 && String(error).includes('max code size')) return halves(reads.length >> 1);
    throw error;
  }
}

/** Every perp of a dex, 0 being HyperCore's own. */
export async function loadPerps(client: Client, dex = 0): Promise<Markets> {
  const markets: Market[] = [];
  for (let first = 0; first < 10_000; first += 64) {
    const ids = Array.from({ length: Math.min(64, 10_000 - first) }, (_, at) => dex * 10_000 + first + at);
    const infos = await named(client, ids.map((id) => perpAssetInfo(id)));
    const end = infos.findIndex((info) => !info.ok);
    if (end >= 0 && infos.slice(end).some((info) => info.ok)) {
      throw new Error(`the node answered nothing for perp ${ids[end]}, but did for later ones; try again`);
    }
    infos.forEach((info, at) => {
      if (info.ok) markets.push(marketOf({ symbol: info.value.coin, kind: 'perp', index: ids[at]!, szDecimals: info.value.szDecimals }));
    });
    if (end >= 0) break;
  }
  return new Markets(markets);
}

/** These spot pairs, named by their tokens. One that does not exist is left out. */
export async function loadSpot(client: Client, pairs: readonly number[]): Promise<Markets> {
  const infos = await named(client, pairs.map((pair) => spotInfo(pair)));
  const ids = [...new Set(infos.flatMap((info) => (info.ok ? info.value.tokens.map(Number) : [])))];
  const tokens = new Map((await named(client, ids.map((id) => tokenInfo(id)))).map((info, at) => [ids[at], info]));
  return new Markets(
    infos.flatMap((info, at) => {
      if (!info.ok) return [];
      const [base, quote] = info.value.tokens.map((token) => tokens.get(Number(token)));
      if (!base?.ok || !quote?.ok) return [];
      const symbol = `${base.value.name}/${quote.value.name}`;
      return marketOf({ symbol, kind: 'spot', index: pairs[at]!, szDecimals: base.value.szDecimals, quoteToken: Number(info.value.tokens[1]) });
    }),
  );
}

// Cross rates

/** A market and its price. */
export type Leg = { market: Market; quote: Quote };
/**
 * `base` priced in `quote`, such as BTC/HYPE, from two prices of the same kind and in the same token. A
 * **reference**: nobody has to trade at it. For the inverse, swap the legs.
 */
export const crossRate = (base: Leg, quote: Leg, limits: Limits, now: Now, places = 8, round: Rounding = 'down') =>
  wasm.crossRate(base, quote, limits, now, places, round) as string;
/**
 * The bid and ask that the best of two books come to, the bid rounded down and the ask up. Trading there
 * takes two orders that can fill apart, for no more than the size at the top, and fees come on top.
 */
export const impliedBook = (base: Leg, quote: Leg, limits: Limits, now: Now, places = 8) =>
  wasm.impliedBook(base, quote, limits, now, places) as { bid: string; ask: string };

// Fewer requests

/** The newest price of each feed, given out only while its HyperCore block is young enough. */
export class Cache {
  readonly #quotes = new Map<string, Quote>();
  /** Keeps a view's prices, but for those older than what it has and those without a source. */
  keep(view: Pick<View, 'quotes'>): void {
    for (const quote of view.quotes) {
      const held = this.#quotes.get(keyOf(quote.feed))?.source;
      if (!quote.source || (held && held.epoch === quote.source.epoch && held.height > quote.source.height)) continue;
      this.#quotes.set(keyOf(quote.feed), quote);
    }
  }
  get(feed: Feed, limits: Limits, now: Now): Quote | undefined {
    const quote = this.#quotes.get(keyOf(feed));
    return quote && unfit(quote, limits, now) === undefined ? quote : undefined;
  }
  /** The feeds that {@link get} has no price for. */
  missing(feeds: readonly Feed[], limits: Limits, now: Now): Feed[] {
    return feeds.filter((feed) => !this.get(feed, limits, now));
  }
}

// Streams

/**
 * A price from a stream, in the market's integers. Give the HyperCore block if the message has it:
 * Hyperliquid's `bbo` and `l2Book` carry its time as `time`. `activeAssetCtx` and `allMids` carry neither.
 */
export type Observation = ({ price: bigint } | { bid: bigint; ask: bigint }) & {
  height?: Integer;
  blockTimeMs?: Integer;
  /** When it arrived, by this program's clock. */
  receivedMs: Integer;
};
/** A point of `el1read.priceRange` or `el1read.bboRange`. */
export type Sample = ({ value: bigint } | { bid: bigint; ask: bigint }) & { height: bigint; timeMs: bigint };

export type Report = {
  /**
   * `equal`, `close` within the tolerance, or `diverged`: compared at the same block. Without a block,
   * `seen` or `notSeen` among the samples, which is not a match.
   */
  status: 'equal' | 'close' | 'diverged' | 'seen' | 'notSeen' | 'notComparable' | 'unknown';
  /** Why there was nothing to compare with. `notYet`: read the chain again. */
  why?: 'noSamples' | 'tooOld' | 'notYet' | 'noSuchBlock' | 'emptySide' | 'unknown';
  basis?: 'height' | 'blockTime' | 'window';
  sample?: Sample;
  /** Hundredths of a percent of the chain's price; of a book, the worse side. */
  apartBps?: string;
  behindChainMs?: bigint;
  /** From the block to the arrival. Two clocks are in it. */
  deliveryMs?: bigint;
};
/** Compares a stream's price with the chain's, oldest first, at the same HyperCore block. */
export const reconcile = (seen: Observation, chain: readonly Sample[], toleranceBps = '1') =>
  wasm.reconcileWith(seen, [...chain], toleranceBps) as Report;
/** The chain's first change after `last` that is `graceMs` old by now, so the stream should have sent it. */
export const missed = (last: Observation, chain: readonly Sample[], graceMs: Integer) =>
  wasm.missed(last, [...chain], graceMs) as Sample | undefined;
