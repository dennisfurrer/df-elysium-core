//! Many reads in one `eth_call`, each with its own gas.
//!
//! Multicall3 gives every call almost all the gas that is left, and a read HyperCore refuses, such as
//! an unknown asset, uses all it gets. On 2026-12-29 three such reads in one Multicall3 batch made the
//! whole `eth_call` fail with "out of gas". Here each read has at most [`GATHER_GAS`], so a refused one
//! costs the others nothing.

use df_hyperliquid_core::client::evm::abi::AbiError;

use crate::client::Read;
use crate::client::rpc::CallRequest;
use crate::transfer::multicall::Outcome;

/// The gas each call of a [`gather`] gets.
pub const GATHER_GAS: u32 = 200_000;
/// How many different live reads one `eth_call` was seen to answer, on 2026-12-29. The rest fail with
/// `EL1ReadUnavailable(2)`.
pub const MAX_LIVE_READS_PER_CALL: usize = 128;
/// How many different [`Tier::Heavy`](super::Tier) reads one `eth_call` was seen to answer, on
/// 2026-12-29.
pub const MAX_HEAVY_READS_PER_CALL: usize = 16;
/// The most bytes a [`gather`] can answer: the answers and 32 bytes more for each. The node takes what
/// init code returns for a contract's code and refuses more with "max code size exceeded".
pub const MAX_GATHERED: usize = 24_576;
/// The largest init code a node takes, in bytes (EIP-3860).
const MAX_CODE: usize = 49_152;

/// `calls` in one `eth_call`, their outcomes in order: the answer, or what the call reverted with. It
/// runs as init code that is never deployed, so nothing is sent and no contract is needed. Only the
/// address and the calldata of each call count.
///
/// `None` when a call has no address or more than 65,535 bytes of calldata, or all of them together
/// are more than a node takes. When the answers come to more than [`MAX_GATHERED`] the node refuses the
/// whole call: ask for fewer.
///
/// The answers are not all from the same HyperCore block ([`crate::market`] says which are).
#[must_use]
pub fn gather<'a>(calls: impl IntoIterator<Item = &'a CallRequest>) -> Option<Read<Vec<Outcome>>> {
    let mut data = code();
    let mut count = 0u64;
    for call in calls {
        // One word: the gas, the calldata's length and the address. Then the calldata.
        data.extend_from_slice(&u64::from(GATHER_GAS).to_be_bytes());
        data.extend_from_slice(&[0, 0]);
        data.extend_from_slice(&u16::try_from(call.data.len()).ok()?.to_be_bytes());
        data.extend_from_slice(call.to?.bytes());
        data.extend_from_slice(&call.data);
        count += 1;
    }
    if data.len() > MAX_CODE {
        return None;
    }
    let gas = 2_000_000 + count * (u64::from(GATHER_GAS) + 5_000);
    Some(Read::raw(CallRequest { gas: Some(gas), data, ..CallRequest::default() }, outcomes))
}

/// The records the code returns: a word with the success flag above the size, then that many bytes.
fn outcomes(mut answer: &[u8]) -> Result<Vec<Outcome>, AbiError> {
    let short = || AbiError::Type("gather: a record cut short".to_owned());
    let mut found = Vec::new();
    while !answer.is_empty() {
        let (head, rest) = answer.split_first_chunk::<32>().ok_or_else(short)?;
        let [.., a, b, c, d] = *head;
        let size = usize::try_from(u32::from_be_bytes([a, b, c, d])).map_err(|_| short())?;
        let (data, rest) = rest.split_at_checked(size).ok_or_else(short)?;
        found.push(Outcome { success: head[15] == 1, data: data.to_vec() });
        answer = rest;
    }
    Ok(found)
}

/// Copies the records after it to memory, makes each call and returns what each answered.
fn code() -> Vec<u8> {
    const LENGTH: u8 = 85;
    const LOOP: u8 = 13;
    const END: u8 = 78;
    #[rustfmt::skip]
    let code = vec![
        0x60, LENGTH, 0x38, 0x03,       // the records' size: CODESIZE - LENGTH
        0x80, 0x60, LENGTH, 0x60, 0x00, 0x39, // CODECOPY them to 0
        0x80, 0x60, 0x00,               // out = size, in = 0
        0x5b,                           // LOOP: [size, out, in]
        0x82, 0x81, 0x10, 0x15, 0x60, END, 0x57, // to END unless in < size
        0x80, 0x51,                     // the record's word
        0x80, 0x60, 0xa0, 0x1c, 0x61, 0xff, 0xff, 0x16, // its calldata's length
        0x60, 0x00, 0x60, 0x00,         // no answer copied yet
        0x82, 0x85, 0x60, 0x20, 0x01,   // the calldata, at in + 32
        0x85, 0x80, 0x60, 0xc0, 0x1c,   // the address, and the gas above it
        0xfa,                           // STATICCALL
        0x60, 0x80, 0x1b, 0x3d, 0x17,   // success << 128 | RETURNDATASIZE
        0x84, 0x52,                     // MSTORE at out
        0x3d, 0x60, 0x00, 0x85, 0x60, 0x20, 0x01, 0x3e, // RETURNDATACOPY to out + 32
        0x91, 0x90, 0x50, 0x01, 0x60, 0x20, 0x01, // in += 32 + length
        0x90, 0x3d, 0x01, 0x60, 0x20, 0x01, 0x90, // out += 32 + RETURNDATASIZE
        0x60, LOOP, 0x56,               // JUMP
        0x5b,                           // END
        0x50, 0x81, 0x90, 0x03, 0x90, 0xf3, // RETURN from size, out - size bytes
    ];
    code
}

#[cfg(test)]
#[path = "tests/gather.rs"]
mod tests;
