import assert from 'node:assert/strict';
import { test } from 'node:test';
import { encodeAbiParameters, encodeErrorResult, parseAbi, parseAbiParameters } from 'viem';
import { el1read } from '../dist/index.js';
import { address, byName, expected, plain, recorded, words } from './recorded.mjs';

/** The read each recorded call makes. */
const reads = {
  l2Book: ([asset, side, page]) => el1read.l2Book(Number(asset), ['bids', 'asks'][side], page),
  l2BookInfo: ([asset]) => el1read.l2BookInfo(Number(asset)),
  userFillsInfo: ([user]) => el1read.userFillsInfo(address(user)),
  userFills: ([user, page]) => el1read.userFills(address(user), page),
  userTwapSliceFills: ([user, page]) => el1read.userTwapSliceFills(address(user), page),
  fillsAnchor: () => el1read.fillsAnchor(),
  userOrderStatusesInfo: ([user]) => el1read.userOrderStatusesInfo(address(user)),
  userOrderStatuses: ([user, page]) => el1read.userOrderStatuses(address(user), page),
  orderStatusesAnchor: () => el1read.orderStatusesAnchor(),
  openOrders: ([user, asset, limit]) => el1read.openOrders(address(user), Number(asset), Number(limit)),
  userOpenOrders: ([user, start, limit]) => el1read.userOpenOrders(address(user), Number(start), Number(limit)),
  orderByCloid: ([user, asset, cloid]) => el1read.orderByCloid(address(user), Number(asset), cloid),
  orderStatusByOid: ([user, oid]) => el1read.orderStatusByOid(address(user), oid),
  orderStatusByCloid: ([user, cloid]) => el1read.orderStatusByCloid(address(user), cloid),
  priceRange: ([kind, index, from, to]) =>
    el1read.priceRange(['mark', 'oracle', 'spot'][kind], Number(index), from, to),
  bboRange: ([asset, from, to]) => el1read.bboRange(Number(asset), from, to),
  fundingRate: ([perp]) => el1read.fundingRate(Number(perp)),
  fundingInfo: ([perp]) => el1read.fundingInfo(Number(perp)),
  fundingHistory: ([perp, page]) => el1read.fundingHistory(Number(perp), page),
  fundingAnchor: () => el1read.fundingAnchor(),
  coreBlock: ([ago]) => el1read.coreBlock(ago),
  coreBlockAt: ([height]) => el1read.coreBlockAt(height),
  requireLive: ([age]) => el1read.requireLive(age),
  blockTimeMs: () => el1read.blockTimeMs(),
  readCost: ([read, input, output]) => el1read.readCost(address(read), input, output),
  status: () => el1read.health(),
};

test('every recorded read makes the same call and reads the same answer', () => {
  let count = 0;
  for (const { name, to, data, answer, decoded, reverted } of recorded.reads) {
    if (name.startsWith('at ')) continue;
    const read = reads[name.split(' ')[0]](words(data));
    assert.equal(read.to, to, name);
    assert.equal(read.data, data, name);
    if (reverted) continue;
    const said = read.decode(answer);
    if (name.startsWith('orderStatusBy')) {
      assert.deepEqual([said !== undefined, String(said)], [decoded[0], String(decoded[1])], name);
    } else {
      const mine = typeof said === 'object' && !Array.isArray(said) ? plain(said) : [plain(said)];
      assert.deepEqual(mine, expected(decoded, mine), name);
    }
    count += 1;
  }
  assert.equal(count, 30);
});

test('a price at an earlier height', () => {
  const mark = byName('reads', 'at markPx');
  const bbo = byName('reads', 'at bbo');
  const height = words(mark.data)[1];
  assert.deepEqual([el1read.markPxAt(3, height).data, el1read.markPxAt(3, height).to], [mark.data, mark.to]);
  assert.equal(el1read.markPxAt(3, height).decode(mark.answer), 0x761ban);
  assert.equal(el1read.bboAt(3, words(bbo.data)[1]).data, bbo.data);
  assert.deepEqual(el1read.bboAt(3, 1).decode(bbo.answer), { bid: 0x761ban, ask: 0x76228n });
});

