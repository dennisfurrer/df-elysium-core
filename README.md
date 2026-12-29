<p align="center">
  <a href="https://dfurrer.com">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://dfu-cl-storybook.pages.dev/brand/markdfu-raised.svg">
      <img src="https://dfu-cl-storybook.pages.dev/brand/markdfu-raised-ink.svg" alt="DFU" width="72">
    </picture>
  </a>
</p>

# df-elysium-core

Rust SDK for [Elysium](https://elysium.kinetiq.xyz), Kinetiq's Arbitrum Orbit chain on HyperEVM: Nitro's JSON-RPC, ArbOS precompiles, HyperCore reads and orders from Elysium on testnet (EL1Read, EL1Write), gas, HYPE and ERC-20 bridging with HyperEVM, HyperCore deposit wallets, deploys and polling, with exact amounts, signing and native or wasm transports, on df-hyperliquid-core. Mainnet and testnet.

## Install

```toml
[dependencies]
df-elysium-core = "1.2"
```

The default features are `sign` (keys and signatures) and `native` (reqwest). In the browser, use `default-features = false, features = ["sign", "web"]` (fetch). `offline` builds with neither transport.

```rust
use df_elysium_core::client::native::Native;
use df_elysium_core::{Client, Network};

let client = Client::reader(Native::new(), Network::Mainnet);
let chain = client.chain_id().await?; // 99901
// HYPE held by WHYPE's contract on Elysium, as an exact decimal.
let held = client.hype("0xbA876237B0F021A6c6D852d6c26E107997cC5E81".parse()?).await?;
```

## Networks

| | Mainnet | Testnet |
|---|---|---|
| `Network` | `Network::Mainnet` | `Network::Testnet` (the default) |
| Chain id | 99901 | 99801 |
| Settles to | HyperEVM, 999 | HyperEVM testnet, 998 |
| Public RPC | `https://rpc.elysium.kinetiq.xyz` | `https://testnet-rpc.elysium.kinetiq.xyz` |
| Explorer | `https://elysium.kinetiq.xyz` | `https://test-explorer.elysium.kinetiq.xyz` |
| Minimum base fee | 0.5 gwei | 0.1 gwei |
| Withdrawal wait | about 24 hours (86,400 HyperEVM blocks) | 10 HyperEVM blocks |
| Bridge page | `https://elysium.kinetiq.xyz/bridge` | `https://testnet.elysium.kinetiq.xyz/bridge` |
| Faucet | none (`faucet()` is `None`) | `https://elysium.kinetiq.xyz/testnet-faucet` |

Kinetiq's docs say the public RPCs are shared and not for production, and recommend Alchemy:

```rust
let url = Network::Mainnet.alchemy_rpc_url(&api_key);
let client = Client::at(Native::new(), url, Network::Mainnet, signer);
```

`Network::contracts()` gives the rollup's contracts on HyperEVM, `Network::token_bridge()` the token bridge's routers, gateways and factories on both chains, and `Network::tokens()` the canonical WHYPE and USDC on mainnet. Look-alike tokens exist: use these addresses.

## Token bridging

| From | To | Call | Approve first | Then |
|---|---|---|---|---|
| HyperEVM token | Elysium | `token::to_elysium` on HyperEVM, with `TokenFees` as value | the token to `token::gateway` | arrives in about a minute |
| Its representation | HyperEVM | `token::to_hyperevm` on Elysium | nothing | claim after the challenge period (`bridge::claim`) |
| Elysium token | HyperEVM (mirror) | `token::to_hyperevm` on Elysium, naming the mirror | the token to `mirror::wallet_for` | claim after the challenge period |
| Mirror | Elysium | `token::to_elysium` on HyperEVM, naming the mirror | nothing | arrives in about a minute |
| HyperEVM token | HyperCore spot | `hypercore::deposit` or `deposit_for` on HyperEVM | the token to its deposit wallet | credited in the next HyperCore block |

An Elysium token is paired once, by anyone: `mirror::create_wallet` on Elysium and `mirror::create_and_register_mirror` on HyperEVM. Leaving HyperCore is a `sendAsset` to the token's `hypercore::system_address`, signed on HyperCore with df-hyperliquid-core. Linking a new HyperCore spot token (ticker, genesis, `requestEvmContract`, `finalizeEvmContract`) is a series of HyperCore actions; only `hypercore::create_wallet` is on HyperEVM.

`client::rpc::nitro::call_with_overrides` simulates any of these with `eth_call` and a state override, so a transfer can be checked before its approval is sent.

## HyperCore reads on testnet

[EL1Read](https://elysium.kinetiq.xyz/docs/el1read) is Elysium's HyperCore read precompile. It answers on testnet since 2026-12-24 and is not on mainnet. This needs the beta: `df-elysium-core = "1.7.0-beta"`.

```rust
use df_elysium_core::el1read::{self, Side};

if client.read(&el1read::health()).await?.is_live(2_000) {
    let mark = client.read(&el1read::mark_px(3)).await?;
    let bids = client.read(&el1read::l2_book(3, Side::Bids, 0)).await?;
    let margin = client.read(&el1read::account_margin_summary(0, user)).await?;
}
```

| Where | What |
|---|---|
| `0x800`-`0x814` | HyperEVM's reads, with its addresses, arguments and answers: prices, positions, balances, margin, metadata |
| `0x8ef`-`0x8ff` | order books, orders and how they changed, fills, hourly funding, prices at each of the latest 100 heights |
| `0xe15` | how fresh the data is, which HyperCore block it is from, Elysium's time in milliseconds, what a read costs |

- **Check the age first.** When HyperCore data stops arriving, the reads keep answering with the last data and no error.
- **Read at the latest block.** Older blocks revert with `EL1ReadUnavailable(2)`; `el1read::refusal` names it.
- **A transaction must declare its reads** in its access list, 32 at most. `el1read::access_list` builds the list and `Client::prepare_with` uses it; `Client::prepare_reading` asks the node for it.

## HyperCore prices with their source

`market` reads the prices of many markets in few requests and says where each one came from. Testnet only, as EL1Read is.

```rust
use df_elysium_core::market::{Batch, Checks, Consistency, Feed, Pair, Policy, Skew, Symbols};
use df_elysium_core::utils::Round;

let mut symbols = Symbols::new(client.network());
client.load_perps(&mut symbols, 0).await?;                       // BTC is perp 3 here and perp 0 on mainnet
let pair = Pair::new(symbols.perp("BTC")?.clone(), symbols.perp("HYPE")?.clone())?;

let feeds = [pair.base(), pair.quote()].into_iter().filter_map(Feed::mark);
let view = client.market(&Batch::new(Consistency::SameSource).feeds(feeds)).await?;
let prices = view.strict(&Policy::new(2_000), &Skew::SAME_SOURCE, view.now())?; // fresh, and of one HyperCore block

let checks = Checks::new(Policy::new(2_000), Skew::SAME_SOURCE, view.now());
let rate = pair.rate(prices[0], prices[1], &checks, 8, Round::Down)?;           // a reference, not an offer
```

**Prices read together are not always from one HyperCore block.** Near the head, a node answers an `eth_call` with live data that can change between two reads of the same call. On testnet, 11 of 38 calls had a price that was not of the block the call reported (2026-12-29).

| Read with | Requests for 40 prices | One HyperCore block |
|---|---|---|
| one read each | 40 | no |
| `Consistency::Live` | 1 | no, and the view says so |
| `Consistency::SameSource` | 4 | yes |
| a contract, in a transaction | none | yes: every read describes the block's pin |

- **Freshness.** `Policy` checks a price's age, how many blocks it is behind, and what to do without a source. The age is from the HyperCore block, never from when the answer arrived.
- **Failures.** A market that does not exist fails alone. Through Multicall3, three of them made the whole call run out of gas.
- **Access lists.** `Batch::access_plan` and `el1read::AccessPlan` make the list, show every entry and refuse more than a transaction can declare.
- **Numbers.** `Market` converts prices and sizes exactly or says why not. Nothing uses floats.
- **Fewer requests.** `Cache` gives a price out only while its block is young enough. `retrying` waits after a rate limit.
- **Streams.** `reconcile` compares Hyperliquid's `bbo` messages with the chain at the same block. Mark prices on the websocket carry no block or time, so those can only be compared with a range of blocks.

[Contracts that do the same](packages/core/examples/contracts) are in the examples. The [JavaScript package](packages/js) has `market` too.

## HyperCore orders on testnet

With [EL1Write](https://elysium.kinetiq.xyz/docs/el1write) a contract on Elysium places and cancels orders on HyperCore. It is an alpha on testnet and not on mainnet.

```rust
use df_elysium_core::el1write::{self, Action, Lane, Order, Tif};

let order = Order::new(3, true, "43600".parse()?, "0.0005".parse()?, Tif::Gtc)?;
let call = el1write::emit_intent(Lane::Canonical, &Action::Place(order).payload()?);
let receipt = client.send_sync(call, None).await?;
let intent = &el1write::intents(&receipt.logs)[0];
// Later: what became of it on HyperCore.
let known = client.read(&el1read::order_by_cloid(account, 3, intent.cloid())).await?;
```

1. The caller of the lane links itself to a HyperCore account: `el1write::set_link`.
2. That account approves the agent that signs for the caller, on HyperCore. The agent can trade and cannot withdraw.
3. The caller sends actions. The transaction succeeding does not mean that HyperCore took the order, and no answer does not mean that it refused it.

**The agent's address.** `el1write::agent::agent` works it out for every account on testnet, from the emitter, the account and the link's `highest_r`, before anything is sent. Approve that address only. An answer's signer, `el1write::Answer::signer`, has to be the same one: anyone can deliver an answer that they signed themselves. The same goes for fill reports: `el1write::FillAnswer::signer`. The keys are the ones [Kinetiq publishes](https://github.com/kinetiq-research/elysium-lib/blob/main/config/shards/testnet-99801.json) for epoch 0.

## Not covered yet

- Kinetiq's bookkeeping for fill reports (`FillStreamLib`): count from `FillReport::cum_sz` yourself, since reports come late, twice or out of order.
- The aggregates Kinetiq's docs mention (depth around the mid, flow imbalance, slippage) have no read.
- Blob transactions are not supported on Elysium.

## SDK

```text
df-elysium-core
├── client          the Client, the network, sends with a kept nonce
│   ├── network     mainnet and testnet: chain, nodes, explorer, faucet, HyperEVM, contracts
│   ├── rpc         receipts with L1 gas, blocks with send roots, sync sends, log windows, state overrides
│   ├── records     Nitro's receipts, blocks and transaction types
│   ├── method      typed calls, events and reads
│   ├── native      reqwest, from df-hyperliquid-core (feature native)
│   └── web         fetch, from df-hyperliquid-core (feature web)
├── nitro           ArbOS's precompiles and the NodeInterface
│   ├── sys         height, chain, ArbOS version, aliasing, the way out
│   ├── gas_info    prices, HyperEVM's data price, limits, backlog
│   ├── retryable   tickets: redeem, keep alive, cancel
│   ├── wasm        Stylus: activation, parameters, cache
│   ├── node        gas split, outbox proofs, batches, confirmations
│   └── owner       chain owners, fee accounts, scheduled upgrades, and the rest
├── el1read         HyperCore read on testnet: prices, books, orders, fills, funding, freshness, block stamps, access lists
├── el1write        HyperCore orders on testnet: actions, lanes, links, agents, intents, answers
├── gas             fee caps, estimates split between Elysium and HyperEVM, costs in HYPE
├── account         signers, the kept nonce
├── transfer        HYPE, ERC-20s, Multicall3, Permit2
├── bridge          HyperEVM and back
│   ├── deposit     HYPE in through the inbox, its hash on Elysium before it lands
│   ├── retryable   calls paid on HyperEVM, ticket ids, submission fees
│   ├── withdraw    HYPE and calls out through ArbSys
│   ├── claim       BoLD assertions, outbox proofs, execution
│   ├── message     what the parent chain logged, aliasing
│   ├── token       ERC-20s both ways through the gateway routers, retryable fees
│   ├── mirror      an Elysium token's wallet and HyperEVM mirror, and setting the pair up
│   ├── hypercore   HyperCore deposit wallets: deposits, system addresses, decimal scaling
│   └── contracts   the rollup, the token bridge, WHYPE and USDC
├── deploy          creations, CREATE2, Stylus, Sourcify verification
├── live            new heads and followed logs, polled
└── utils           addresses, decimals, hex, HYPE's units
```

```mermaid
graph TB
    app["<b>your app</b>"]

    subgraph sdk ["df-elysium-core"]
        domains["<b>nitro, gas, transfer</b><br/><b>bridge, deploy, live</b><br/>reads and calls"]
        client["<b>client</b><br/>sign, send, Nitro's RPC"]
    end

    subgraph hl ["df-hyperliquid-core"]
        evm["<b>client::evm</b><br/>RPC, ABI, RLP, EIP-1559"]
        keys["<b>account</b><br/>keys, signatures"]
        utils["<b>utils</b><br/>decimals, hex, keccak"]
    end

    subgraph chains ["Elysium and HyperEVM"]
        elysium["<b>Elysium</b><br/>99901, testnet 99801"]
        hyperevm["<b>HyperEVM</b><br/>999, testnet 998: rollup, inbox, outbox, token gateways"]
    end

    app --> domains
    app --> client
    domains --> client
    client --> evm
    client --> keys
    domains --> utils
    evm --> elysium
    evm --> hyperevm
```

## Examples

Each runs against Elysium testnet unless it takes `--network mainnet`. `chain`, `fees`, `tokens`, `multicall`, `follow` and `stylus` only read, and take `--network mainnet`. The ones that move funds sign with `ELYSIUM_TEST_KEY` (from the environment or the workspace's `.env`) and only send with `--send`; without it they prepare, simulate and print.

| Example | What it does |
|---|---|
| `cargo run -p df-elysium-core --example fees` | What a HYPE transfer costs, split between Elysium's execution and HyperEVM's data |
| `cargo run -p df-elysium-core --example el1read` | EL1Read on testnet: its precompiles, how fresh its HyperCore data is, the HyperCore block each latest block is pinned to, the HyperCore height, and which of the 256 read addresses answer; each section says what to expect |
| `cargo run -p df-elysium-core --example el1read_reads` | A perp's prices and an account's margin and position read through EL1Read, after checking the data's age; `--perp`, `--user` |
| `cargo run -p df-elysium-core --example market_mark` | One perp's mark price by name, with its HyperCore block; `--perps ETH` |
| `cargo run -p df-elysium-core --example market_freshness` | A price's source, execution and observed times, and a freshness check now and ten seconds on; `--max-age`, `--max-blocks` |
| `cargo run -p df-elysium-core --example market_batch` | Many prices in few requests, and which ones a cache would read again; `--count`, `--at-height` |
| `cargo run -p df-elysium-core --example market_access_list` | The access list for several prices, entry by entry, against the node's own |
| `cargo run -p df-elysium-core --example market_cross` | BTC/HYPE and ETH/HYPE, their inverse, and the bid and ask the two books come to; `--perps` |
| `cargo run -p df-elysium-core --example market_snapshot` | Live prices against the ones of the block the same call reported; `--rounds` |
| `cargo run -p df-elysium-core --example market_reconcile` | Hyperliquid's websocket quotes against the chain's, block by block; `--perps`, `--seconds` |
| `cargo run -p df-elysium-core --example market_failures` | Missing, stale, inconsistent and unproven data, and what each check says |
| `cargo run -p df-elysium-core --example el1write` | An order on HyperCore testnet from Elysium: the link, the agent to approve, the order's payload and what the lane answers to it; `--emitter`, `--perp`, `--usd`, `--below`; `--send` links the key and sends the order |
| `cargo run -p df-elysium-core --example el1read_freshness -- --blocks 30` | Block by block: each block's HyperCore stamp against `status()` at the same block, and whether the data passes a freshness check; `--from 36849830` replays the stall of 2026-12-18 (Lagging, Stale, recovery) |
| `cargo run -p df-elysium-core --example el1read_record` | A result computed off-chain tied to the HyperCore block it relied on and refused when stale: with the SDK, and on-chain with `El1Freshness` (`examples/support/El1Freshness.sol`, deployed and verified on testnet at `0xa2bcd50b4345f140f14cb77c05914297df3c9b39`); `--send` records one |
| `cargo run -p df-elysium-core --example chain` | Everything the chain says of itself: head, ArbOS, owners, batch posters, gas limits and prices, the confirmed outbox |
| `cargo run -p df-elysium-core --example send_hype -- --to 0x.. --amount 0.0001 --send` | Sends HYPE and prints the receipt: gas, HyperEVM's share, fee, explorer link |
| `cargo run -p df-elysium-core --example transactions -- --send` | A transaction end to end: estimated, prepared, signed and recovered, sent, awaited, read back; three more on the kept nonce, the last synchronous |
| `cargo run -p df-elysium-core --example erc20 -- --deploy --send` | An ERC-20's metadata and balance, a transfer and an approval; `--deploy` creates a token of the key's own first, `--token` names any other |
| `cargo run -p df-elysium-core --example deploy -- --send` | A contract by CREATE and by CREATE2 through the deterministic deployer, each called, and Sourcify's verdict |
| `cargo run -p df-elysium-core --example bridge_in -- --amount 0.001` | HYPE in from HyperEVM: the deposit simulated with its message number and its hash on Elysium ahead; `--track 0x..` follows a deposit to Elysium; `--send` deposits |
| `cargo run -p df-elysium-core --example bridge_out -- --amount 0.0001 --send` | HYPE out to HyperEVM: the withdrawal sent and its leaf in the outbox; `--claim 0x..` says where a withdrawal stands and simulates its claim on HyperEVM, `--send` claims it |
| `cargo run -p df-elysium-core --example retryable` | A call on Elysium paid for from HyperEVM: built, priced and simulated; `--track 0x..` follows a ticket to its redeem; `--send` submits |
| `cargo run -p df-elysium-core --example tokens -- --network mainnet` | A HyperEVM token's representation, gateway and transfer fee; an Elysium token's wallet and mirror |
| `cargo run -p df-elysium-core --example multicall` | Balances, `block.number` and a token's metadata in one call through Multicall3, one allowed to fail |
| `cargo run -p df-elysium-core --example follow -- --seconds 20` | New blocks and every withdrawal as they land, polled with `Heads` and a `LogCursor` |
| `cargo run -p df-elysium-core --example stylus -- --program 0x..` | Stylus's parameters, and a program's version, time left and activation quote |
| `cargo run -p df-elysium-core --example verify -- --address 0x..` | A contract's verification on Conduit's Sourcify; with `--input`, `--compiler` and `--contract`, submits it and waits for the job |

## Reference app

`packages/core/examples/reference-app` is the HYPE side of the SDK in one page in the browser, on testnet: Leptos client side, the SDK over `fetch`, a burner key or the browser's wallet. Live at **https://elysium-sdk-app.builder.markets**. To run it locally:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129
brew install just binaryen
cd packages/core/examples/reference-app
just serve    # then open http://localhost:8080
```

## Tests

```text
packages/core
├── src/**/tests       unit: records, calldata, events, precompiles, bridge hashes and proofs, nonces, polling
├── tests
│   ├── conformance    transactions, CREATE2, calldata and events match viem and @arbitrum/sdk
│   ├── mocked         whole journeys through Client against a fake Elysium and HyperEVM
│   ├── live           read only: every read, every precompile, a real claim simulated; mainnet's addresses and token transfers simulated
│   └── send           testnet, real transactions from the key in .env
├── fixtures           recorded Sourcify answers
└── vectors            recorded chain answers, and what other implementations produce
```

| Command | What it runs |
|---|---|
| `just check` | format, lint, wasm, unit, conformance, mocked, the offline build, docs |
| `just live` | the live suite against Elysium and HyperEVM, testnet and mainnet, read only |
| `just send` | real transactions on Elysium testnet from `ELYSIUM_TEST_KEY` |
| `just cover` | line coverage of everything but the live and send suites |

## License

Versions 1.0.0 and later are licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Versions up to 0.0.3-beta were published under BUSL-1.1.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this crate, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

<br>

<p align="center">
  <sub><sub><a href="https://dfurrer.com">DFU</a></sub></sub>
  &emsp;&emsp;&emsp;
  <sub><a href="https://dfurrer.com">dfurrer.com</a></sub>
  &emsp;&emsp;&emsp;
  <sub><sub><a href="https://dfurrer.com">df.hl</a></sub></sub>
</p>
