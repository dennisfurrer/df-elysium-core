/**
 * EL1Write: HyperCore orders and other actions, sent by a contract or an account on Elysium. **An alpha,
 * on testnet only**: interfaces and fees can change. Kinetiq's docs: https://elysium.kinetiq.xyz/docs/el1write
 *
 * 1. Link: the account that calls the lane names the HyperCore account it trades for ({@link setLink}), and
 *    that account approves the agent that signs. The agent can trade and cannot withdraw.
 * 2. Submit: {@link emitIntent} with a {@link payload}. The transaction succeeding says nothing about HyperCore.
 * 3. Find out: read the order back with `el1read.orderByCloid` and the intent's `cloid`.
 *
 * No answer is not a refusal: an order can still arrive, and placing it again can trade twice.
 */
import { recoverAddress, type Address, type Hash, type Hex, type Log } from 'viem';
import type { Integer } from './el1read.js';
import { make, revertData } from './read.js';
import * as wasm from './wasm.js';

/** `canonical` signs on the sequencer's word; `attested` once a second network attested to the block. */
export type Lane = 'canonical' | 'attested';

/** What viem's `sendTransaction` and `call` take. */
export type TransactionRequest = { to: Address; data: Hex; value: bigint };

// Actions

export type NewOrder = {
  /** The unified asset id: `el1read.perpAsset`. */
  asset: number;
  isBuy: boolean;
  /** As a person reads it, up to 8 decimals: `'48428.2'`. A number is refused. The market's own steps are not checked. */
  price: string;
  size: string;
  /** Post only, good til canceled, or immediate or cancel. */
  tif: 'alo' | 'gtc' | 'ioc';
  /** `true` can only close. */
  reduceOnly: boolean;
  /** Your client id. Without one the order gets one made from its intent. */
  cloid?: bigint;
};
/** An order to replace, by the client id it was placed with. Give the new one its own `cloid`. */
export type Modify = { target: bigint; order: NewOrder };

/**
 * What a lane is asked to do. `expiresAfter` and `timeMs` are unix milliseconds. Amounts called `usd` have
 * 6 decimals, those called `wei` the token's `weiDecimals`.
 */
export type Action =
  | { type: 'place'; order: NewOrder }
  | { type: 'cancelByOid'; asset: number; oid: Integer }
  | { type: 'cancelByCloid'; asset: number; cloid: bigint }
  | ({ type: 'modify'; expiresAfter?: Integer } & Modify)
  | { type: 'batchPlace'; orders: NewOrder[]; expiresAfter?: Integer }
  | { type: 'batchModify'; modifies: Modify[]; expiresAfter?: Integer }
  | { type: 'batchCancelByOid'; orders: { asset: number; oid: Integer }[] }
  | { type: 'batchCancelByCloid'; orders: { asset: number; cloid: bigint }[] }
  | { type: 'updateLeverage'; asset: number; isCross: boolean; leverage: number }
  /** Margin added to an isolated position, or taken from it. */
  | { type: 'updateIsolatedMargin'; asset: number; isBuy: boolean; add: boolean; usd: Integer }
  /** Cancels every order at a time, 10 seconds to a day ahead. Without `timeMs`, clears it. */
  | { type: 'scheduleCancel'; timeMs?: Integer }
  /** USDC between the account's spot and perp balances. */
  | { type: 'usdClassTransfer'; usd: Integer; toPerp: boolean }
  | { type: 'subAccountTransfer'; subAccount: Address; deposit: boolean; usd: Integer }
  | { type: 'subAccountSpotTransfer'; subAccount: Address; deposit: boolean; token: Integer; wei: Integer }
  | { type: 'createSubAccount'; name: string }
  | { type: 'claimRewards' }
  | { type: 'setReferrer'; code: string }
  | { type: 'toggleBigBlocks'; enable: boolean }
  | { type: 'borrowLend'; operation: 'supply' | 'withdraw' | 'borrow' | 'repay'; token: Integer; wei: Integer }
  | { type: 'setAbstraction'; user: Address; abstraction: 'disabled' | 'unifiedAccount' | 'portfolioMargin' }
  | {
      type: 'outcome';
      operation: 'splitOutcome' | 'mergeOutcome' | 'mergeQuestion' | 'negateOutcome';
      question: number;
      outcome: number;
      wei: Integer;
    }
  /** Its fields are not in Kinetiq's docs and were not tried on HyperCore. */
  | {
      type: 'agentSendAsset';
      destination: Address;
      subAccount: Address;
      sourceDex: number;
      destinationDex: number;
      token: Integer;
      wei: Integer;
    }
  /** Its fields are not in Kinetiq's docs and were not tried on HyperCore. */
  | { type: 'requestEvmContract'; token: Integer; contract: Address; extraWeiDecimals: number };

