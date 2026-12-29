# df-elysium-core

HyperCore reads and orders from [Elysium](https://elysium.kinetiq.xyz), Kinetiq's chain on HyperEVM, for JavaScript and TypeScript: [EL1Read](https://elysium.kinetiq.xyz/docs/el1read) and [EL1Write](https://elysium.kinetiq.xyz/docs/el1write), with [viem](https://viem.sh).

It is the `el1read`, `el1write` and `market` of the Rust crate [df-elysium-core](https://github.com/dennisfurrer/df-elysium-core), compiled to WebAssembly, so both make the same calls and read the same answers. The package builds calls and decodes answers. viem sends and signs: a private key never reaches this code.

**Beta.** EL1Read and EL1Write are an alpha on Elysium testnet and not on mainnet. Not audited.

## Install

```sh
pnpm add df-elysium-core@beta viem
```

Node 20.19 or later, browsers through a bundler, and Cloudflare Workers. There is nothing to initialise.

## Read HyperCore

```ts
import { createPublicClient, http } from 'viem';
import { kinetiqElysiumTestnet } from 'viem/chains';
import { el1read, elysiumActions } from 'df-elysium-core';

const client = createPublicClient({ chain: kinetiqElysiumTestnet, transport: http() }).extend(elysiumActions);

const health = await client.read(el1read.health());
if (el1read.isLive(health, 2_000)) {
  const { szDecimals } = await client.read(el1read.perpAssetInfo(3));
  const mark = await client.read(el1read.markPx(3));
  console.log(el1read.perpPrice(mark, szDecimals));

  const short = await client.read(el1read.position(account, 3)); // szi is negative for a short
  const funding = await client.read(el1read.fundingRate(3));     // undefined when there was none
}
```

Use `kinetiqElysiumTestnet` (99801), which viem has since 2.58. With an older viem, leave `chain` out and give the URL: `http('https://testnet-rpc.elysium.kinetiq.xyz')`. viem's `elysiumTestnet` is another project's chain. Without `extend`, `read(client, el1read.health())` does the same.

- **Check the age first.** When HyperCore data stops arriving, reads keep answering with the last data and no error.
- **Read at the latest block.** Older ones are refused. `el1read.refusal(error)` says why, from the error viem throws.
- **A transaction must declare the reads it makes**, itself or through the contracts it calls: `accessList: el1read.accessList([el1read.markPx(3)])`. An `eth_call` need not.
- **Bundle reads** with `batch: { multicall: true }` on the client, given its `chain`. The public node refuses more than a few calls at once.

## Send an order

```ts
import { el1write } from 'df-elysium-core';

const payload = el1write.payload({
  type: 'place',
  order: { asset: 3, isBuy: false, price: '43600', size: '0.0005', tif: 'ioc', reduceOnly: false },
});

const hash = await wallet.sendTransaction(el1write.emitIntent(payload));
const receipt = await client.waitForTransactionReceipt({ hash });
const [intent] = el1write.intents(receipt.logs);

const report = await client.read(el1read.orderByCloid(coreAccount, 3, intent.cloid));
```

1. The sender links itself to a HyperCore account first, with `el1write.setLink`, and that account approves the agent that signs. A vault is its own sender: it has to call the lane itself, with a `payload` made here or in Solidity.
2. The transaction succeeding does not mean that HyperCore took the order. Read it back.
3. No answer is not a refusal. The order can still arrive, and sending it again can trade twice.

`price` and `size` are strings, as a person reads them. A number, a missing `reduceOnly` and a property that does not exist are errors, not guesses.

**The agent to approve** is `await el1write.agent(sender, coreAccount, link.highestR)`, for every account on testnet. Approve no other address. An answer is real only if `await el1write.signer(answer)` is that agent: anyone can deliver an answer that they signed themselves. The same goes for fill reports, `el1write.dispatchedFills`. The keys behind it are the ones [Kinetiq publishes](https://github.com/kinetiq-research/elysium-lib/blob/main/config/shards/testnet-99801.json) for epoch 0.

## Example

[`examples/react-hedge`](https://github.com/dennisfurrer/df-elysium-core/tree/main/packages/js/examples/react-hedge) is a React page and a contract that hedge a liquidity vault's HYPE on HyperCore testnet.

## Prices of several markets

```ts
import { market } from 'df-elysium-core';

const markets = await market.loadPerps(client);                    // BTC is perp 3 on testnet, perp 0 on mainnet
const [btc, hype] = [markets.perp('BTC'), markets.perp('HYPE')];

const view = await market.prices(client, [market.mark(btc), market.mark(hype)]);
const limits = { maxAgeMs: 2_000 };
const [a, b] = market.strict(view, limits);                        // throws when one is missing, old or from another block

market.price(btc, a.price);                                        // '48148'
market.crossRate({ market: btc, quote: a }, { market: hype, quote: b }, limits, view.now); // a reference, not an offer
```

**Prices of one `eth_call` are not always from one HyperCore block**, multicall included: near the head the node answers with live data. On testnet, 11 of 38 calls had a price that was not of the block the call reported (2026-12-29).

- `market.prices` reads at one block, 16 prices a request and one request more to find the block. With `'live'` it reads 128 a request, and `view.guarantees.sameSource` is `false`. With `{ at: view.newest }` it saves the extra request.
- In a transaction, a contract's reads are all from the block's pin. Its access list: `market.accessList(feeds)`.
- A price's age is counted from its HyperCore block, never from when the answer arrived. `limits` can also hold `maxBlocks`, `skewBlocks`, `skewMs` and `allowLive`.
- A market that does not exist fails alone, in `view.failures`. `gather` does the same for any reads; through a multicall, three such reads make the whole call run out of gas.
- `market.reconcile` compares Hyperliquid's `bbo` messages with `el1read.bboRange` at the same block. Mark prices on the websocket carry no block or time, so they cannot be matched.

[`examples/prices.mjs`](https://github.com/dennisfurrer/df-elysium-core/blob/main/packages/js/examples/prices.mjs) does all of it on testnet.

## Numbers and names

- Integers of 64 bits and more are a `bigint`, smaller ones a `number`. An amount, id or time you pass can be either.
- Prices and sizes in answers are HyperCore's integers. `perpPrice` and `spotPrice` scale prices; for a book, orders and fills use viem's `formatUnits` with the decimals of `el1read.l2BookInfo`.
- Addresses come in lowercase. Compare them with viem's `isAddressEqual`.
- A **perp** is its index, `dex * 10000 + index`. An **asset** is a unified asset id, which also covers spot: `el1read.perpAsset(perp)`.
- Names are the crate's in camel case, and [its docs](https://docs.rs/df-elysium-core) apply. `el1read.position` is its `position2`, which takes every perp. Bridging, gas and deploys are in Rust only.

## Build

In `packages/js`, with Rust and `cargo install wasm-bindgen-cli --version 0.2.129 --locked`:

```sh
pnpm install --frozen-lockfile
pnpm check   # builds, checks the types and runs the tests
```

The tests hold every call against answers recorded on Elysium testnet and against viem's own encoder.

## Release

The first version goes out by hand, from `packages/js`, because npm only trusts a workflow for a package that exists: `pnpm publish --tag beta`. Then name this repository and `js.yml` as the trusted publisher in the package's settings on npmjs.com. From there on, set the version, commit, and push the tag: `git tag js-v1.7.0-beta.1`.

## License

MIT or Apache-2.0, at your option.
