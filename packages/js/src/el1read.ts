/**
 * EL1Read, Elysium's HyperCore reads. **Testnet only for now**, and an alpha there.
 * Kinetiq's docs: https://elysium.kinetiq.xyz/docs/el1read
 *
 * An answer does not say how old it is: when HyperCore data stops arriving, reads keep answering with the
 * last data. Check {@link isLive} first, or call `requireLive` in a contract.
 *
 * Prices and sizes are HyperCore's integers, unscaled, as a `bigint`.
 */
import type { AccessList, Address, Hash, Hex } from 'viem';
import { make, revertData, type Read } from './read.js';
import * as wasm from './wasm.js';

/** A 64-bit argument: a `bigint`, or a `number` that is a whole number. */
export type Integer = bigint | number;

// How fresh the data is: 0xe15. None of these needs an access list.

export type Health = {
  /** `live`: use it. `lagging`: older than 2 s. `down`, `halted`: do not use it, nor any number. */
  status: 'live' | 'lagging' | 'down' | 'halted' | number;
  /** The outage that was reported. */
  reason: 'none' | 'upgrade' | 'stale' | 'unavailable' | number;
  /** Unix seconds: when `reason` last changed. */
  since: bigint;
  /** The HyperCore block of the latest pin; `0n` when there is none. */
  coreHeight: bigint;
  coreTimeMs: bigint;
  /** Elysium blocks since that pin. */
  blocksSincePin: bigint;
  coreAgeMs: bigint;
  /** Heights of two epochs do not compare. */
  epoch: bigint;
};
/** The state of the HyperCore data. It never reverts. */
export const health = () => make<Health>('health');

/** Whether to act on the data: live, with a pin, and at most `maxAgeMs` old. */
export const isLive = (health: Health, maxAgeMs: Integer): boolean =>
  health.status === 'live' && health.coreHeight > 0n && health.coreAgeMs <= BigInt(maxAgeMs);

/** The latest pin, or a revert when the data is not live or is older than `maxAgeMs`. */
export const requireLive = (maxAgeMs: Integer) => make<{ height: bigint; timeMs: bigint }>('requireLive', maxAgeMs);

/** The HyperCore block an Elysium block took its data from. */
export type Snapshot = {
  height: bigint;
  timeMs: bigint;
  /** The Elysium time of the pin, unix seconds. */
  pinnedAt: bigint;
  /** The Elysium block that made it. */
  pinnedBlock: bigint;
  epoch: bigint;
};
/** The pin `pinsAgo` before the latest, which is 0. */
export const coreBlock = (pinsAgo: Integer = 0) => make<Snapshot>('coreBlock', pinsAgo);
/** The newest pin at or below a HyperCore height. */
export const coreBlockAt = (height: Integer) => make<Snapshot>('coreBlockAt', height);
/** The Elysium block's time in unix milliseconds. */
export const blockTimeMs = () => make<bigint>('blockTimeMs');
/** The gas to give a call to `read`, with `input` bytes of calldata and an answer of up to `output` bytes. */
export const readCost = (read: Address, input: Integer, output: Integer) =>
  make<{ gas: bigint; calldataGas: bigint }>('readCost', read, input, output);

// HyperEVM's reads: 0x800 to 0x814, with its addresses, arguments and answers. A perp is its index,
// `dex * 10000 + index`; an asset is a unified asset id, see `perpAsset`.

export type Position = {
  /** Signed size in the perp's size decimals; negative is short. */
  szi: bigint;
  /** Entry notional, USDC with 6 decimals. */
  entryNtl: bigint;
  isolatedRawUsd: bigint;
  leverage: number;
  isIsolated: boolean;
};
/** A user's position in a perp. */
export const position = (user: Address, perp: number) => make<Position>('position', user, perp);
/** A user's spot balance of a token, in the token's `weiDecimals`. */
export const spotBalance = (user: Address, token: Integer) =>
  make<{ total: bigint; hold: bigint; entryNtl: bigint }>('spotBalance', user, token);
/** A user's equity in a HyperCore vault, and when it unlocks. */
export const userVaultEquity = (user: Address, vault: Address) =>
  make<{ equity: bigint; lockedUntilTimestamp: bigint }>('userVaultEquity', user, vault);
