// Compiled, never run: what the types promise.
import { createPublicClient, createWalletClient, http, type Address, type Hex } from 'viem';
import { el1read, el1write, elysiumActions, read } from 'df-elysium-core';

const client = createPublicClient({ transport: http() }).extend(elysiumActions);
const mark: bigint = await client.read(el1read.markPx(3));
const funding: bigint | undefined = (await read(client, el1read.fundingRate(3)))?.rate;
const price: string | undefined = el1read.perpPrice(mark, 5);

const order: el1write.NewOrder = { asset: 3, isBuy: true, price: '43600', size: '0.0005', tif: 'gtc', reduceOnly: false };
const payload: Hex = el1write.payload({ type: 'place', order });
// @ts-expect-error a price is a string
el1write.payload({ type: 'place', order: { ...order, price: 43600 } });
// @ts-expect-error reduceOnly has to be said
el1write.payload({ type: 'place', order: { asset: 3, isBuy: true, price: '1', size: '1', tif: 'gtc' } });
// @ts-expect-error no such action
el1write.payload({ type: 'buy' });

const wallet = createWalletClient({ transport: http() });
const send = () =>
  wallet.sendTransaction({
    ...el1write.emitIntent(payload),
    accessList: el1read.accessList([el1read.markPx(3)]),
    account: '0x33d185c9389587bd23a44d13e1f58270a4fff8f1',
    chain: null,
  });
const receipt = await client.waitForTransactionReceipt({ hash: await send() });
const cloid: bigint | undefined = el1write.intents(receipt.logs)[0]?.cloid;
const agent: Address = await el1write.agent('0x33d185c9389587bd23a44d13e1f58270a4fff8f1', '0x33d185c9389587bd23a44d13e1f58270a4fff8f1', 0);
export { agent, cloid, funding, price };
