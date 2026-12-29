import type { Hex } from 'viem';
import { refusal, type Refusal } from './el1read.js';
import type { Read } from './read.js';
import * as wasm from './wasm.js';

/** What one read of a {@link gather} answered. No `refusal`: it does not exist, or the node did not say. */
export type Gathered<T> = { ok: true; value: T } | { ok: false; refusal?: Refusal };

type Values<R extends readonly Read<unknown>[]> = { -readonly [K in keyof R]: R[K] extends Read<infer T> ? Gathered<T> : never };

/**
 * Many reads in one `eth_call`, each with a limit on its gas, so that one HyperCore refuses costs the
 * others nothing. Through a multicall, three unknown assets make the whole call run out of gas. 128 live
 * reads at most, 16 of them heavy, and 24,576 bytes of answers.
 */
export function gather<const R extends readonly Read<unknown>[]>(reads: R): Read<Values<R>> {
  const list = [...reads];
  const call = wasm.gather(list.map(({ to, data }) => ({ to, data }))) as { data: Hex; gas: bigint };
  return {
    name: 'gather',
    ...call,
    decode: (answer) => {
      const outcomes = wasm.gathered(answer) as { success: boolean; data: Hex }[];
      if (outcomes.length !== list.length) throw new Error('the node answered fewer reads than it was asked');
      return outcomes.map(({ success, data }, at) =>
        success ? { ok: true, value: list[at]!.decode(data) } : { ok: false, refusal: refusal(data) },
      ) as Values<R>;
    },
  };
}
