# Changelog

All notable changes to df-elysium-core.

## 1.7.0-beta

HyperCore prices with their source, for more than one market at a time. Every 1.6 function and type keeps its signature.

- `market`, new:
  - `Batch` and `Client::market` read many mark, oracle, spot and best bid and ask prices in few requests: 128 a request live, 16 at a height. Each feed has its own error.
  - `Consistency::SameSource` reads every price at one HyperCore block. `View::guarantees` keeps one call, one Elysium block and one HyperCore block apart. `View::strict` and `View::best_effort` check a view.
  - `Provenance` keeps the source, execution and observed times apart. `Policy` checks age, blocks behind, missing and invalid sources; `Skew` how far apart several may be.
  - `PerpIndex`, `SpotIndex`, `MarketId`, `Market` and `Symbols`: typed ids, names read from the chain, and exact or rounded conversion of prices and sizes.
  - `Pair`: cross rates such as BTC/HYPE and their inverse, with a check for each leg and for the two together, and the bid and ask the two books come to.
  - `Cache`, `Backoff` and `retrying`.
  - `reconcile` and `Watch` compare a stream with the chain at the same block, and find changes the stream did not send.
- `el1read::gather`: many reads in one `eth_call`, each with a limit on its gas, so refused reads do not use up the others'.
- `el1read::AccessPlan`: the reads of a transaction, joined, inspected, checked against the limits and compared with a node's list.
- **Corrected:** the docs said one `eth_call` makes at most 32 reads. On 2026-12-29 it was 128 live reads and 16 heavy ones. They now also say that live reads of one `eth_call` can be from different HyperCore blocks.
- `el1write::FillAnswer` and `dispatched_fills`: who signed a fill report. Until now a real one could not be told from a made up one. The digest is that of Kinetiq's `VerdictLib`, checked on two real reports from testnet.
- **Corrected:** `elysium-lib`, Kinetiq's Solidity library, is public. The docs called it private.
- Eight `market_*` examples, and Solidity contracts in `examples/contracts` with tests.

## 1.6.0-beta

EL1Write's agent address for every account on testnet. Every 1.5 function and type keeps its signature.

- `el1write::agent::agent` and `parent_key` know all 32 shards; 1.5 knew 2 and answered `None` for the others. The keys are the ones Kinetiq publishes in `elysium-lib`, for epoch 0. Checked against who signed the answers to 29 contracts on testnet, in 12 of the shards.
- `el1write::agent::agent_recovery` gives a digest and a signature that recover to the agent, without the `sign` feature.
- **Work out the agent before approving it.** The docs of 1.5 said to learn it from who signed the first answer. That is not safe alone: anyone can deliver an answer that they signed themselves. The docs now say to compare the two.

## 1.5.0-beta

The rest of EL1Read, whose interface Kinetiq has published, and EL1Write, HyperCore orders from an Elysium contract. Both are on testnet only; EL1Write is an alpha there. Every 1.4 function and type keeps its signature.

- `el1read`, the reads Elysium adds at `0x8ef`-`0x8ff`:
  - `l2_book` and `l2_book_info`;
  - `order_by_cloid`, `open_orders` and `user_open_orders`, `user_order_statuses` with its window and anchor, `order_status_by_oid` and `order_status_by_cloid`;
  - `user_fills`, `user_twap_slice_fills`, `user_fills_info` and `fills_anchor`;
  - `funding_rate`, `funding_info`, `funding_history` and `funding_anchor`;
  - `price_range` and `bbo_range`, and `mark_px_at`, `oracle_px_at`, `spot_px_at` and `bbo_at` for one of the latest 100 HyperCore heights.
- `el1read` at `0xe15`: `health()` with the published names (`status`, `reason`, `since`, `core_height`, `epoch`), `require_live`, `core_block`, `core_block_at`, `block_time_ms` and `read_cost`. `status()` stays as it was: its `halted` is `reason` not being zero, its `last` is `epoch`.
- `el1read::refusal` says why EL1Read refused a read. `check_reads` checks a set of reads against what one transaction can declare: 32 reads, 8 of them heavy, 256 storage keys. `tier` says which are heavy.
- `el1read::perp_asset` and `perp_index` go between a perp's index and its unified asset id.
- `el1write`:
  - `Action` and `Order` with the payloads of all 25 action ids, batches of 1 to 39 included. The live lane takes every one. The fields of `AgentSendAsset` and `RequestEvmContract` are not in Kinetiq's docs and were not tried on HyperCore.
  - `emit_intent`, with confirmations or `Options`, on either `Lane`; `next_intent_id`, submitters and callback balances.
  - The registry: `link_of`, `set_link`, `advance_highest_r`, the lanes and what callbacks cost.
  - `intents` from a receipt's logs, `cloid_for` and `batch_cloid`, `FillReport`, and `lane_error`.
