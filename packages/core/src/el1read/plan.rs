//! What a transaction declares to make its reads, checked against the limits and open to inspection.

use std::collections::{BTreeMap, BTreeSet};

use df_hyperliquid_core::client::evm::tx::AccessItem;

use crate::client::Read;
use crate::client::rpc::CallRequest;
use crate::utils::Address;

use super::{HEIGHT, Tier, TooMuch, access_list, check_reads, is_read_address, tier};

/// The gas an access list adds to a transaction for each address in it, and for each storage key.
const ADDRESS_GAS: u64 = 2_400;
const KEY_GAS: u64 = 1_900;

/// One read a transaction declares.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Declared {
    pub address: Address,
    pub calldata: Vec<u8>,
    pub tier: Tier,
}

/// The reads of one transaction. Collect them with [`read`](AccessPlan::read) and
/// [`call`](AccessPlan::call), join plans with [`with`](AccessPlan::with), and take the list from
/// [`list`](AccessPlan::list), which refuses more than a transaction can declare.
///
/// The same reads give the same list, whatever the order they came in, and a read twice is there
/// once. Reads that need no declaration, and calls to other contracts, are left out.
///
/// It declares the reads you name, not the ones a contract makes: name every read of every contract
/// the transaction runs, with the exact arguments. [`missing_from`](AccessPlan::missing_from) compares
/// it with the list a node makes from running the call
/// ([`create_access_list`](crate::client::rpc::nitro::create_access_list)).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccessPlan {
    reads: BTreeSet<([u8; 20], Vec<u8>)>,
}

impl AccessPlan {
    #[must_use]
    pub fn new() -> AccessPlan {
        AccessPlan::default()
    }

    /// Declares `read` too.
    #[must_use]
    pub fn read<T>(self, read: &Read<T>) -> AccessPlan {
        self.call(&read.call)
    }

    /// Declares a read given as a call.
    #[must_use]
    pub fn call(mut self, call: &CallRequest) -> AccessPlan {
        if let Some(to) = call.to.filter(|to| is_read_address(*to) && *to != HEIGHT) {
            self.reads.insert((*to.bytes(), call.data.clone()));
        }
        self
    }

    /// Declares what `other` declares too.
    #[must_use]
    pub fn with(mut self, other: AccessPlan) -> AccessPlan {
        self.reads.extend(other.reads);
        self
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.reads.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.reads.is_empty()
    }

    /// What it declares, by address and then calldata.
    pub fn declared(&self) -> impl Iterator<Item = Declared> + '_ {
        self.reads.iter().map(|(address, calldata)| {
            let address = Address::from_bytes(*address);
            // An address without a read counts as the dearer tier; the chain refuses it anyway.
            Declared { address, calldata: calldata.clone(), tier: tier(address).unwrap_or(Tier::Heavy) }
        })
    }

    fn calls(&self) -> Vec<CallRequest> {
        self.reads.iter().map(|(to, data)| CallRequest::to(Address::from_bytes(*to), data.clone())).collect()
    }

    /// The access list, or why one transaction cannot declare these reads.
    pub fn list(&self) -> Result<Vec<AccessItem>, TooMuch> {
        let calls = self.calls();
        check_reads(&calls)?;
        // The limits just checked are inside what the format holds.
        access_list(&calls).ok_or(TooMuch::Reads(calls.len()))
    }

    /// The gas the list adds to the transaction before it runs.
    pub fn intrinsic_gas(&self) -> Result<u64, TooMuch> {
        let gas = |item: &AccessItem| ADDRESS_GAS + KEY_GAS * item.storage_keys.len() as u64;
        Ok(self.list()?.iter().map(gas).sum())
    }

    /// The entries of `other` that this plan's list does not have, address by address. Empty when the
    /// plan declares everything `other` does.
    ///
    /// Reads whose calldata is not one word are numbered across the whole list, so when the two lists
    /// have different ones of those, more of their entries differ than reads are missing.
    pub fn missing_from(&self, other: &[AccessItem]) -> Result<Vec<AccessItem>, TooMuch> {
        let mut ours: BTreeMap<[u8; 20], BTreeSet<[u8; 32]>> = BTreeMap::new();
        for item in self.list()? {
            ours.entry(*item.address.bytes()).or_default().extend(item.storage_keys.iter().map(|key| key.0));
        }
        let mut missing = Vec::new();
        for item in other {
            let ours = ours.get(item.address.bytes());
            let has = |key: &[u8; 32]| ours.is_some_and(|keys| keys.contains(key));
            let storage_keys: Vec<_> = item.storage_keys.iter().filter(|key| !has(&key.0)).copied().collect();
            if !storage_keys.is_empty() {
                missing.push(AccessItem { address: item.address, storage_keys });
            }
        }
        Ok(missing)
    }
}

#[cfg(test)]
#[path = "tests/plan.rs"]
mod tests;
