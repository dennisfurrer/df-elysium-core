# Changelog

The version is that of the crate it is built from. A release of this package alone adds a number: `1.5.0-beta.1`.

## 1.5.0-beta

The first release, from df-elysium-core 1.5.0-beta.

- `el1read`: every read of the crate, with `accessList`, `tier`, `refusal`, `isLive`, `perpPrice`, `spotPrice` and `perpAsset`.
- `el1write`: payloads of all actions, the calls to the lanes and the registry, `intents` from a receipt, answers with their `signer`, and fill reports.
- `read` and `elysiumActions` make reads with a viem client.
- Not here: `probe`, `status` and `status_words`, which `scan` and `health` replace, `header` and `parse`, and `agent::agent`, which knows 2 of the 32 shards and needs the curve. `el1write.signer` finds any agent.