- `el1write::agent` and `el1write::Answer`, **observed on testnet and not in Kinetiq's docs**, so they can change without notice:
  - `agent::agent` works out the address a HyperCore account has to approve, for the 2 of 32 shards whose parent key is public, and answers `None` for the others.
  - `Answer::signer` and `BatchAnswer::signer` say who signed a callback. An unapproved agent signs too, so a contract can ask for a verdict to learn its agent, whatever the shard. Checked on five real answers of each kind, the batches with one order each, and in the send suite. `dispatched` and `dispatched_batches` read them from a delivery's input.
- The `el1write` example. The send suite has a contract that asks for a verdict and reads who signed it. The live suite waits when a public node says it was asked too often.

## 1.4.0-beta

EL1Read's HyperCore reads, which answer on testnet since 2026-12-24. Kinetiq had not published the interface, so it could change: hence a beta. Every 1.3 function and type keeps its signature.

- `el1read::mark_px`, `oracle_px`, `spot_px`, `bbo`, `position`, `position2`, `spot_balance`, `withdrawable`, `account_margin_summary`, `core_user_exists` and the rest of `0x800`-`0x814`. The addresses, arguments and answers are HyperEVM's: 20 of the 21 gave the same answer on both testnets. `borrow_lend_user_state` refused every input tried, on both.
- `el1read::access_list`, `Client::prepare_with` and `Client::prepare_reading`: a transaction must declare the reads it makes in its access list, or Elysium reverts it with "undeclared precompile read". `rpc::nitro::create_access_list` and `estimate_gas_with` are the calls behind them.
- `Status::is_fresh(max_age_ms)`. When HyperCore data stops arriving, the reads and `height()` keep answering with the last data and no error, so check it first.
- Reads answer for recent blocks only; others revert with `EL1ReadUnavailable(2)`.
- Fixed: `el1read::status()` failed when the second word was more than 1, as it was in the testnet stall of 2026-12-24. `Status::halted` is now true for any value but zero, and `el1read::status_words` gives the numbers.
- The `el1read_reads` example. Live tests hold each read against HyperEVM testnet, and a send test reads from a contract in a transaction.

## 1.3.0

EL1Read's HyperCore height, and a scan of its addresses. Every 1.2 function and type keeps its signature.

- `el1read::height()` and `el1read::HEIGHT`: `0x809` answers with the HyperCore block height, whatever the calldata, the same height `status()` reports in the same block.
- `el1read::scan(calldata)` and `Scanned`: calls all 256 addresses at `0x800`-`0x8ff` in one `eth_call` and gives what each answered. On 2026-12-23 the other 255 still reverted with `EL1ReadUnavailable(2)`.
- Corrected: the docs of 1.2 said every call to `0x800`-`0x8ff` reverts, which is wrong for `0x809`. `el1read::probe` checks `0x800` alone, so it does not notice another address being turned on; `scan` does.
- The `el1read` example shows the height and which addresses answer. The live tests check the height against `status()` and fail when any address other than `0x809` is turned on.

## 1.2.1

Examples only; the API is the same as 1.2.0.

- `el1read_freshness`: each block's HyperCore stamp against `status()` at the same block, and a freshness check, over the latest blocks or any earlier range (`--from`). On 60 sampled testnet blocks, `status()` at a block reported that block's own stamp exactly. A block from the delayed inbox has no stamp and `status()` keeps the last one, so its age grows; during a stall the sequencer stamps the same HyperCore height for about 40 s, and the state stays Fresh until the data is about 2 s old, so a check needs the age as well as the state.
- `el1read_record` and `support/El1Freshness.sol`: a result computed off-chain tied to the HyperCore block it relied on, checked with the SDK and on-chain. `El1Freshness` reads `status()` from a contract, records a result with its Elysium block, HyperCore block and age, and reverts with `NotFresh` when the data is not usable. Deployed on testnet at `0xa2bcd50b4345f140f14cb77c05914297df3c9b39`, verified exact on Conduit's Sourcify. A gas estimate runs in a block not yet made, where the data can look up to about 2 s old; the example asks again when that estimate reverts.

## 1.2.0

EL1Read on Elysium testnet, read from the chain: Kinetiq has not published its interface. Every 1.1 function and type keeps its signature.

- `el1read`: the precompiles a fork put at `0x800`-`0x8ff` and `0xe15` at testnet block 36723025 (2026-12-17 16:00 UTC), ArbOS staying at 61.
- `el1read::status()`: `status()` at `0xe15`, how fresh the HyperCore data is: state, HyperCore height and time, age in milliseconds.
- `el1read::header` and `el1read::parse`: the record each sequenced block carries after ArbOS's `startBlock` arguments, usually a `Stamp` with the HyperCore block it is pinned to, and the milliseconds of the block's time.
- `el1read::probe` and `el1read::unavailable`: reads at `0x800`-`0x8ff` still revert with `EL1ReadUnavailable(uint8)`; the probe says when Kinetiq turns them on.
- `Read::raw`: a read from a call's own calldata, for a precompile whose interface is not published.
- The `el1read` example: each section says what it checks and what to expect. Live tests in `tests/live/el1read.rs`; one fails once reads are on.

