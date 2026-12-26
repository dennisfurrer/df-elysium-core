# Vault hedge

A React page that hedges a liquidity vault on HyperCore, with `df-elysium-core` and viem. It reads the HYPE that [Pactolus](https://pactolus.fun)' pHYPE-USDC vault holds on Elysium mainnet, and shorts a share of it on HyperCore **testnet**. An example, not audited, and not made by Pactolus. It never sends anything to their vault.

```sh
cd packages/js && pnpm install && pnpm build   # needs Rust, see that README
cd examples/react-hedge && pnpm install && pnpm dev
```

Anyone can look. To send, you need your own `HedgeVault`.

## How it works

1. The page reads the vault, and the price, book and position from EL1Read.
2. It works out the order that brings the short to its target, and makes the payload with `el1write.payload`.
3. The keeper's wallet calls `HedgeVault.hedge(payload)`. The contract checks the order and sends it on. The contract is the sender, as a vault would be, so no key that can trade is kept anywhere.
4. The agent's answer comes back to the contract. The page finds it with `el1write.dispatched`, accepts it only if `el1write.signer` gives the vault's agent, `el1write.agent`, and reads the order back with `el1read.orderByCloid`.

| File | What it has |
|---|---|
| `src/config.ts` | addresses and clients |
| `src/hedge.ts` | all uses of `df-elysium-core`; a keeper can use most of it as it is |
| `src/App.tsx` | the page |
| `contracts/src/HedgeVault.sol` | what a vault needs to hedge |

## Your own vault

1. Send some testnet USDC to the HyperCore account that will trade, from an account that has 1 USDC more for the activation fee. Move it to the perp balance.
2. Deploy, with the keeper, that account, the perp (135 is HYPE) and the largest order times 1e8:

   ```sh
   cd contracts
   forge create src/HedgeVault.sol:HedgeVault --rpc-url https://testnet-rpc.elysium.kinetiq.xyz \
     --interactive --broadcast --constructor-args <keeper> <account> 135 50000000
   ```

3. Put its address in `src/config.ts`.
4. On the page, press **Check the agent** with the keeper's wallet, then **Approve the agent** with the account's. The page works the agent's address out and asks for an answer, which that address has to have signed. The agent can trade and cannot withdraw.

## Good to know

- HyperCore takes orders of $10 and more. The short needs margin: a tenth of its size for HYPE on testnet.
- HyperCore testnet's HYPE book is thin and can have no sellers. Then the short cannot be made smaller, and the page says so.
- The first answer is `notSubmitted`: the agent is not approved yet. It is signed all the same, so the agent can be checked before it is approved. Never approve whoever signed the first answer: anyone can deliver one.
- `batch: { multicall: true }` puts the reads in one call. The public node refuses bursts.
