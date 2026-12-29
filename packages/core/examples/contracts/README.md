# HyperCore prices in a contract

Examples, not audited. EL1Read is on Elysium testnet only.

| File | What it shows |
|---|---|
| `src/CorePrices.sol` | reading prices with a freshness check, their source, decimals and rounding |
| `src/MarketReader.sol` | several mark prices of one HyperCore block |
| `src/CrossRate.sol` | one perp priced in another, such as BTC/HYPE, and the inverse |

```sh
forge test
```

- **In a transaction** all prices are from the block's pin, so from one HyperCore block. **In an `eth_call`** they are not, even in one call: use `market::Batch` with `Consistency::SameSource` off-chain.
- Every transaction that reads has to declare its reads in the access list, the deployment too. `el1read::AccessPlan` makes the list; `market_access_list` shows it.
- Kinetiq's own [`elysium-lib`](https://github.com/kinetiq-research/elysium-lib) has every read. These are small enough to read in one go.
