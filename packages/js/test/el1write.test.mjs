import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { encodeAbiParameters, encodeFunctionData, isAddressEqual, keccak256, encodePacked, numberToHex, padHex, parseAbi, parseAbiParameters, stringToHex } from 'viem';
import { el1write } from '../dist/index.js';
import { address, byName, recorded, words } from './recorded.mjs';

const emitter = '0x33d185c9389587bd23a44d13e1f58270a4fff8f1';
const user = `0x${'07'.repeat(20)}`;
const zero = `0x${'00'.repeat(20)}`;
const deadline = 1_798_150_000_000n;
const long = { asset: 3, isBuy: true, price: '43600', size: '0.0005', tif: 'gtc', reduceOnly: false };
const close = { asset: 4, isBuy: false, price: '2000', size: '0.01', tif: 'ioc', reduceOnly: true, cloid: 9n };

test("batches are what the lane's own encoders make", () => {
  const modifies = [{ target: 5n, order: { ...long, cloid: 6n } }];
  const batches = {
    encodeBatchLimitOrder: { type: 'batchPlace', orders: [long, close] },
    encodeBatchLimitOrderDeadline: { type: 'batchPlace', orders: [long], expiresAfter: deadline },
    encodeBatchModify: { type: 'batchModify', modifies },
    encodeBatchModifyDeadline: { type: 'batchModify', modifies, expiresAfter: Number(deadline) },
    encodeBatchCancelByCloid: { type: 'batchCancelByCloid', orders: [{ asset: 3, cloid: 5n }, { asset: 4, cloid: 6n }] },
    encodeBatchCancelByOid: { type: 'batchCancelByOid', orders: [{ asset: 3, oid: 123 }, { asset: 4, oid: 124n }] },
  };
  for (const [encoder, action] of Object.entries(batches)) {
    assert.equal(el1write.payload(action), byName('writes', `lane ${encoder}`).decoded[0], encoder);
  }
});

const orderTypes = 'uint32, bool, uint64, uint64, bool, uint8, uint128';
const orderWords = [3, true, 4_360_000_000_000n, 50_000n, false, 2, 0n];
/** Each action with its id and its fields, for viem to encode. */
const actions = [
  [{ type: 'place', order: long }, 1, orderTypes, orderWords],
  [{ type: 'place', order: close }, 1, orderTypes, [4, false, 200_000_000_000n, 1_000_000n, true, 3, 9n]],
  [{ type: 'place', order: { ...long, tif: 'alo' } }, 1, orderTypes, orderWords.with(5, 1)],
  [{ type: 'usdClassTransfer', usd: 1_000_000, toPerp: true }, 7, 'uint64, bool', [1_000_000n, true]],
  [{ type: 'cancelByOid', asset: 3, oid: 1 }, 10, 'uint32, uint64', [3, 1n]],
  [{ type: 'cancelByCloid', asset: 3, cloid: 2n ** 127n }, 11, 'uint32, uint128', [3, 2n ** 127n]],
  [{ type: 'borrowLend', operation: 'withdraw', token: 0, wei: 1 }, 15, 'uint8, uint64, uint64', [1, 0n, 1n]],
  [{ type: 'setAbstraction', user, abstraction: 'unifiedAccount' }, 16, 'address, uint8', [user, 2]],
  [{ type: 'outcome', operation: 'mergeQuestion', question: 1, outcome: 5, wei: 1 }, 17, 'uint8, uint32, uint32, uint64', [2, 1, 5, 1n]],
  [{ type: 'modify', target: 5n, order: long }, 0x10000, `uint128, ${orderTypes}, uint64`, [5n, ...orderWords, 0n]],
  [{ type: 'modify', target: 5n, order: long, expiresAfter: deadline }, 0x10000, `uint128, ${orderTypes}, uint64`, [5n, ...orderWords, deadline]],
  [{ type: 'updateLeverage', asset: 3, isCross: true, leverage: 5 }, 0x10001, 'uint32, bool, uint32', [3, true, 5]],
  [{ type: 'updateIsolatedMargin', asset: 3, isBuy: true, add: false, usd: 1 }, 0x10002, 'uint32, bool, bool, uint64', [3, true, false, 1n]],
  [{ type: 'scheduleCancel' }, 0x10003, 'uint64', [0n]],
  [{ type: 'scheduleCancel', timeMs: deadline }, 0x10003, 'uint64', [deadline]],
  [{ type: 'subAccountTransfer', subAccount: user, deposit: true, usd: 1 }, 0x10004, 'address, bool, uint64', [user, true, 1n]],
  [{ type: 'subAccountSpotTransfer', subAccount: user, deposit: false, token: 2, wei: 1 }, 0x10005, 'address, bool, uint64, uint64', [user, false, 2n, 1n]],
  [{ type: 'createSubAccount', name: 'desk-1' }, 0x10006, 'bytes32', [stringToHex('desk-1', { size: 32 })]],
  [{ type: 'claimRewards' }, 0x10007, '', []],
  [{ type: 'setReferrer', code: 'DFU' }, 0x10008, 'bytes32', [stringToHex('DFU', { size: 32 })]],
  [{ type: 'toggleBigBlocks', enable: true }, 0x10009, 'bool', [true]],
  [{ type: 'agentSendAsset', destination: user, subAccount: zero, sourceDex: 0, destinationDex: 2 ** 32 - 1, token: 0, wei: 1 }, 0x1000a, 'address, address, uint32, uint32, uint64, uint64', [user, zero, 0, 2 ** 32 - 1, 0n, 1n]],
  [{ type: 'requestEvmContract', token: 5, contract: user, extraWeiDecimals: -2 }, 0x1000b, 'uint64, address, int8', [5n, user, -2]],
];