// HyperEVM's reads, against viem's own encoder and the types of L1Read.sol.
const user = '0xfc1e58db628f96f05938a0982577d445c4a301d2';
const other = '0x582528641b1eb420c57a335a747b374cd36d885d';
const position = '(int64 szi, uint64 entryNtl, int64 isolatedRawUsd, uint32 leverage, bool isIsolated)';
const hyperevm = [
  [0x801, el1read.spotBalance(user, 5), 'address, uint64', [user, 5n], '(uint64 total, uint64 hold, uint64 entryNtl)', { total: 1n, hold: 2n, entryNtl: 3n }],
  [0x802, el1read.userVaultEquity(user, other), 'address, address', [user, other], '(uint64 equity, uint64 lockedUntilTimestamp)', { equity: 2n ** 64n - 1n, lockedUntilTimestamp: 7n }],
  [0x803, el1read.withdrawable(user), 'address', [user], 'uint64', 12345678901234n],
  [0x804, el1read.delegations(user), 'address', [user], '(address validator, uint64 amount, uint64 lockedUntilTimestamp)[]', [{ validator: other, amount: 1n, lockedUntilTimestamp: 2n }]],
  [0x805, el1read.delegatorSummary(user), 'address', [user], '(uint64 delegated, uint64 undelegated, uint64 totalPendingWithdrawal, uint64 nPendingWithdrawals)', { delegated: 1n, undelegated: 2n, totalPendingWithdrawal: 3n, nPendingWithdrawals: 4n }],
  [0x806, el1read.markPx(3), 'uint32', [3], 'uint64', 484282n],
  [0x807, el1read.oraclePx(3), 'uint32', [3], 'uint64', 484283n],
  [0x808, el1read.spotPx(107), 'uint32', [107], 'uint64', 1n],
  [0x809, el1read.height(), '', [], 'uint64', 826750177n],
  [0x80a, el1read.perpAssetInfo(3), 'uint32', [3], '(string coin, uint32 marginTableId, uint8 szDecimals, uint8 maxLeverage, bool onlyIsolated)', { coin: 'BTC', marginTableId: 56, szDecimals: 5, maxLeverage: 40, onlyIsolated: false }],
  [0x80b, el1read.spotInfo(1), 'uint32', [1], '(string name, uint64[2] tokens)', { name: 'PURR/USDC', tokens: [1n, 0n] }],
  [0x80c, el1read.tokenInfo(1), 'uint32', [1], '(string name, uint64[] spots, uint64 deployerTradingFeeShare, address deployer, address evmContract, uint8 szDecimals, uint8 weiDecimals, int8 evmExtraWeiDecimals)', { name: 'HYPE', spots: [1n, 2n], deployerTradingFeeShare: 3n, deployer: user, evmContract: other, szDecimals: 2, weiDecimals: 8, evmExtraWeiDecimals: -2 }],
  [0x80d, el1read.tokenSupply(1), 'uint32', [1], '(uint64 maxSupply, uint64 totalSupply, uint64 circulatingSupply, uint64 futureEmissions, (address user, uint64 balance)[] nonCirculatingUserBalances)', { maxSupply: 1n, totalSupply: 2n, circulatingSupply: 3n, futureEmissions: 4n, nonCirculatingUserBalances: [{ user, balance: 5n }] }],
  [0x80e, el1read.bbo(3), 'uint32', [3], '(uint64 bid, uint64 ask)', { bid: 483770n, ask: 483880n }],
  [0x80f, el1read.accountMarginSummary(0, user), 'uint32, address', [0, user], '(int64 accountValue, uint64 marginUsed, uint64 ntlPos, int64 rawUsd)', { accountValue: -5n, marginUsed: 1n, ntlPos: 2n, rawUsd: -(2n ** 63n) }],
  [0x810, el1read.coreUserExists(user), 'address', [user], 'bool', true],
  [0x811, el1read.borrowLendUserState(user, 0), 'address, uint64', [user, 0n], '((uint64 basis, uint64 value) borrow, (uint64 basis, uint64 value) supply)', { borrow: { basis: 1n, value: 2n }, supply: { basis: 3n, value: 4n } }],
  [0x812, el1read.borrowLendReserveState(0), 'uint64', [0n], '(uint64 borrowYearlyRateBps, uint64 supplyYearlyRateBps, uint64 balance, uint64 utilizationBps, uint64 oraclePx, uint64 ltvBps, uint64 totalSupplied, uint64 totalBorrowed)', { borrowYearlyRateBps: 1n, supplyYearlyRateBps: 2n, balance: 3n, utilizationBps: 4n, oraclePx: 5n, ltvBps: 6n, totalSupplied: 7n, totalBorrowed: 8n }],
  [0x813, el1read.position(user, 110_003), 'address, uint32', [user, 110_003], position, { szi: -5000n, entryNtl: 6n, isolatedRawUsd: -7n, leverage: 4, isIsolated: true }],
];
const encode = (types, values) => (types ? encodeAbiParameters(parseAbiParameters(types), values) : '0x');

test("HyperEVM's reads encode and decode as viem does", () => {
  for (const [at, read, args, values, returns, answer] of hyperevm) {
    assert.equal(read.to, `0x${at.toString(16).padStart(40, '0')}`, read.name);
    assert.equal(read.data, encode(args, values).toLowerCase(), read.name);
    assert.deepEqual(read.decode(encode(returns, [answer])), answer, read.name);
  }
  const outcome = el1read.outcomeStatus(9);
  const answer = (status) => outcome.decode(encode('uint8, uint64, uint32', [status, 5n, 2]));
  assert.deepEqual(answer(2), { status: 'settled', settledValue: 5n, question: 2 });
  assert.equal(answer(9).status, 9, 'a code without a name stays a number');
});

test('health says whether to act', () => {
  const health = el1read.health().decode(byName('reads', 'status').answer);
  assert.deepEqual([health.status, health.reason, health.coreAgeMs], ['live', 'none', 322n]);
  assert.deepEqual([el1read.isLive(health, 2_000), el1read.isLive(health, 321n)], [true, false]);
  assert.equal(el1read.isLive({ ...health, status: 'lagging' }, 2_000), false);
  assert.equal(el1read.isLive({ ...health, coreHeight: 0n }, 2_000), false);
});