## 1.1.1

- Docs only; the API is the same as 1.1.0. The README has an install section and a first example, a section on what is not covered yet, and the crate's description names mainnet, ERC-20 bridging and HyperCore deposit wallets. The crate docs and the reference app's README say what each covers.

## 1.1.0

Mainnet, token bridging and HyperCore deposit wallets. Every 1.0 function and type keeps its signature. A `match` on `Network` that names every variant needs a `Network::Mainnet` arm, and `Network::ALL` has two entries.

- `Network::Mainnet`: chain 99901, settling to HyperEVM (999). Public RPC `https://rpc.elysium.kinetiq.xyz`, Conduit's `https://rpc-elysium-mainnet.t.conduit.xyz`, explorer `https://elysium.kinetiq.xyz`, Conduit's Sourcify. `"mainnet"` and `"main"` parse to it. Testnet stays the default.
- `MAINNET_CHAIN_ID` and `bridge::contracts::MAINNET`, the rollup's contracts on HyperEVM.
- `Network::bridge_url`: `https://elysium.kinetiq.xyz/bridge` on mainnet, and `https://testnet.elysium.kinetiq.xyz/bridge` on testnet, where Kinetiq moved it.
- `Network::faucet`: the faucet page, `None` on mainnet. `Network::faucet_url` on mainnet, which has no faucet, is the bridge page.
- `Network::alchemy_rpc_url` and `Network::alchemy_ws_url`, the endpoints Kinetiq's docs recommend for production.
- `Network::min_base_fee`: 0.5 gwei on mainnet, 0.1 gwei on testnet.
- `Network::token_bridge` and `TokenBridge`: the gateway routers, ERC-20 gateways, `ElysiumBridgeFactory`, `ElysiumMirrorFactory` and `HyperCoreDepositFactory` on both networks; on mainnet also the WHYPE gateways, the mirror gateway and the bridge wallet gateway.
- `Network::tokens` and `Tokens`: the canonical WHYPE and USDC on mainnet.
- `bridge::token`: ERC-20 transfers through the gateway routers. `to_elysium` (from HyperEVM, carrying `TokenFees`) and `to_hyperevm` (from Elysium, no value, no data), the token always named by its HyperEVM address; `gateway`, `elysium_gateway`, `elysium_token`, `hyperevm_token`, `outbound_calldata` and `transfer_id`. `TokenFees::quote` prices the retryable from the gateway's calldata length, HyperEVM's base fee and Elysium's gas price.
- `bridge::mirror`: an Elysium token's wallet and mirror. `create_wallet`, `create_and_register_mirror`, `register_mirror` and `Registration`, and the factories' views.
- `bridge::hypercore`: HyperCore deposit wallets. `create_wallet`, `deposit`, `deposit_for`, `wallet_for`, `predict_wallet`, `wallet_by_salt`, `salt`, `system_address`, `core_wei` and `evm_amount`.
- `client::rpc::nitro::call_with_overrides`, `StateOverride` and `mapping_slot`: `eth_call` with a state override.
- The `chain`, `fees`, `multicall`, `follow` and `stylus` examples take `--network mainnet`, and a new `tokens` example shows a token's gateways, its address on the other chain and the fee to send it.
- The live suite checks every mainnet address and figure against Elysium mainnet and HyperEVM, and simulates each token transfer, a mirror registration and a HyperCore deposit there.

## 1.0.1

- Accepts df-hyperliquid-core 1.x as well as 0.2 (`>=0.2.1, <2`), so a program that depends on df-hyperliquid-core 1.0 and on this crate builds one copy of it. Nothing in this crate's API changed.

## 1.0.0

- First stable release. The API is the same as 0.0.3-beta.
- License changed from BUSL-1.1 to MIT OR Apache-2.0.

## 0.0.3-beta

- Depends on df-hyperliquid-core 0.2.1. Its answers and decoded reads, such as `Log`, are `#[non_exhaustive]` from 0.2.0; nothing in this crate's API changed.
- The deploy docs say CreateX is deployed at its usual address, `0xba5Ed099633D3B313e4D5F7bdc1305d3c28ba5Ed`, on Elysium testnet. They said it was not.

## 0.0.2-beta

- Depends on df-hyperliquid-core 0.1.1, the first stable release, instead of 0.0.10-beta. No change to this crate's API was needed: every type and function it uses from df-hyperliquid-core is the same in 0.1.

## 0.0.1-beta

The first release.
