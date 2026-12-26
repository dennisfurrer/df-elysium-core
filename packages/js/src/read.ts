import type { Address, BlockTag, Client, Hex } from 'viem';
import { call } from 'viem/actions';
import * as wasm from './wasm.js';

/** A read: the `eth_call` that makes it, and how its answer reads. */
export type Read<T> = {
  readonly name: string;
  /** Missing on `scan`, which runs as init code. */
  readonly to?: Address;
  readonly data: Hex;
  /** The gas the call asks for, when the node's default is not enough. */
  readonly gas?: bigint;
  decode(answer: Hex): T;
};

/** @internal */
export function make<T>(name: string, ...args: unknown[]): Read<T> {
  const call = wasm.readCall(name, args) as Pick<Read<T>, 'to' | 'data' | 'gas'>;
  return { name, ...call, decode: (answer) => wasm.readAnswer(name, answer) as T };
}

/** The block to read at, and who the call says it is from. */
export type ReadOptions = { account?: Address } & (
  | { blockNumber?: bigint; blockTag?: undefined }
  | { blockNumber?: undefined; blockTag?: BlockTag }
);

/**
 * Makes a read, at the latest block unless `options` says otherwise. EL1Read answers for recent blocks
 * only: more than four back, most reads are refused.
 */
export async function read<T>(client: Client, read: Read<T>, options: ReadOptions = {}): Promise<T> {
  const { to, data, gas } = read;
  const answer = await call(client, { to, data, gas, ...options } as Parameters<typeof call>[1]);
  return read.decode(answer.data ?? '0x');
}

/** `client.read(...)`: `createPublicClient({ ... }).extend(elysiumActions)`. */
export const elysiumActions = (client: Client) => ({
  read: <T>(what: Read<T>, options?: ReadOptions): Promise<T> => read(client, what, options),
});

/** @internal The data a call reverted with, from the error viem throws or as hex. */
export function revertData(error: unknown): Hex | undefined {
  if (typeof error === 'string') return error as Hex;
  for (let at = error as Record<string, unknown> | undefined; at && typeof at === 'object'; at = at.cause as typeof at) {
    const data = (at.data as { data?: unknown } | undefined)?.data ?? at.data;
    if (typeof data === 'string' && data.startsWith('0x')) return data as Hex;
  }
  return undefined;
}