test('no funding payment is undefined, not zero', () => {
  assert.equal(el1read.fundingRate(3).decode(`0x${'00'.repeat(96)}`), undefined);
});

test("the access list is the node's", () => {
  // eth_createAccessList's own answer, as the crate's test has it.
  const margin = el1read.accountMarginSummary(0, user);
  const list = el1read.accessList([
    margin, el1read.position(user, 3), el1read.markPx(3), el1read.markPx(4), el1read.accountMarginSummary(0, other),
    margin, el1read.withdrawable(user), el1read.height(), el1read.health(),
  ]);
  assert.deepEqual(list.map((item) => [item.address.slice(-3), item.storageKeys.length]), [['803', 1], ['806', 2], ['e16', 9]]);
  assert.equal(list[1].storageKeys[1], `0x${'4'.padStart(64, '0')}`);
  assert.equal(list[2].storageKeys[3], '0x01000f0040000000000000000000000000000000000000000000000000000000');
  assert.deepEqual(el1read.accessList([]), []);
  const perps = Array.from({ length: 33 }, (_, perp) => el1read.markPx(perp));
  assert.equal(el1read.accessList(perps.slice(1)).length, 1);
  assert.throws(() => el1read.accessList(perps), /33 different reads; a transaction declares at most 32/);
  const books = Array.from({ length: 9 }, (_, asset) => el1read.l2BookInfo(asset));
  assert.throws(() => el1read.accessList(books), /9 heavy reads/);
  assert.deepEqual([margin, books[0], el1read.height(), { to: user }].map((read) => el1read.tier(read.to)), ['fast', 'heavy', 'free', undefined]);
});

test('refusals', () => {
  const abi = parseAbi(['error EL1ReadUnavailable(uint8)', 'error NotLive(uint8,uint64)', 'error NotPinned()', 'error NotAvailable(uint64)']);
  const refused = (errorName, args) => el1read.refusal(encodeErrorResult({ abi, errorName, args }));
  assert.deepEqual(refused('EL1ReadUnavailable', [2]), { kind: 'unavailable', reason: 2 });
  assert.deepEqual(refused('NotLive', [1, 40_000n]), { kind: 'notLive', status: 'lagging', ageMs: 40_000n });
  assert.deepEqual(refused('NotAvailable', [7n]), { kind: 'notAvailable', at: 7n });
  assert.deepEqual(refused('NotPinned', []), { kind: 'notPinned' });
  assert.equal(el1read.refusal(byName('reads', 'coreBlock too far').answer).kind, 'notAvailable');
  assert.equal(el1read.refusal(byName('reads', 'requireLive refused').answer).kind, 'notLive');
  for (const nothing of ['0x', '0x12345678', undefined, null, new Error('fetch failed'), {}]) assert.equal(el1read.refusal(nothing), undefined);
});

test('prices and asset ids', () => {
  assert.deepEqual([el1read.perpPrice(484282n, 5), el1read.perpPrice(484282n, 6), el1read.perpPrice(1n, 7)], ['48428.2', '484282', undefined]);
  assert.equal(el1read.spotPrice(123456789n, 2), '123.456789');
  assert.deepEqual([el1read.perpAsset(3), el1read.perpAsset(10_001)], [3, 110_001]);
});

test('a scan runs as init code and lists every address', () => {
  const scan = el1read.scan('0x01');
  assert.deepEqual([scan.to, scan.gas, scan.data.endsWith('01')], [undefined, 45_000_000n, true]);
  const answer = Buffer.alloc(256 * 96);
  answer[9 * 96 + 15] = 1;
  answer[9 * 96 + 31] = 32;
  const all = scan.decode(`0x${answer.toString('hex')}`);
  assert.equal(all.length, 256);
  assert.deepEqual(all[9], { address: `0x${'809'.padStart(40, '0')}`, success: true, size: 32n, data: `0x${'00'.repeat(32)}`, unavailable: undefined });
});

test('arguments of the wrong kind are refused, never converted', () => {
  const refused = [
    [() => el1read.markPx(1.5), /perp: not a whole number/],
    [() => el1read.markPx(-1), /perp: -1 is out of range/],
    [() => el1read.markPx(2 ** 32), /out of range/],
    [() => el1read.markPx('3'), /perp: not a bigint or a whole number/],
    [() => el1read.markPx(), /perp: not a bigint/],
    [() => el1read.userFills(user, 2 ** 53), /page: not a whole number, or too large/],
    [() => el1read.position('0x12', 3), /user: `0x12` is not a 20-byte hex address/],
    [() => el1read.l2Book(3, 'bid'), /side: not one of `bids` `asks`/],
    [() => el1read.markPx(3).decode('0x12'), /./],
  ];
  for (const [call, message] of refused) assert.throws(call, message);
  assert.equal(el1read.userFills(user, 2n ** 53n).data, `0x${'0'.repeat(24)}${user.slice(2)}${(2n ** 53n).toString(16).padStart(64, '0')}`);
});