/** The bytes a lane takes, to send with {@link emitIntent} or to hand to a contract that calls the lane. */
export const payload = (action: Action) => wasm.payload(action) as Hex;

// Transactions. The sender is the emitter: a contract has to make these calls itself.

/** When to sign, and whether to be called back. Without any: at once, no callback. */
export type IntentOptions = {
  /** How many more blocks to wait for before signing, 64 at most. */
  confirmations?: number;
  /** The emitter itself, to be called back. */
  callbackTo?: Address;
  callbackGasLimit?: Integer;
  /** Wei per gas, the priority fee included. */
  callbackGasPrice?: Integer;
  callbackPriorityFee?: Integer;
  /** The most the verdict may cost, in wei: {@link callbackCost}. */
  maxVerdictFee?: Integer;
  /** The most one fill report may cost, in wei: {@link fillCallbackCost}. */
  maxFillFee?: Integer;
  /** Whether the agent's later actions wait for this one. That includes cancels. */
  blocking?: boolean;
  /** How many fill reports to pay for, at least one for each order of a batch. */
  maxFills?: number;
  fillGasLimit?: Integer;
  /** Fills below this much quote currency, times 1e8, are grouped into one report. */
  minFillNotional?: Integer;
  /** How many reports to add for each order a modification replaces. */
  addFills?: number;
};

const write = (call: Record<string, unknown>) => wasm.writeCall(call) as TransactionRequest;

/** Submits an action. `value` tops up the callback balance first, and needs `options`. */
export const emitIntent = (
  payload: Hex,
  { lane = 'canonical', options, value }: { lane?: Lane; options?: IntentOptions; value?: bigint } = {},
) => write({ type: 'emitIntent', lane, payload, options, value });

/** Which HyperCore account an emitter trades for, and the number of the agent that signs. */
export type Link = { epoch: number; highestR: number; coreAccount: Address };
/** Links the sender. Orders already placed stay on the account they were placed for. */
export const setLink = ({ epoch = 0, highestR, coreAccount }: Omit<Link, 'epoch'> & { epoch?: number }) =>
  write({ type: 'setLink', epoch, highestR, coreAccount });
/** Moves the sender's link on to a higher agent number. */
export const advanceHighestR = (highestR: number) => write({ type: 'advanceHighestR', highestR });
/** Adds wei to an account's callback balance. */
export const fundCallbacks = (account: Address, value: bigint, lane: Lane = 'canonical') =>
  write({ type: 'fundCallbacks', lane, account, value });
/** Takes wei of the sender's callback balance back. */
export const withdrawCallbacks = (amount: bigint, lane: Lane = 'canonical') =>
  write({ type: 'withdrawCallbacks', lane, amount });
/** Lets nobody submit for the sender from a later block of the parent chain on. */
export const revokeSubmitter = (notBeforeParent: Integer, lane: Lane = 'canonical') =>
  write({ type: 'revokeSubmitter', lane, notBeforeParent });
/** Follows the operator's choice of submitter again, from a later block of the parent chain on. */
export const followOperator = (notBeforeParent: Integer, lane: Lane = 'canonical') =>
  write({ type: 'followOperator', lane, notBeforeParent });

export const laneAddress = (lane: Lane) => wasm.laneAddress(lane) as Address;
/** The wei an intent with `options` sets aside. `modified` is how many orders it replaces. */
export const reserve = (options: IntentOptions, modified = 0) => wasm.reserve(options, modified) as bigint;

// Reads of the registry and the lanes, for `read`

