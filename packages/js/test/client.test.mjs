import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createPublicClient, custom, encodeErrorResult, parseAbi } from 'viem';
import * as wasm from '../dist/wasm.js';
import { el1read, el1write, elysiumActions, gather, market, read } from '../dist/index.js';
import { byName } from './recorded.mjs';

/** A viem client whose node is `answer`. */
const clientOf = (answer) => createPublicClient({ transport: custom({ request: async ({ method, params }) => answer(method, params) }, { retryCount: 0 }) });

test('viem makes the call, at the latest block or the one asked for', async () => {
  const asked = [];
  const health = byName('reads', 'status');
  const client = clientOf((method, params) => (asked.push([method, ...params]), health.answer)).extend(elysiumActions);
  assert.equal((await client.read(el1read.health())).coreHeight, 826_750_177n);
  await read(client, el1read.markPx(3), { blockNumber: 16n }).catch(() => {});
  await read(client, el1read.markPx(3), { account: '0x33d185c9389587bd23a44d13e1f58270a4fff8f1' }).catch(() => {});
  await read(client, el1read.scan()).catch(() => {});
  assert.deepEqual([asked[0][0], asked[0][1].to, asked[0][1].data, asked[0][2]], ['eth_call', health.to, health.data, 'latest']);
  assert.equal(asked[1][2], '0x10');
  assert.equal(asked[2][1].from.toLowerCase(), '0x33d185c9389587bd23a44d13e1f58270a4fff8f1');
  assert.deepEqual([asked[3][1].to, asked[3][1].gas], [undefined, '0x2aea540']);
});

test('the reason of a revert is in the error viem throws', async () => {
  const revert = (errorName, ...args) => {
    const abi = parseAbi(['error EL1ReadUnavailable(uint8)', 'error LinkNotSet(address)']);
    return clientOf(() => {
      throw Object.assign(new Error('execution reverted'), { code: 3, data: encodeErrorResult({ abi, errorName, args }) });
    });
  };
  const error = await read(revert('EL1ReadUnavailable', 2), el1read.markPx(3)).catch((error) => error);
  assert.deepEqual(el1read.refusal(error), { kind: 'unavailable', reason: 2 });
  assert.equal(el1write.laneError(error), undefined);
  const lane = await revert('LinkNotSet', '0x33d185c9389587bd23a44d13e1f58270a4fff8f1').call(el1write.emitIntent('0x')).catch((error) => error);
  assert.equal(el1write.laneError(lane).name, 'LinkNotSet');
});

test('every read compiled in is exported, and the other way round', () => {
  const user = '0x33d185c9389587bd23a44d13e1f58270a4fff8f1';
  const candidates = [[], [3], [user], [user, 3], [user, user], [3, user], [user, 3, 3], [3, 'bids'], ['mark', 3, 1, 2], [3, 1, 2], ['0x01', 1, 1], [1, 1], [user, '0x01'], ['0x01']];
  const made = new Set();
  for (const module of [el1read, el1write]) {
    for (const make of Object.values(module)) {
      if (make === el1write.signer || make === el1write.agent) continue;
      for (const args of candidates) {
        try {
          const read = make(...args);
          if (typeof read?.decode === 'function') made.add(read.name);
        } catch {}
      }
    }
  }
  assert.deepEqual([...made].sort(), wasm.readNames().sort());
});

test('bad calls leave nothing behind for the good ones after them', async () => {
  const action = { type: 'cancelByCloid', asset: 3, cloid: 5n };
  const want = JSON.stringify([el1write.payload(action), el1read.markPx(3), wasm.readNames()]);
  const bad = [undefined, null, 0, 1.5, -1n, '', '0x', 'x', {}, [], () => {}, Symbol('s'), new Proxy({}, { get() { throw new Error('trap'); } })];
  let refused = 0;
  for (let round = 0; round < 30; round += 1) {
    for (const [name, call] of [...Object.entries(el1read), ...Object.entries(el1write), ...Object.entries(market), ['gather', gather]]) {
      for (const [at, one] of bad.entries()) {
        try {
          const made = call(one, bad[(at + round) % bad.length], bad[(at + 2 * round) % bad.length]);
          made?.catch?.(() => {});
          made?.decode?.(one);
        } catch (error) {
          assert.ok(!(error instanceof WebAssembly.RuntimeError), `${name}: ${error}`);
          refused += 1;
        }
      }
    }
    assert.equal(JSON.stringify([el1write.payload(action), el1read.markPx(3), wasm.readNames()]), want, `round ${round}`);
  }
  assert.ok(refused > 10_000);
});