/** The USDC a user can withdraw, with 6 decimals. */
export const withdrawable = (user: Address) => make<bigint>('withdrawable', user);
/** A user's HYPE delegations, with 8 decimals. */
export const delegations = (user: Address) =>
  make<{ validator: Address; amount: bigint; lockedUntilTimestamp: bigint }[]>('delegations', user);
/** A user's HYPE staking totals, with 8 decimals. */
export const delegatorSummary = (user: Address) =>
  make<{ delegated: bigint; undelegated: bigint; totalPendingWithdrawal: bigint; nPendingWithdrawals: bigint }>(
    'delegatorSummary',
    user,
  );
/** A perp's mark price. {@link perpPrice} scales it. */
export const markPx = (perp: number) => make<bigint>('markPx', perp);
/** A perp's oracle price. {@link perpPrice} scales it. */
export const oraclePx = (perp: number) => make<bigint>('oraclePx', perp);
/** A spot pair's price. {@link spotPrice} scales it. */
export const spotPx = (spot: number) => make<bigint>('spotPx', spot);
/** The HyperCore block height. */
export const height = () => make<bigint>('height');
export const perpAssetInfo = (perp: number) =>
  make<{ coin: string; marginTableId: number; szDecimals: number; maxLeverage: number; onlyIsolated: boolean }>(
    'perpAssetInfo',
    perp,
  );
export const spotInfo = (spot: number) => make<{ name: string; tokens: bigint[] }>('spotInfo', spot);
export type TokenInfo = {
  name: string;
  spots: bigint[];
  deployerTradingFeeShare: bigint;
  deployer: Address;
  evmContract: Address;
  szDecimals: number;
  weiDecimals: number;
  evmExtraWeiDecimals: number;
};
export const tokenInfo = (token: number) => make<TokenInfo>('tokenInfo', token);
export type TokenSupply = {
  maxSupply: bigint;
  totalSupply: bigint;
  circulatingSupply: bigint;
  futureEmissions: bigint;
  nonCirculatingUserBalances: { user: Address; balance: bigint }[];
};
export const tokenSupply = (token: number) => make<TokenSupply>('tokenSupply', token);
export type Bbo = { bid: bigint; ask: bigint };
/** The best bid and offer of an asset. */
export const bbo = (asset: number) => make<Bbo>('bbo', asset);
/** A user's account value and margin on a perp dex; dex 0 is HyperCore's own. USDC with 6 decimals. */
export const accountMarginSummary = (perpDex: number, user: Address) =>
  make<{ accountValue: bigint; marginUsed: bigint; ntlPos: bigint; rawUsd: bigint }>('accountMarginSummary', perpDex, user);
export const coreUserExists = (user: Address) => make<boolean>('coreUserExists', user);
export type BasisAndValue = { basis: bigint; value: bigint };
/** No input tried on testnet was accepted, there or on HyperEVM, so its answer has not been checked. */
export const borrowLendUserState = (user: Address, token: Integer) =>
  make<{ borrow: BasisAndValue; supply: BasisAndValue }>('borrowLendUserState', user, token);
export type BorrowLendReserveState = {
  borrowYearlyRateBps: bigint;
  supplyYearlyRateBps: bigint;
  balance: bigint;
  utilizationBps: bigint;
  oraclePx: bigint;
  ltvBps: bigint;
  totalSupplied: bigint;
  totalBorrowed: bigint;
};
export const borrowLendReserveState = (token: Integer) => make<BorrowLendReserveState>('borrowLendReserveState', token);
export const outcomeStatus = (outcome: number) =>
  make<{
    status: 'neverExisted' | 'active' | 'settled' | 'pruned' | number;
    settledValue: bigint;
    question: number;
  }>('outcomeStatus', outcome);

// The reads Elysium adds: 0x8ef to 0x8ff.

export type Side = 'bids' | 'asks';
/** One price level, in the market's decimals: {@link l2BookInfo}. */
export type Level = { px: bigint; sz: bigint; orders: bigint };
/** Twenty levels of one side of a book, best first. A page past the last level is empty. */
export const l2Book = (asset: number, side: Side, page: Integer = 0) => make<Level[]>('l2Book', asset, side, page);
/** A market's decimals, for its book, orders and fills, and how many levels each side has. */
export const l2BookInfo = (asset: number) =>
  make<{ pxDecimals: number; szDecimals: number; bidLevels: bigint; askLevels: bigint }>('l2BookInfo', asset);

