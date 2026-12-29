import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createPublicClient, custom, isAddressEqual, numberToHex } from 'viem';
import { el1read, el1write, gather, market } from '../dist/index.js';

const T = 1_798_551_899_454n;
const SOURCE = { height: 832_915_296n, timeMs: T, epoch: 0n };
const word = (value) => numberToHex(value, { size: 32 }).slice(2);
const words = (...values) => values.map(word).join('');
const record = (success, data) => `${word((success ? 1n << 128n : 0n) | BigInt(data.length / 2))}${data}`;
const health = (height, status = 0) => words(status, 0, 0, height, T, 0, 246, 0);
/** What one request answers: the state, the Elysium block and its time, then the feeds. */
const part = (block, ...feeds) =>
  `0x${[record(true, health(SOURCE.height + BigInt(block))), record(true, words(block)), record(true, words(T + 246n)), ...feeds].join('')}`;
const live = (...values) => record(true, words(...values));
const at = (...values) => record(true, words(32, values.length * 32, ...values));

/** A viem client that gets `answers` in turn. */
const node = (...answers) => {
  const asked = [];
  const request = async ({ params }) => (asked.push(params[0]), answers.shift());
  return Object.assign(createPublicClient({ transport: custom({ request }, { retryCount: 0 }) }), { asked });
};

const BTC = market.marketOf({ symbol: 'BTC', kind: 'perp', index: 3, szDecimals: 5 });
const HYPE = market.marketOf({ symbol: 'HYPE', kind: 'perp', index: 135, szDecimals: 2 });
const strict = { maxAgeMs: 2_000 };

test('prices at one block are proven to be from it', async () => {
  const client = node(`0x${health(SOURCE.height)}`, part(1, at(481_480), at(348_340)));
  const view = await market.prices(client, [market.mark(BTC), market.mark(HYPE), market.mark(BTC)]);
  assert.deepEqual([view.requests, client.asked.length, view.quotes.length], [2, 2, 2], 'a feed asked for twice is read once');
  assert.deepEqual(view.guarantees, { sameCall: true, sameElysiumBlock: true, sameSource: true });
  const { observedMs, ...quote } = market.quoteOf(view, market.mark(BTC));
  assert.equal(typeof observedMs, 'bigint');
  assert.deepEqual(quote, {
    feed: { kind: 'mark', perp: 3 }, pinned: true, source: SOURCE, execution: { block: 1n, timeMs: T + 246n }, price: 481_480n,
  });
  assert.equal(market.strict(view, strict).length, 2);
  assert.throws(() => market.strict(view, strict, { timeMs: T + 2_001n }), /mark 3: the source is 2001 ms old/);
  assert.throws(() => market.strict(view, { maxAgeMs: 2_000, maxBlocks: 0 }), /1 HyperCore blocks behind/);
  assert.equal(view.newest.height, SOURCE.height + 1n);
  const next = node(part(2, at(5)));
  assert.equal((await market.prices(next, [market.mark(BTC)], { at: view.newest })).requests, 1);
});

test('live prices only report a block, and one that fails leaves the others', async () => {
  const unavailable = record(false, `f879cf5f${word(2)}`);
  const feeds = [market.mark(BTC), { kind: 'mark', perp: 9_000 }, market.oracle(BTC), market.bbo(BTC)];
  const view = await market.prices(node(part(0, live(481_480), record(false, ''), unavailable, live(481_170, 481_280))), feeds, 'live');
  assert.equal(view.guarantees.sameSource, false);
  assert.deepEqual(view.failures.map(({ feed, refusal }) => [feed, refusal]), [
    [{ kind: 'mark', perp: 9_000 }, undefined],
    [{ kind: 'oracle', perp: 3 }, { kind: 'unavailable', reason: 2 }],
  ]);
  assert.throws(() => market.strict(view, { maxAgeMs: 2_000, allowLive: true }), /mark 9000: .*does not exist/);
  assert.deepEqual([market.bestEffort(view, strict).usable.length, market.bestEffort(view, { ...strict, allowLive: true }).usable.length], [0, 2]);
  const [, book] = view.quotes;
  assert.deepEqual([book.bid, book.ask, book.price], [481_170n, 481_280n, undefined]);
  assert.throws(() => market.spread(view.quotes, strict), /read live/);
  assert.equal(market.spread(view.quotes, { ...strict, allowLive: true }).proven, false);
});

const quote = (feed, price, height = 10n) => ({ feed, price, pinned: true, source: { height, timeMs: T + height, epoch: 0n } });
const NOW = { timeMs: T + 500n };

test('a cross rate is the one the crate gives', () => {
  const [btc, hype] = [{ market: BTC, quote: quote(market.mark(BTC), 481_480n) }, { market: HYPE, quote: quote(market.mark(HYPE), 348_340n) }];
  assert.equal(market.crossRate(btc, hype, strict, NOW), '1382.21278061');
  assert.equal(market.crossRate(btc, hype, strict, NOW, 8, 'up'), '1382.21278062');
  assert.equal(market.crossRate(hype, btc, strict, NOW, 18), '0.00072347761070034');
  const later = { market: HYPE, quote: quote(market.mark(HYPE), 348_340n, 12n) };
  assert.throws(() => market.crossRate(btc, later, strict, NOW), /2 HyperCore blocks and 2 ms apart/);
  assert.equal(market.crossRate(btc, later, { ...strict, skewBlocks: 2, skewMs: 2 }, NOW), '1382.21278061');
  assert.throws(() => market.crossRate(btc, { market: HYPE, quote: quote(market.mark(HYPE), 0n) }, strict, NOW), /price is 0/);
  assert.throws(() => market.crossRate(btc, { market: HYPE, quote: quote(market.oracle(HYPE), 5n) }, strict, NOW), /mark price and the other an oracle/);
  const other = market.marketOf({ symbol: 'unit:ES', kind: 'perp', index: 20_000, szDecimals: 2 });
  assert.equal(other.quoteToken, undefined);
  assert.throws(() => market.crossRate({ market: other, quote: quote(market.mark(other), 5n) }, btc, strict, NOW), /is not known/);
  const book = (of, bid, ask) => ({ market: of, quote: { feed: market.bbo(of), bid, ask, pinned: true, source: SOURCE } });
  assert.deepEqual(
    market.impliedBook(book(BTC, 481_170n, 481_280n), book(HYPE, 348_000n, 349_000n), strict, NOW, 4),
    { bid: '1378.7106', ask: '1382.9886' },
  );
});

