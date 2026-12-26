// Everything about the hedge that is not React: what to read, which order follows, how to send it and
// how to find out what came of it.
import { formatUnits, isAddressEqual, zeroAddress, type Address, type Hash, type Hex } from 'viem';
import { el1read, el1write } from 'df-elysium-core';
import { chain, HEDGE_VAULT, hedgeAbi, HYPERCORE_API, LP_VAULT, lpAbi, mainnet, MAX_AGE_MS, PERP, testnet } from './config';
import type { Wallet } from './wallet';

const vault = { address: HEDGE_VAULT, abi: hedgeAbi } as const;

export type State = Awaited<ReturnType<typeof load>>;

/** The vault's HYPE, and the market and the hedge on HyperCore. */
export async function load() {
  const [[hype, usdc], keeper, coreAccount, maxSize] = await Promise.all([
    mainnet.readContract({ address: LP_VAULT, abi: lpAbi, functionName: 'getTotalAmounts' }),
    testnet.readContract({ ...vault, functionName: 'keeper' }),
    testnet.readContract({ ...vault, functionName: 'coreAccount' }),
    testnet.readContract({ ...vault, functionName: 'maxSize' }),
  ]);
  const [health, info, mark, bbo, position, margin, exists, link] = await Promise.all([
    testnet.read(el1read.health()),
    testnet.read(el1read.perpAssetInfo(PERP)),
    testnet.read(el1read.markPx(PERP)),
    testnet.read(el1read.bbo(PERP)),
    testnet.read(el1read.position(coreAccount, PERP)),
    testnet.read(el1read.accountMarginSummary(0, coreAccount)),
    testnet.read(el1read.coreUserExists(coreAccount)),
    testnet.read(el1write.linkOf(HEDGE_VAULT)),
  ]);
  // Worked out, not learned from an answer: anyone can deliver one. The keys are those of epoch 0.
  const agent = link?.epoch === 0 ? await el1write.agent(HEDGE_VAULT, link.coreAccount, link.highestR) : undefined;
  return { hype, usdc, keeper, coreAccount, maxSize, health, info, mark, bbo, position, margin, exists, link, agent };
}

export type Plan = { target: bigint; delta: bigint; order?: el1write.NewOrder; why?: string };

/** The order that brings the short to `shareBps` of the vault's HYPE. Sizes are in the perp's decimals. */
export function plan(state: State, shareBps: bigint): Plan {
  const { hype, info, bbo, position, maxSize, health } = state;
  const target = (hype * shareBps) / 10_000n / 10n ** BigInt(18 - info.szDecimals);
  const delta = -target - position.szi;
  const none = (why: string): Plan => ({ target, delta, why });
  if (!el1read.isLive(health, MAX_AGE_MS)) return none('HyperCore data is not live');
  if (delta === 0n) return none('The hedge is on target');

  const isBuy = delta > 0n;
  const size = isBuy ? delta : -delta;
  const best = isBuy ? bbo.ask : bbo.bid;
  if (best === 0n) return none(`Nobody is ${isBuy ? 'selling' : 'buying'} on HyperCore testnet right now`);
  // One percent past the best price, so it fills at once or not at all.
  const price = fiveDigits(isBuy ? (best * 101n) / 100n : (best * 99n) / 100n, isBuy);
  // A perp's price has 6 decimals less those of its size, so the two together have 6: USDC's.
  if (size * best < 10_000_000n) return none('The difference is under $10, the least HyperCore takes');
  if (size * 10n ** BigInt(8 - info.szDecimals) > maxSize) return none('The order is larger than the contract allows');
  return {
    target,
    delta,
    order: {
      asset: el1read.perpAsset(PERP)!,
      isBuy,
      price: el1read.perpPrice(price, info.szDecimals)!,
      size: formatUnits(size, info.szDecimals),
      tif: 'ioc',
      // Buying back only ever makes the short smaller.
      reduceOnly: isBuy && size <= -position.szi,
    },
  };
}

/** HyperCore takes prices of five significant digits. Rounded away from the market. */
function fiveDigits(price: bigint, up: boolean): bigint {
  const step = 10n ** BigInt(Math.max(0, price.toString().length - 5));
  return ((up ? price + step - 1n : price) / step) * step;
}

/** What to pay for the answer to `payload`: the quote and half as much again. The rest is credited. */
async function fee(payload: Hex) {
  const [least, gas] = await Promise.all([
    testnet.read(el1write.minCallbackGasPrice()),
    testnet.readContract({ ...vault, functionName: 'CALLBACK_GAS' }),
  ]);
  const gasPrice = least * 2n;
  const value = ((await testnet.read(el1write.callbackCost(payload, gas, gasPrice))) * 3n) / 2n;
  return { gasPrice, value };
}