export type Fill = {
  asset: number;
  px: bigint;
  sz: bigint;
  isBuy: boolean;
  timeMs: bigint;
  /** The position before the fill. */
  startPosition: bigint;
  /** In words: `Open Long`, `Close Short`, `Buy`. */
  dir: string;
  closedPnl: bigint;
  hash: Hash;
  oid: bigint;
  /** Whether it took liquidity. */
  crossed: boolean;
  /** Negative for a rebate. The builder's fee is in it. */
  fee: bigint;
  tid: bigint;
  feeToken: bigint;
  /** `0n` for none. */
  twapId: bigint;
  /** `0n` for none. */
  cloid: bigint;
  builderFee: bigint;
  /** Zero unless the fill was a liquidation. */
  liquidatedUser: Address;
  builder: Address;
  deployerFee: bigint;
};
/** Up to ten of a user's fills, oldest first. Fill `n` is on page `n / 10`: {@link userFillsInfo}. */
export const userFills = (user: Address, page: Integer) => make<Fill[]>('userFills', user, page);
/** The same for the fills of a user's TWAP orders, which are numbered apart. */
export const userTwapSliceFills = (user: Address, page: Integer) => make<Fill[]>('userTwapSliceFills', user, page);
/** Which of a user's fills can be read: from `first` up to but not including `next`. */
export const userFillsInfo = (user: Address) =>
  make<{ first: bigint; next: bigint; twapFirst: bigint; twapNext: bigint; height: bigint }>('userFillsInfo', user);

/** How far back a history goes. */
export type Anchor = { height: bigint; digest: Hash; windowMs: bigint; maxItems: bigint; sinceMs: bigint };
export const fillsAnchor = () => make<Anchor>('fillsAnchor');

export type OrderStatus = {
  asset: number;
  isBuy: boolean;
  limitPx: bigint;
  sz: bigint;
  origSz: bigint;
  oid: bigint;
  timeMs: bigint;
  statusTimeMs: bigint;
  /** HyperCore's own word: `open`, `filled`, `canceled`, `rejected` and others. */
  status: string;
  orderType: string;
  tif: string;
  reduceOnly: boolean;
  cloid: bigint;
  isTrigger: boolean;
  triggerPx: bigint;
  triggerCondition: string;
  isPositionTpsl: boolean;
  height: bigint;
};
/** Up to ten changes of a user's orders, oldest first, numbered as fills are. */
export const userOrderStatuses = (user: Address, page: Integer) => make<OrderStatus[]>('userOrderStatuses', user, page);
export const userOrderStatusesInfo = (user: Address) =>
  make<{ first: bigint; next: bigint }>('userOrderStatusesInfo', user);
/** The number of an order's last change, for {@link userOrderStatuses}. Without one, it may still rest. */
export const orderStatusByOid = (user: Address, oid: Integer) => make<bigint | undefined>('orderStatusByOid', user, oid);
export const orderStatusByCloid = (user: Address, cloid: Integer) =>
  make<bigint | undefined>('orderStatusByCloid', user, cloid);
export const orderStatusesAnchor = () => make<Anchor>('orderStatusesAnchor');

export type Order = {
  /** `0n` for none. */
  cloid: bigint;
  oid: bigint;
  isBuy: boolean;
  /** What still rests: `0n` once it is closed, however it closed. */
  sz: bigint;
  limitPx: bigint;
  /** `unknown`: nothing is known of it in the time covered. It may still rest or arrive. */
  state: 'unknown' | 'open' | 'filled' | 'canceled' | 'rejected' | number;
  /** HyperCore's own word for it. Empty when unknown. */
  status: string;
  origSz: bigint;
  filledSz: bigint;
  statusHeight: bigint;
};
/**
 * An order by its client id. Unknown is not proof that it does not exist: the answer covers
 * `completeSinceMs` to `height` only, and `height` can be 100 HyperCore blocks behind prices.
 */
export const orderByCloid = (user: Address, asset: number, cloid: Integer) =>
  make<{ working: boolean; order: Order; height: bigint; completeSinceMs: bigint }>('orderByCloid', user, asset, cloid);
/** A user's resting orders on one asset, oldest first, 48 at most. */
export const openOrders = (user: Address, asset: number, limit = 48) =>
  make<{ orders: Order[]; height: bigint; truncated: boolean }>('openOrders', user, asset, limit);