test('prices and sizes convert exactly or say why not', () => {
  assert.deepEqual([BTC.pxDecimals, BTC.quoteToken, market.price(BTC, 481_481n), market.size(BTC, 50_000n)], [1, 0, '48148.1', '0.5']);
  assert.equal(market.rawPrice(BTC, '48148.1'), 481_481n);
  assert.throws(() => market.rawPrice(BTC, '48148.15'), /2 decimals; this market keeps 1/);
  assert.equal(market.rawPrice(BTC, '48148.15', 'up'), 481_482n);
  assert.throws(() => market.rawPrice(BTC, 48148.1), /not a string/);
  assert.equal(market.orderPrice(HYPE, '68.30249', 'down'), '68.302');
  const pair = market.marketOf({ symbol: 'HYPE/USDC', kind: 'spot', index: 1035, szDecimals: 2, quoteToken: 0 });
  assert.deepEqual([market.bbo(pair), market.spot(pair)], [{ kind: 'bbo', asset: 11_035 }, { kind: 'spot', spot: 1035 }]);
  assert.throws(() => market.mark(pair), /not a perp/);
  assert.throws(() => market.accessList([{ kind: 'spot', spot: '1' }]));
});

test('names, and the access list of feeds', async () => {
  const markets = new market.Markets([BTC, HYPE]).with([{ ...BTC, symbol: 'X', index: 7 }, { ...BTC, symbol: 'X', index: 8 }]);
  assert.equal(markets.perp('HYPE').index, 135);
  assert.throws(() => markets.perp('hype'), /no perp is named/);
  assert.throws(() => markets.perp('X'), /several markets: 7, 8/);
  const feeds = [market.mark(BTC), market.bbo(BTC), market.mark(BTC)];
  assert.deepEqual(market.accessList(feeds), el1read.accessList([el1read.markPx(3), el1read.bbo(3)]));
});

test('reads gathered in one call answer each for itself', () => {
  const read = gather([el1read.markPx(3), el1read.markPx(9_000), el1read.bbo(3)]);
  assert.equal(read.to, undefined);
  const answer = `0x${live(5)}${record(false, '')}${live(1, 2)}`;
  assert.deepEqual(read.decode(answer), [{ ok: true, value: 5n }, { ok: false, refusal: undefined }, { ok: true, value: { bid: 1n, ask: 2n } }]);
  assert.throws(() => read.decode(`0x${live(5)}`), /fewer/);
});

test('a cache goes by the age of the block', async () => {
  const cache = new market.Cache();
  const feed = market.mark(BTC);
  cache.keep({ quotes: [quote(feed, 5n)] });
  cache.keep({ quotes: [quote(feed, 4n, 9n)] });
  assert.equal(cache.get(feed, { maxAgeMs: 1_000 }, { timeMs: T + 1_010n }).price, 5n, 'not the older one');
  assert.deepEqual(cache.missing([feed, market.mark(HYPE)], { maxAgeMs: 1_000 }, { timeMs: T + 1_010n }), [market.mark(HYPE)]);
  assert.equal(cache.get(feed, { maxAgeMs: 1_000 }, { timeMs: T + 1_011n }), undefined);
});

test('a stream is compared at the same block', () => {
  const chain = [[100_000n, 100_010n], [100_050n, 100_060n]].map(([bid, ask], i) => ({ bid, ask, height: 10n + BigInt(i), timeMs: T + 50n * BigInt(i) }));
  const seen = { bid: 100_050n, ask: 100_060n, blockTimeMs: T + 50n, receivedMs: T + 400n };
  const report = market.reconcile(seen, chain);
  assert.deepEqual([report.status, report.basis, report.sample, report.deliveryMs, report.apartBps], ['equal', 'blockTime', chain[1], 350n, '0']);
  assert.deepEqual((({ status, why }) => [status, why])(market.reconcile({ ...seen, blockTimeMs: T + 51n }, chain)), ['notComparable', 'notYet']);
  const { blockTimeMs, ...unstamped } = seen;
  assert.deepEqual((({ status, basis }) => [status, basis])(market.reconcile(unstamped, chain)), ['seen', 'window']);
  assert.deepEqual(market.missed({ ...seen, bid: 100_000n, ask: 100_010n, blockTimeMs: T }, chain, 0), chain[1]);
  assert.equal(market.missed(seen, chain, 0), undefined);
});

test('real fill reports are signed by the agent of the receiver', async () => {
  const deliveries = JSON.parse(readFileSync(new URL('../../core/vectors/el1_fills.json', import.meta.url)));
  const fills = deliveries.flatMap(({ input }) => el1write.dispatchedFills(input, 99_801));
  assert.equal(fills.length, 2);
  for (const fill of fills) {
    assert.ok(isAddressEqual(await el1write.signer(fill), await el1write.agent(fill.receiver, fill.receiver, 0x6482)));
    assert.deepEqual(el1write.fillReport(fill.fill), fill.report);
  }
});
