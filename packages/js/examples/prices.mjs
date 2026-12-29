// BTC/HYPE from one HyperCore block, the access list a contract would need for it, and Hyperliquid's
// websocket quotes against the chain's. Reads testnet, sends nothing: node examples/prices.mjs
import { createPublicClient, http } from 'viem';
import { el1read, elysiumActions, market } from 'df-elysium-core';

const client = createPublicClient({ transport: http('https://testnet-rpc.elysium.kinetiq.xyz') }).extend(elysiumActions);

const markets = await market.loadPerps(client);
const [btc, hype] = [markets.perp('BTC'), markets.perp('HYPE')];
const feeds = [market.mark(btc), market.mark(hype)];

const view = await market.prices(client, feeds);
const limits = { maxAgeMs: 2_000 };
const [a, b] = market.strict(view, limits); // throws when one is missing, old or from another block
for (const [of, quote] of [[btc, a], [hype, b]]) console.log(of.symbol, market.price(of, quote.price));

const [base, quote] = [{ market: btc, quote: a }, { market: hype, quote: b }];
console.log('BTC/HYPE', market.crossRate(base, quote, limits, view.now), '(a reference, not an offer)');
console.log('HYPE/BTC', market.crossRate(quote, base, limits, view.now, 12));
console.log('HyperCore block', a.source.height, 'requests', view.requests, view.guarantees);
console.log('access list', market.accessList(feeds));

// Quotes for eight seconds, then the chain's at the same blocks. It keeps the latest 100 blocks, about 5 s.
const seen = [];
const socket = new WebSocket('wss://api.hyperliquid-testnet.xyz/ws');
socket.onopen = () => socket.send(JSON.stringify({ method: 'subscribe', subscription: { type: 'bbo', coin: 'BTC' } }));
socket.onmessage = ({ data }) => {
  const { channel, data: message } = JSON.parse(data);
  if (channel !== 'bbo') return;
  const [bid, ask] = message.bbo.map((level) => (level ? market.rawPrice(btc, level.px) : 0n));
  seen.push({ bid, ask, blockTimeMs: message.time, receivedMs: Date.now() });
};
await new Promise((done) => setTimeout(done, 8_000));
socket.close();
const { coreHeight } = await client.read(el1read.health());
const chain = await client.read(el1read.bboRange(el1read.perpAsset(btc.index), coreHeight - 89n, coreHeight));
for (const one of seen) {
  const { status, why, apartBps, deliveryMs } = market.reconcile(one, chain);
  console.log('websocket quote', status, why ?? `${apartBps} bps, ${deliveryMs} ms after its block`);
}