test('every other action is its id and its words, as viem encodes them', () => {
  for (const [action, id, types, values] of actions) {
    const fields = types ? encodeAbiParameters(parseAbiParameters(types), values).slice(2) : '';
    assert.equal(el1write.payload(action), `0x01${id.toString(16).padStart(6, '0')}${fields}`, JSON.stringify(action, (_, value) => String(value) === '[object Object]' ? value : String(value)));
  }
});

test('an action that is not what it says is refused', () => {
  const place = (change) => () => el1write.payload({ type: 'place', order: { ...long, ...change } });
  const { reduceOnly, ...without } = long;
  const refused = [
    [place({ price: 43600 }), /order: price: not a string/],
    [place({ size: '0.000000001' }), /more than 8 decimal places/],
    [place({ price: '0' }), /not a positive amount/],
    [place({ price: '-1' }), /not a positive amount/],
    [place({ price: '1e400' }), /price/],
    [place({ reduceOnly: 'true' }), /reduceOnly: not a boolean/],
    [place({ reduce_only: true }), /`reduce_only` is not a property here/],
    [() => el1write.payload({ type: 'place', order: without }), /reduceOnly: missing/],
    [place({ tif: 'GTC' }), /tif: not one of `alo` `gtc` `ioc`/],
    [() => el1write.payload({ type: 'place', ...long }), /order: missing/],
    [() => el1write.payload({ type: 'buy' }), /`buy` is not an action/],
    [() => el1write.payload({ type: 'cancelByOid', asset: 3, oid: 1, cloid: 2n }), /`cloid` is not a property here/],
    [() => el1write.payload({ type: 'batchPlace', orders: [] }), /a batch has 1 to 39 elements, not 0/],
    [() => el1write.payload({ type: 'batchPlace', orders: Array(40).fill(long) }), /not 40/],
    [() => el1write.payload({ type: 'batchPlace', orders: [long, { ...long, asset: -1 }] }), /orders\[1\]: asset: -1 is out of range/],
    [() => el1write.payload({ type: 'scheduleCancel', timeMs: 0 }), /a deadline of 0 means none/],
    [() => el1write.payload({ type: 'setReferrer', code: 'two words' }), /printable ASCII/],
    [() => el1write.payload(undefined), /action: not an object/],
  ];
  for (const [call, message] of refused) assert.throws(call, message);
});