/** An emitter's link, `undefined` when it has none. */
export const linkOf = (emitter: Address) => make<Link | undefined>('linkOf', emitter);
export const lanes = () => make<Address[]>('lanes');
export const isLane = (address: Address) => make<boolean>('isLane', address);
/** Who delivers callbacks. */
export const callbackCollector = () => make<Address>('callbackCollector');
/** The wei a verdict on `payload` costs. */
export const callbackCost = (payload: Hex, gasLimit: Integer, gasPrice: Integer) =>
  make<bigint>('callbackCost', payload, gasLimit, gasPrice);
/** The wei one fill report costs. */
export const fillCallbackCost = (gasLimit: Integer, gasPrice: Integer) =>
  make<bigint>('fillCallbackCost', gasLimit, gasPrice);
export const minCallbackGas = () => make<bigint>('minCallbackGas');
export const maxCallbackGas = () => make<bigint>('maxCallbackGas');
export const minCallbackGasPrice = () => make<bigint>('minCallbackGasPrice');
/** The id an intent would have in the call that asks. Not an order's id ahead of time. */
export const nextIntentId = (account: Address, payload: Hex, lane: Lane = 'canonical') =>
  make<Hash>('nextIntentId', lane, account, payload);
/** The service instance that submits an account's intents now. Zero when there is none. */
export const submitterInForce = (account: Address, lane: Lane = 'canonical') =>
  make<Hash>('submitterInForce', lane, account);
export const submitters = (account: Address, lane: Lane = 'canonical') =>
  make<{ inForce: Hash; pending: Hash; notBeforeParent: bigint }>('submitters', lane, account);
export const followsOperator = (account: Address, lane: Lane = 'canonical') =>
  make<boolean>('followsOperator', lane, account);
/** The wei an account can still spend on callbacks. */
export const callbackBalance = (account: Address, lane: Lane = 'canonical') =>
  make<bigint>('callbackBalance', lane, account);
/** The wei set aside for callbacks that are not settled yet. */
export const callbackRefundable = (account: Address, lane: Lane = 'canonical') =>
  make<bigint>('callbackRefundable', lane, account);

// Reads of a CoreAccount. Send these two to HyperEVM, not to Elysium. Seen on testnet, not in Kinetiq's docs.

export type AccountState = {
  emitter: Address;
  epoch: number;
  shard: number;
  parent: Hex;
  model: number;
  highestR: number;
  /** The agent approved last; zero before the first. */
  lastAgent: Address;
};
export const accountState = (coreAccount: Address) => make<AccountState>('accountState', coreAccount);
/** The address of a CoreAccount's agent number `r`. */
export const agentOnChain = (coreAccount: Address, r: number) => make<Address>('agentOnChain', coreAccount, r);
export const shard = (coreAccount: Address) => wasm.shard(coreAccount) as number;

/**
 * The agent that signs for `emitter`: the address `coreAccount` has to approve on HyperCore, and no other.
 * `r` is the `highestR` of the emitter's link. For Elysium testnet and links of epoch 0.
 */
export const agent = async (emitter: Address, coreAccount: Address, r: number): Promise<Address> => {
  const { digest, signature } = wasm.agentRecovery(emitter, coreAccount, r) as { digest: Hex; signature: Hex };
  return recoverAddress({ hash: digest, signature });
};

// What came of it

export type Intent = {
  lane: Lane;
  /** The emitter. */
  account: Address;
  id: Hash;
  link: Link | undefined;
  confirmations: number;
  blocking: boolean;
  submitter: Hash;
  txHash: Hash;
  origin: Address;
  nonce: bigint;
  payload: Hex;
  actionId: number | undefined;
  /** The client id of the order it places, when it places one without its own. */
  cloid: bigint;
};
/** The intents a transaction made, from its receipt's `logs`. Look-alike logs of other contracts are left out. */
export const intents = (logs: readonly Pick<Log, 'address' | 'topics' | 'data'>[]) => wasm.intents([...logs]) as Intent[];
/** The client id a lane gives an order placed without one. */
export const cloidFor = (intentId: Hash) => wasm.cloidFor(intentId) as bigint;
/** The same for order `index` of a batch, counted from 0. */
export const batchCloid = (intentId: Hash, index: number) => wasm.batchCloid(intentId, index) as bigint;

