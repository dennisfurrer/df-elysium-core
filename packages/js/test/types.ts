// Compiled, never run: what the types promise.
import { createPublicClient, createWalletClient, http, type Address, type Hex } from 'viem';
import { el1read, el1write, elysiumActions, gather, market, read } from 'df-elysium-core';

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

const markets = await market.loadPerps(client);
const [btc, hype] = [markets.perp('BTC'), markets.perp('HYPE')];
const view: market.View = await market.prices(client, [market.mark(btc), market.mark(hype)]);
const [a, b] = market.strict(view, { maxAgeMs: 2_000 });
const rate: string = market.crossRate({ market: btc, quote: a! }, { market: hype, quote: b! }, { maxAgeMs: 2_000 }, view.now);
const [one, two] = await client.read(gather([el1read.markPx(3), el1read.bbo(3)]));
const both: bigint | undefined = one.ok && two.ok ? one.value + two.value.bid : undefined;
// @ts-expect-error a feed names its own kind of market
await market.prices(client, [{ kind: 'mark', spot: 3 }]);
const sample: market.Report = market.reconcile({ price: 5n, receivedMs: 1 }, await client.read(el1read.priceRange('mark', 3, 1, 2)));
export { agent, both, rate, sample, cloid, funding, price };