const abi = parseAbi([
  'function emitIntent(bytes)',
  'function emitIntentWithOptions(bytes,(uint8,address,uint64,uint64,uint64,uint256,uint256,bool,uint8,uint64,uint64,uint8))',
  'function setLink(uint256)',
  'function advanceHighestR(uint32)',
  'function fundCallbacks(address)',
  'function withdrawCallbacks(uint256)',
  'function followOperator(uint64)',
  'function declareSubmitter(bytes32,uint64)',
]);
const data = (functionName, ...args) => encodeFunctionData({ abi, functionName, args }).toLowerCase();

test('transactions are what viem encodes', () => {
  const payload = el1write.payload({ type: 'place', order: long });
  const canonical = `0x${'3333'.padStart(40, '0')}`;
  const attested = `0x${'3334'.padStart(40, '0')}`;
  const registry = `0x${'3335'.padStart(40, '0')}`;
  const options = {
    confirmations: 1, callbackTo: emitter, callbackGasLimit: 200_000, callbackGasPrice: 100_000_000n, callbackPriorityFee: 3,
    maxVerdictFee: 2n ** 200n, maxFillFee: 5n, blocking: true, maxFills: 6, fillGasLimit: 7, minFillNotional: 8, addFills: 9,
  };
  const tuple = [1, emitter, 200_000n, 100_000_000n, 3n, 2n ** 200n, 5n, true, 6, 7n, 8n, 9];
  const link = { epoch: 1, highestR: 0x22ef, coreAccount: emitter };
  const calls = [
    [el1write.emitIntent(payload), canonical, data('emitIntent', payload), 0n],
    [el1write.emitIntent(payload, { lane: 'attested' }), attested, data('emitIntent', payload), 0n],
    [el1write.emitIntent(payload, { options, value: 10n }), canonical, data('emitIntentWithOptions', payload, tuple), 10n],
    [el1write.setLink(link), registry, data('setLink', (1n << 192n) | (0x22efn << 160n) | BigInt(emitter)), 0n],
    [el1write.setLink({ highestR: 1, coreAccount: user }), registry, data('setLink', (1n << 160n) | BigInt(user)), 0n],
    [el1write.advanceHighestR(8), registry, data('advanceHighestR', 8), 0n],
    [el1write.fundCallbacks(user, 5n), canonical, data('fundCallbacks', user), 5n],
    [el1write.withdrawCallbacks(5n, 'attested'), attested, data('withdrawCallbacks', 5n), 0n],
    [el1write.followOperator(7), canonical, data('followOperator', 7n), 0n],
    [el1write.revokeSubmitter(7), canonical, data('declareSubmitter', padHex('0x', { size: 32 }), 7n), 0n],
  ];
  for (const [call, to, calldata, value] of calls) assert.deepEqual(call, { to, data: calldata, value });
  assert.equal(el1write.reserve(options, 2), 2n ** 200n + 5n * (6n + 9n * 2n));
  assert.equal(el1write.laneAddress('attested'), attested);
  assert.throws(() => el1write.emitIntent(payload, { value: 1n }), /value: only with options/);
  assert.throws(() => el1write.emitIntent(payload, { options: { gasLimit: 1 } }), /`gasLimit` is not a property here/);
  assert.throws(() => el1write.emitIntent('payload'), /payload: not 0x hex/);
});