/** A user's resting orders on every market, 40 at most. Go on from `start` plus how many came. */
export const userOpenOrders = (user: Address, start = 0, limit = 40) =>
  make<{ orders: { asset: number; order: Order }[]; height: bigint; total: number }>('userOpenOrders', user, start, limit);

export type Point = { value: bigint; height: bigint; timeMs: bigint };
/** A price at every HyperCore height `from` to `to`, both among the latest 100. */
export const priceRange = (kind: 'mark' | 'oracle' | 'spot', index: number, from: Integer, to: Integer) =>
  make<Point[]>('priceRange', kind, index, from, to);
export const bboRange = (asset: number, from: Integer, to: Integer) =>
  make<{ bid: bigint; ask: bigint; height: bigint; timeMs: bigint }[]>('bboRange', asset, from, to);
export const markPxAt = (perp: number, height: Integer) => make<bigint>('markPxAt', perp, height);
export const oraclePxAt = (perp: number, height: Integer) => make<bigint>('oraclePxAt', perp, height);
export const spotPxAt = (spot: number, height: Integer) => make<bigint>('spotPxAt', spot, height);
export const bboAt = (asset: number, height: Integer) => make<Bbo>('bboAt', asset, height);

/** One hour's funding. `rate` has 10 decimals and is positive when longs pay shorts. */
export type Funding = { rate: bigint; timeMs: bigint; height: bigint };
/** A perp's newest funding payment, `undefined` when the last week has none. */
export const fundingRate = (perp: number) => make<Funding | undefined>('fundingRate', perp);
/** A perp's name and which of its payments can be read. */
export const fundingInfo = (perp: number) =>
  make<{ coin: string; first: bigint; next: bigint; height: bigint }>('fundingInfo', perp);
/** Up to ten of a perp's payments, oldest first. Payment `n` is on page `n / 10`. */
export const fundingHistory = (perp: number, page: Integer) => make<Funding[]>('fundingHistory', perp, page);
export const fundingAnchor = () => make<Anchor>('fundingAnchor');

/** Calls all 256 read addresses with the same calldata in one `eth_call`: which ones answer. */
export const scan = (calldata: Hex = '0x') =>
  make<{ address: Address; success: boolean; size: bigint; data: Hex; unavailable: number | undefined }[]>('scan', calldata);

// What goes with them.

/**
 * The access list a transaction needs to make these reads, itself or through the contracts it calls.
 * Without it, Elysium reverts the transaction. Throws when they are more than one transaction can
 * declare: 32 reads, 8 of them heavy ({@link tier}). An `eth_call` needs none.
 */
export const accessList = (reads: readonly Pick<Read<unknown>, 'to' | 'data'>[]): AccessList =>
  wasm.accessList([...reads]) as AccessList;

/** How EL1Read counts a read. `undefined` when there is none at the address. */
export const tier = (address: Address) => wasm.tier(address) as 'free' | 'fast' | 'heavy' | undefined;

export type Refusal =
  /** 1: nothing is pinned. 2: it cannot be answered in this block, such as an old one. 3: too much calldata. */
  | { kind: 'unavailable'; reason: number }
  | { kind: 'notLive'; status: Health['status']; ageMs: bigint }
  | { kind: 'notAvailable'; at: bigint }
  | { kind: 'notPinned' | 'noValue' | 'unknown' };
/**
 * Why EL1Read refused, from the error viem threw or the revert's data. `undefined` when it did not say:
 * an input HyperCore refuses, such as an unknown asset, reverts with no data and uses all its gas.
 */
export const refusal = (error: unknown): Refusal | undefined => wasm.refusal(revertData(error) ?? '') as Refusal | undefined;

/** The asset id of a perp index: itself on HyperCore's own dex, 100,000 more on a HIP-3 dex. */
export const perpAsset = (perp: number) => wasm.perpAsset(perp) as number | undefined;
/** A perp price as a person reads it, with the perp's `szDecimals`: `perpPrice(484282n, 5)` is `48428.2`. */
export const perpPrice = (raw: bigint, szDecimals: number) => wasm.perpPrice(raw, szDecimals) as string | undefined;
/** A spot price as a person reads it, with the base token's `szDecimals`. */
export const spotPrice = (raw: bigint, baseSzDecimals: number) => wasm.spotPrice(raw, baseSzDecimals) as string | undefined;