/** Why a lane or the registry refused a call, from the error viem threw or the revert's data. */
export const laneError = (error: unknown) =>
  wasm.laneError(revertData(error) ?? '') as { name: string; signature: string } | undefined;

export type Verdict =
  | 'accepted'
  | 'rejected'
  | 'refused'
  | 'notSubmitted'
  | 'shed'
  /** It may have happened, or still happen. Not a reason to send it again. */
  | 'unknown'
  | 'partial'
  | number;

/** What a callback says of an intent. Believe it only once {@link signer} is the emitter's agent. */
export type Answer = {
  receiver: Address;
  intent: Hash;
  status: Verdict;
  /** Whether the action cannot happen any more. */
  isDead: boolean;
  coreHeight: bigint;
  /** What traded at once, times 1e8. */
  filledSz: bigint;
  signature: Hex;
  /** What the agent signed. */
  digest: Hash;
};
export type BatchAnswer = Omit<Answer, 'filledSz'> & {
  elements: {
    status:
      | 'resting' | 'filled' | 'error' | 'canceled' | 'gone' | 'unknown' | 'targetGone' | 'targetUntouched' | number;
    /** The order's client id, or the id a cancel named. */
    key: bigint;
    oid: bigint;
    filledSz: bigint;
  }[];
};
/** The answer in the calldata of `receiver`'s `onVerdict`. `chainId` is Elysium's: 99801 on testnet. */
export const answer = (receiver: Address, calldata: Hex, chainId: number) =>
  wasm.answer(receiver, calldata, chainId) as Answer;
/** The answer in the calldata of `receiver`'s `onBatchVerdict`. */
export const batchAnswer = (receiver: Address, calldata: Hex, chainId: number) =>
  wasm.batchAnswer(receiver, calldata, chainId) as BatchAnswer;
/** The answers one of the dispatcher's transactions delivered to single actions, from its input. */
export const dispatched = (input: Hex, chainId: number) => wasm.dispatched(input, chainId) as Answer[];
/** The answers it delivered to batches. */
export const dispatchedBatches = (input: Hex, chainId: number) => wasm.dispatchedBatches(input, chainId) as BatchAnswer[];
/**
 * Who signed an answer. It is real only if that is the emitter's {@link agent}: anyone can deliver an answer
 * that they signed themselves.
 */
export const signer = (answer: { digest: Hex; signature: Hex }): Promise<Address> =>
  recoverAddress({ hash: answer.digest, signature: answer.signature });

/** A report on an order that rested. It says what it claims: {@link dispatchedFills} says who signed it. */
export type FillReport = {
  /** Which order of the batch, counted from 0. */
  element: number;
  seq: number;
  /** The order has filled in full. */
  isFinal: boolean;
  isCrossed: boolean;
  /** Nothing rests for this order any more, as far as the service saw. */
  isTerminal: boolean;
  /** The service stopped watching. The order may still rest and trade. */
  isStopped: boolean;
  step: number;
  tid: bigint;
  oid: bigint;
  /** Times 1e8, as every price and size here. */
  px: bigint;
  sz: bigint;
  orderCumSz: bigint;
  /** What it and the orders it replaced have traded so far. Count from this: reports come late, twice or out of order. */
  cumSz: bigint;
  /** In quote currency, times 1e16. */
  cumQuote: bigint;
  timeMs: bigint;
  coreHeight: bigint;
  placedBy: Hash;
};
/** The report in the `fill` bytes of `onFillVerdict`. */
export const fillReport = (bytes: Hex) => wasm.fillReport(bytes) as FillReport;
/** A fill report as it was delivered. It is real only if {@link signer} is the agent of `report.placedBy`. */
export type FillAnswer = {
  receiver: Address;
  intent: Hash;
  report: FillReport;
  /** The report as it was signed. */
  fill: Hex;
  signature: Hex;
  digest: Hash;
};
/** The fill reports a transaction to the dispatcher delivered, from its input. */
export const dispatchedFills = (input: Hex, chainId: number) => wasm.dispatchedFills(input, chainId) as FillAnswer[];
/** The fill report in the calldata of `receiver`'s `onFillVerdict`. */
export const fillAnswer = (receiver: Address, calldata: Hex, chainId: number) =>
  wasm.fillAnswer(receiver, calldata, chainId) as FillAnswer;