export type Sent = { hash: Hash; block: bigint; intent: el1write.Intent };

async function sent(hash: Hash): Promise<Sent> {
  const receipt = await testnet.waitForTransactionReceipt({ hash, pollingInterval: 1_000 });
  const [intent] = el1write.intents(receipt.logs);
  if (receipt.status !== 'success' || !intent) throw new Error('The transaction reverted');
  return { hash, block: receipt.blockNumber, intent };
}

/** Has the vault send `order`. That it was sent does not mean that HyperCore took it. */
export async function sendHedge(wallet: Wallet, order: el1write.NewOrder): Promise<Sent> {
  const payload = el1write.payload({ type: 'place', order });
  const { gasPrice, value } = await fee(payload);
  const call = { ...vault, functionName: 'hedge', args: [payload, gasPrice], value, account: wallet.account } as const;
  await testnet.simulateContract(call);
  return sent(await wallet.writeContract({ ...call, chain }));
}

/** Has the vault ask for an answer that its agent signs. No order comes of it. */
export async function sendAsk(wallet: Wallet): Promise<Sent> {
  const { gasPrice, value } = await fee(el1write.payload({ type: 'cancelByCloid', asset: PERP, cloid: 1n }));
  const call = { ...vault, functionName: 'ask', args: [gasPrice], value, account: wallet.account } as const;
  await testnet.simulateContract(call);
  return sent(await wallet.writeContract({ ...call, chain }));
}

export type Outcome = { status: el1write.Verdict; filledSz: bigint };

/** The answer to an intent that `agent` signed. `undefined` after 30 s: that is not a refusal. */
export async function answerTo({ intent, block }: Sent, agent: Address): Promise<Outcome | undefined> {
  for (let tries = 0; tries < 20; tries += 1) {
    await new Promise((done) => setTimeout(done, 1_500));
    const logs = await testnet.getContractEvents({
      ...vault, eventName: 'Answered', args: { intent: intent.id }, fromBlock: block,
    });
    for (const log of logs) {
      // The log says little: the signature is in the transaction that delivered the answer.
      const { input } = await testnet.getTransaction({ hash: log.transactionHash });
      for (const answer of el1write.dispatched(input, chain.id)) {
        if (answer.intent !== intent.id) continue;
        // Anyone can deliver an answer. Only the agent's counts.
        const signer = await el1write.signer(answer).catch(() => undefined);
        if (signer && isAddressEqual(signer, agent)) return { status: answer.status, filledSz: answer.filledSz };
      }
    }
  }
  return undefined;
}

/** The order as HyperCore has it. */
export const orderOf = (state: State, { intent }: Sent) =>
  testnet.read(el1read.orderByCloid(state.coreAccount, el1read.perpAsset(PERP)!, intent.cloid));

// The agent. Approving one is a message to HyperCore, signed by the account that trades, not a transaction.

const post = async (path: string, body: unknown) => {
  const response = await fetch(HYPERCORE_API + path, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`HyperCore: ${response.status} ${await response.text()}`);
  return response.json();
};

/** Whether `agent` may trade for `account`. */
export async function isApproved(agent: Address, account: Address): Promise<boolean> {
  const role = await post('/info', { type: 'userRole', user: agent });
  return role.role === 'agent' && role.data.user.toLowerCase() === account.toLowerCase();
}

/** Lets `agent` trade for the wallet's HyperCore account. It cannot withdraw. */
export async function approveAgent(wallet: Wallet, agent: Address): Promise<void> {
  const nonce = Date.now();
  const message = { hyperliquidChain: 'Testnet', agentAddress: agent.toLowerCase() as Address, agentName: 'hedge-vault', nonce };
  const signature = await wallet.signTypedData({
    domain: { name: 'HyperliquidSignTransaction', version: '1', chainId: chain.id, verifyingContract: zeroAddress },
    types: {
      'HyperliquidTransaction:ApproveAgent': [
        { name: 'hyperliquidChain', type: 'string' },
        { name: 'agentAddress', type: 'address' },
        { name: 'agentName', type: 'string' },
        { name: 'nonce', type: 'uint64' },
      ],
    },
    primaryType: 'HyperliquidTransaction:ApproveAgent',
    message: { ...message, nonce: BigInt(nonce) },
  });
  const answer = await post('/exchange', {
    action: { type: 'approveAgent', signatureChainId: `0x${chain.id.toString(16)}`, ...message },
    nonce,
    signature: { r: signature.slice(0, 66), s: `0x${signature.slice(66, 130)}`, v: Number.parseInt(signature.slice(130), 16) },
  });
  if (answer.status !== 'ok') throw new Error(`HyperCore: ${answer.response}`);
}