test('recorded reads of the registry and the lane', () => {
  const read = (name, make) => {
    const { to, data, answer } = byName('writes', name);
    const read = make(words(data));
    assert.deepEqual([read.to, read.data], [to, data], name);
    return read.decode(answer);
  };
  const said = (name) => byName('writes', name).decoded[0];
  assert.deepEqual(read('registry lanes()', () => el1write.lanes()), said('registry lanes()'));
  assert.ok(isAddressEqual(read('registry callbackCollector()', () => el1write.callbackCollector()), said('registry callbackCollector()')));
  assert.deepEqual(read('registry linkOf(address)', ([of]) => el1write.linkOf(address(of))), { epoch: 0, highestR: 0x7766, coreAccount: emitter });
  assert.equal(el1write.linkOf(user).decode(padHex('0x', { size: 32 })), undefined);
  assert.equal(read('registry isLane(address)', ([lane]) => el1write.isLane(address(lane))), true);
  assert.equal(read('registry minCallbackGas()', () => el1write.minCallbackGas()), 25_000n);
  assert.equal(read('registry maxCallbackGas()', () => el1write.maxCallbackGas()), 31_964_632n);
  assert.equal(read('registry minCallbackGasPrice()', () => el1write.minCallbackGasPrice()), 100_000_000n);
  assert.equal(read('registry fillCallbackCost(uint64,uint64)', ([gas, price]) => el1write.fillCallbackCost(gas, price)), 48_981_400_000_000n);
  const payloadIn = (data, at) => `0x${data.slice(10 + at * 64 + 64).slice(0, Number(BigInt(`0x${data.slice(10 + at * 64, 10 + at * 64 + 64)}`)) * 2)}`;
  const cost = 'registry callbackCostOf(bytes,uint64,uint64)';
  assert.equal(read(cost, ([, gas, price]) => el1write.callbackCost(payloadIn(byName('writes', cost).data, 3), gas, price)), 48_758_000_000_000n);
  const next = 'lane nextIntentId(address,bytes)';
  assert.equal(read(next, ([account]) => el1write.nextIntentId(address(account), payloadIn(byName('writes', next).data, 2))), said(next));
  assert.equal(read('lane submitterInForce(address)', ([of]) => el1write.submitterInForce(address(of))), said('lane submitterInForce(address)'));
  assert.equal(read('lane submitterOf(address)', ([of]) => el1write.submitters(address(of))).notBeforeParent, 0n);
  assert.equal(read('lane followsOperator(address)', ([of]) => el1write.followsOperator(address(of))), true);
  assert.equal(read('lane callbackBalanceOf(address)', ([of]) => el1write.callbackBalance(address(of))), 332_045_900_000_000n);
  assert.equal(read('lane callbackRefundableOf(address)', ([of]) => el1write.callbackRefundable(address(of))), 0n);
  assert.equal(el1write.laneError(byName('writes', 'lane emitIntent unlinked').answer).name, 'LinkNotSet');
});

test("a CoreAccount's agents", () => {
  for (const { name, to, data, answer, decoded } of recorded.accounts) {
    const isAgent = name.startsWith('agent');
    const read = isAgent ? el1write.agentOnChain(to, Number(name.split(' ')[1])) : el1write.accountState(to);
    assert.deepEqual([read.to, read.data], [to, data], name);
    const said = read.decode(answer);
    if (isAgent) assert.ok(isAddressEqual(said, decoded[0]), name);
    else assert.deepEqual([said.shard, said.epoch], [el1write.shard(to), 0], name);
  }
});

test("a mined order's intent, from its receipt", () => {
  const { logs, transactionHash } = recorded.receipts[0];
  const [placed, ...more] = el1write.intents(logs);
  assert.equal(more.length, 0);
  const { payload, id, submitter, ...rest } = placed;
  assert.deepEqual(rest, {
    lane: 'canonical', account: emitter, link: { epoch: 0, highestR: 0x22ef, coreAccount: emitter }, confirmations: 1,
    blocking: false, txHash: transactionHash, origin: '0x88fc30efa686b3eafd24362cc1a85dc8cb5fbc8c', nonce: 891n,
    actionId: 1, cloid: 0xaf26ad01ad6cfd797b4c8297a13e1e09n,
  });
  assert.equal(payload, el1write.payload({ type: 'place', order: { ...long, cloid: placed.cloid } }));
  assert.equal(el1write.cloidFor(id), placed.cloid);
  assert.equal(el1write.batchCloid(id, 1), BigInt(keccak256(encodePacked(['bytes32', 'uint32'], [id, 1])).slice(0, 34)));
  assert.deepEqual(el1write.intents(logs.map((log) => ({ ...log, address: user }))), [], 'logs of other contracts');
  const [canceled] = el1write.intents(recorded.receipts[1].logs);
  assert.equal(canceled.payload, el1write.payload({ type: 'cancelByCloid', asset: 3, cloid: placed.cloid }));
});

