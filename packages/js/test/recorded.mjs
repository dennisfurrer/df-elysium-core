// What Elysium testnet answered on 2026-12-24, as the crate's own tests have it.
import { readFileSync } from 'node:fs';

export const recorded = JSON.parse(readFileSync(new URL('../../core/vectors/el1_testnet.json', import.meta.url)));
export const byName = (list, name) => recorded[list].find((one) => one.name === name);
/** The words of calldata without a selector, or after one. */
export const words = (data) => {
  const hex = data.slice(2 + ((data.length - 2) % 64));
  return Array.from({ length: hex.length / 64 }, (_, at) => BigInt(`0x${hex.slice(at * 64, at * 64 + 64)}`));
};
export const address = (word) => `0x${word.toString(16).padStart(40, '0')}`;

/** Codes that come as names. */
const names = {
  state: ['unknown', 'open', 'filled', 'canceled', 'rejected'],
  status: ['live', 'lagging', 'down', 'halted'],
  reason: ['none', 'upgrade', 'stale', 'unavailable'],
};
/** A decoded value as the recording has it: an object's fields in order, numbers as text. */
export const plain = (value, key) => {
  if (Array.isArray(value)) return value.map((one) => plain(one));
  if (value && typeof value === 'object') return Object.entries(value).map(([name, one]) => plain(one, name));
  if (typeof value === 'boolean') return value;
  const code = names[key]?.indexOf(value) ?? -1;
  return String(code < 0 ? value : code).toLowerCase();
};
/** The recording in the same form, with text in a `bytes32` read as text where `like` has text. */
export const expected = (value, like) => {
  if (Array.isArray(value)) return value.map((one, at) => expected(one, like?.[at]));
  if (typeof value === 'boolean') return value;
  const text = String(value).toLowerCase();
  const isText = typeof like === 'string' && !like.startsWith('0x') && /^0x[0-9a-f]{64}$/.test(text);
  return isText ? Buffer.from(text.slice(2), 'hex').toString().replaceAll('\0', '').toLowerCase() : text;
};
