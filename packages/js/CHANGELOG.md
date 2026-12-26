# Changelog

The version is that of the crate it is built from. A release of this package alone adds a number: `1.6.0-beta.1`.

## 1.6.0-beta

From df-elysium-core 1.6.0-beta.

- `el1write.agent(emitter, coreAccount, r)`: the address a HyperCore account has to approve, for every account on testnet.
- Approve that address, not whoever signed the first answer, as 1.5 said: anyone can deliver an answer that they signed themselves. `el1write.signer` has to give the same address.
- The example works the agent out, and accepts only answers that it signed.

## 1.5.0-beta

The first release, from df-elysium-core 1.5.0-beta.

- `el1read`: every read of the crate, with `accessList`, `tier`, `refusal`, `isLive`, `perpPrice`, `spotPrice` and `perpAsset`.
- `el1write`: payloads of all actions, the calls to the lanes and the registry, `intents` from a receipt, answers with their `signer`, and fill reports.
- `read` and `elysiumActions` make reads with a viem client.
- Not here: `probe`, `status` and `status_words`, which `scan` and `health` replace, `header` and `parse`, and `agent::agent`, which knows 2 of the 32 shards and needs the curve. `el1write.signer` finds any agent.