test("real answers are signed by the account's agent", async () => {
  const agents = Object.fromEntries(recorded.accounts.filter(({ name }) => name.startsWith('agent')).map(({ name, decoded }) => [name, decoded[0]]));
  const answers = recorded.callbacks.flatMap(({ input }) => el1write.dispatched(input, 99_801));
  assert.equal(answers.length, 5);
  for (const [at, answer] of answers.entries()) {
    assert.deepEqual([answer.receiver, answer.status, answer.isDead], [emitter, 'accepted', false]);
    assert.equal(await el1write.signer(answer), agents[at < 4 ? 'agent 0x22ef' : 'agent 0x7766']);
  }
  const [elsewhere] = el1write.dispatched(recorded.callbacks[0].input, 99_901);
  assert.notEqual(await el1write.signer(elsewhere), agents['agent 0x22ef'], 'signed for another chain');
});

test('the agent of an emitter is who signs its answers', async () => {
  const signed = JSON.parse(readFileSync(new URL('../../core/vectors/el1_agents.json', import.meta.url)));
  assert.equal(signed.length, 10);
  for (const { emitter, coreAccount, r, shard, agent } of signed) {
    assert.equal(el1write.shard(coreAccount), shard);
    assert.ok(isAddressEqual(await el1write.agent(emitter, coreAccount, r), agent), `shard ${shard}`);
  }
  await assert.rejects(el1write.agent('0x12', emitter, 0));
  await assert.rejects(el1write.agent(emitter, emitter, -1));
});

test('answers from calldata', () => {
  const hooks = parseAbi(['function onVerdict(bytes32,uint8,uint64,uint128,bytes)', 'function onBatchVerdict(bytes32,uint8,uint64,uint8[],uint128[],uint64[],uint128[],bytes)']);
  const intent = `0x${'ab'.repeat(32)}`;
  const signature = `0x${'11'.repeat(32)}${'22'.repeat(32)}1b`;
  const one = encodeFunctionData({ abi: hooks, functionName: 'onVerdict', args: [intent, 1, 826_750_029n, 50_000n, signature] });
  // Both digests as viem 2.38 computes them, from the crate's tests.
  assert.deepEqual(el1write.answer(emitter, one, 99_801), {
    receiver: emitter, intent, status: 'accepted', isDead: false, coreHeight: 826_750_029n, filledSz: 50_000n, signature,
    digest: '0x9b231b49d3715556cee614ee2680ecada8f86f6326e378d21b7f458a8441912c',
  });
  const many = encodeFunctionData({ abi: hooks, functionName: 'onBatchVerdict', args: [intent, 7, 826_750_029n, [1, 3, 2], [5n, 6n, 2n ** 100n + 9n], [7n, 0n, 8n], [0n, 0n, 50_000n], signature] });
  const batch = el1write.batchAnswer(emitter, many, 99_801);
  assert.equal(batch.digest, '0xad1116e9fca701f78a4cf240134698f310b67fc96fa724d2599d5470b8a9fc58');
  assert.deepEqual([batch.status, batch.elements.map(({ status }) => status)], ['partial', ['resting', 'error', 'filled']]);
  assert.deepEqual(batch.elements[2], { status: 'filled', key: 2n ** 100n + 9n, oid: 8n, filledSz: 50_000n });
  assert.throws(() => el1write.answer(emitter, many, 99_801), /onVerdict/);
});

test('a fill report', () => {
  const u64 = (value) => numberToHex(value, { size: 8 }).slice(2);
  const bytes = `0x02010205${'00000003'}${[11, 12, 4_360_000_000_000, 50_000, 60_000, 70_000].map(u64).join('')}${numberToHex(3n << 70n, { size: 16 }).slice(2)}${u64(1_798_145_277_091)}${u64(826_750_029)}${'09'.repeat(32)}`;
  assert.deepEqual(el1write.fillReport(bytes), {
    element: 2, seq: 258, isFinal: true, isCrossed: false, isTerminal: true, isStopped: false, step: 3, tid: 11n, oid: 12n,
    px: 4_360_000_000_000n, sz: 50_000n, orderCumSz: 60_000n, cumSz: 70_000n, cumQuote: 3n << 70n, timeMs: 1_798_145_277_091n,
    coreHeight: 826_750_029n, placedBy: `0x${'09'.repeat(32)}`,
  });
  assert.throws(() => el1write.fillReport(`${bytes}00`), /120 bytes/);
});
