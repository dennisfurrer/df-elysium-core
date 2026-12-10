//! Token bridging and HyperCore deposit wallets on Elysium mainnet and HyperEVM, read only: every
//! router, factory and wallet read answers as Kinetiq's docs say, and each transfer this crate
//! builds is simulated with `eth_call` where it would be sent, its approval and balance set by a
//! state override. Nothing is ever sent.
//!
//! The pairs are live ones: USDC (canonical), Kinetiq's PROBE token (a mirror pair) and EACCAT,
//! HyperCore spot token 1332, linked to a deposit wallet whose underlying is an Elysium mirror.

use df_elysium_core::bridge::{hypercore, mirror, token};
use df_elysium_core::client::native::Native;
use df_elysium_core::client::rpc::nitro::{StateOverride, call_with_overrides, mapping_slot};
use df_elysium_core::client::rpc::{RpcError, run};
use df_elysium_core::client::{Arg, BlockTag, Call, LogFilter, Rpc};
use df_elysium_core::transfer::erc20;
use df_elysium_core::utils::{Address, keccak256};
use df_elysium_core::{B256, Client, Network, U256};

use crate::support::address;

const MAINNET: Network = Network::Mainnet;
const USDC_ON_HYPEREVM: &str = "0xb88339CB7199b77E23DB6E890353E22632Ba630f";
const WHYPE_ON_HYPEREVM: &str = "0x5555555555555555555555555555555555555555";
const PROBE: &str = "0x8484a00afaed93b7c0c980c99adb5715a3b6235f";
const EACCAT_WALLET: &str = "0x86f273a9dfb892cb09d9e54fd2e72f2e41f8141f";
/// Who the simulations send from: an address with nothing, given what each call needs.
const SENDER: &str = "0x00000000000000000000000000000000000c0ffe";
/// OpenZeppelin 5's upgradeable ERC-20 storage (ERC-7201): `_balances` here, `_allowances` one on.
const OZ_ERC20: &str = "0x52c63247e1f47db19d5ce0460030c497f067ca4cebf71ba98eeadabe20bace00";

fn elysium() -> Client<Native> {
    Client::reader(Native::new(), MAINNET)
}

fn hyperevm() -> Rpc<Native> {
    Rpc::new(Native::new(), MAINNET.hyperliquid().evm_rpc_url())
}

fn slot(n: u64) -> B256 {
    B256(U256::from_u64(n).to_be_bytes())
}

fn word(value: U256) -> B256 {
    B256(value.to_be_bytes())
}

fn plus_one(slot: B256) -> B256 {
    word(U256::from_be_bytes(slot.0).saturating_add(U256::ONE))
}

/// `token`'s balance and allowance to `spender` set for `owner`, where the token keeps them at
/// `balances` and `allowances`, and `owner` given a HYPE for value and gas.
fn funded(
    token: Address,
    balances: B256,
    allowances: B256,
    owner: Address,
    spender: Address,
    amount: U256,
) -> Vec<StateOverride> {
    vec![
        StateOverride {
            address: owner,
            balance: Some(U256::from_u64(1_000_000_000_000_000_000)),
            state_diff: Vec::new(),
        },
        StateOverride {
            address: token,
            balance: None,
            state_diff: vec![
                (mapping_slot(owner, balances), word(amount)),
                (mapping_slot(spender, mapping_slot(owner, allowances)), word(amount)),
            ],
        },
    ]
}

async fn simulate<H: df_elysium_core::client::Http>(
    rpc: &Rpc<H>,
    call: &Call,
    overrides: &[StateOverride],
) -> Result<Vec<u8>, RpcError> {
    run(rpc, call_with_overrides(Some(address(SENDER)), call, BlockTag::Latest, overrides)).await
}

#[tokio::test]
#[ignore = "mainnet"]
async fn a_hyperevm_token_s_representation_and_gateways_are_the_ones_the_docs_name() {
    let (client, parent) = (elysium(), hyperevm());
    let (bridge, tokens) = (MAINNET.token_bridge(), MAINNET.tokens().unwrap());
    let usdc = address(USDC_ON_HYPEREVM);
    assert_eq!(token::elysium_token(MAINNET, usdc).on(&parent, BlockTag::Latest).await, Ok(tokens.usdc));
    assert_eq!(client.read(&token::hyperevm_token(tokens.usdc)).await, Ok(usdc));
    assert_eq!(token::gateway(MAINNET, usdc).on(&parent, BlockTag::Latest).await, Ok(bridge.hyperevm_erc20_gateway));
    assert_eq!(client.read(&token::elysium_gateway(MAINNET, usdc)).await, Ok(bridge.elysium_erc20_gateway));
    // WHYPE has its own gateways, and Elysium's WHYPE is HyperEVM's, bridged.
    let whype = address(WHYPE_ON_HYPEREVM);
    assert_eq!(
        token::gateway(MAINNET, whype).on(&parent, BlockTag::Latest).await,
        Ok(bridge.hyperevm_whype_gateway.unwrap())
    );
    assert_eq!(token::elysium_token(MAINNET, whype).on(&parent, BlockTag::Latest).await, Ok(tokens.whype));
}

#[tokio::test]
#[ignore = "mainnet"]
async fn usdc_deposited_from_hyperevm_is_paid_for_exactly_and_refused_one_wei_short() {
    let (client, parent) = (elysium(), hyperevm());
    let (usdc, sender, amount) = (address(USDC_ON_HYPEREVM), address(SENDER), U256::from_u64(1_000_000));
    let gateway = token::gateway(MAINNET, usdc).on(&parent, BlockTag::Latest).await.unwrap();
    let calldata =
        token::outbound_calldata(gateway, usdc, sender, sender, amount).on(&parent, BlockTag::Latest).await.unwrap();
    let fees =
        token::TokenFees::quote(calldata.len(), parent.gas_price().await.unwrap(), client.gas_price().await.unwrap());
    let call = token::to_elysium(MAINNET, usdc, sender, amount, &fees).unwrap();
    // Circle's FiatToken keeps balances at slot 9 and allowances at slot 10.
    let overrides = funded(usdc, slot(9), slot(10), sender, gateway, amount);
    let answer = simulate(&parent, &call, &overrides).await.unwrap();
    assert!(token::transfer_id(&answer).unwrap() > U256::from_u64(0x29_bf1e), "the inbox's message number");

    let short = Call { value: call.value.checked_sub(U256::ONE).unwrap(), ..call.clone() };
    let refused = simulate(&parent, &short, &overrides).await.unwrap_err();
    assert!(format!("{refused:?}").contains("0x7040b58c"), "{refused:?}");
    let unapproved = funded(usdc, slot(9), slot(10), sender, Address::ZERO, amount);
    assert!(simulate(&parent, &call, &unapproved).await.is_err(), "the gateway is the spender");
}

#[tokio::test]
#[ignore = "mainnet"]
async fn usdc_sent_back_from_elysium_burns_with_no_value_and_refuses_data() {
    let client = elysium();
    let (usdc, rep) = (address(USDC_ON_HYPEREVM), MAINNET.tokens().unwrap().usdc);
    // A recent receiver of USDC on Elysium that still holds a dollar.
    let head = client.block_number().await.unwrap();
    let transfer = B256(keccak256(b"Transfer(address,address,uint256)"));
    let filter = LogFilter {
        from_block: Some(BlockTag::Number(head - 1_000)),
        to_block: Some(BlockTag::Number(head)),
        address: vec![rep],
        topics: vec![Some(vec![transfer])],
        ..LogFilter::default()
    };
    let amount = U256::from_u64(1_000_000);
    let mut holder = None;
    for log in client.logs(&filter).await.unwrap().iter().rev() {
        let receiver = Address::from_bytes(log.topics[2].0[12..].try_into().unwrap());
        if client.read(&erc20::balance(rep, receiver)).await.unwrap() >= amount {
            holder = Some(receiver);
            break;
        }
    }
    let holder = holder.expect("someone received USDC in the last thousand blocks and kept a dollar");
    let call = token::to_hyperevm(MAINNET, usdc, holder, amount);
    let answer = run(client.rpc(), call_with_overrides(Some(holder), &call, BlockTag::Latest, &[])).await.unwrap();
    assert!(token::transfer_id(&answer).is_some(), "ArbSys's send id");
    let args =
        [Arg::Address(usdc), Arg::Address(holder), Arg::Uint(amount), Arg::u64(0), Arg::u64(0), Arg::Bytes(&[1])];
    let with_data = Call { data: token::OUTBOUND_TRANSFER.calldata(&args), ..call.clone() };
    let refused =
        run(client.rpc(), call_with_overrides(Some(holder), &with_data, BlockTag::Latest, &[])).await.unwrap_err();
    assert!(format!("{refused:?}").contains("EXTRA_DATA_DISABLED"), "{refused:?}");
}

#[tokio::test]
#[ignore = "mainnet"]
async fn the_probe_pair_reads_the_same_from_both_chains_and_locks_and_releases() {
    let (client, parent) = (elysium(), hyperevm());
    let bridge = MAINNET.token_bridge();
    let probe = address(PROBE);
    let metadata = mirror::Metadata {
        name: client.read(&erc20::name(probe)).await.unwrap(),
        symbol: client.read(&erc20::symbol(probe)).await.unwrap(),
        decimals: client.read(&erc20::decimals(probe)).await.unwrap(),
    };
    let wallet = client.read(&mirror::wallet_for(MAINNET, probe)).await.unwrap();
    let mirrored = client.read(&mirror::mirror_of(MAINNET, probe)).await.unwrap();
    assert_ne!(wallet, Address::ZERO, "paired");
    assert_eq!(client.read(&mirror::predict_wallet(MAINNET, probe)).await, Ok(wallet));
    let on_hyperevm = |read: df_elysium_core::client::Read<Address>| {
        let parent = &parent;
        async move { read.on(parent, BlockTag::Latest).await.unwrap() }
    };
    assert_eq!(on_hyperevm(mirror::predict_mirror(MAINNET, probe, &metadata)).await, mirrored);
    assert_eq!(on_hyperevm(mirror::mirror_for(MAINNET, probe, &metadata)).await, mirrored);
    assert_eq!(on_hyperevm(mirror::wallet_of(MAINNET, mirrored)).await, wallet);
    assert_eq!(on_hyperevm(mirror::elysium_token_of(MAINNET, mirrored)).await, probe);
    assert_eq!(
        on_hyperevm(mirror::elysium_token_of(MAINNET, address(USDC_ON_HYPEREVM))).await,
        Address::ZERO,
        "not a mirror"
    );
    let (elysium_factory, hyperevm_factory) = (bridge.elysium_bridge_factory, bridge.hyperevm_mirror_factory);
    let here = client.read(&mirror::wallet_init_code_hash(elysium_factory)).await.unwrap();
    let there = mirror::wallet_init_code_hash(hyperevm_factory).on(&parent, BlockTag::Latest).await.unwrap();
    assert_eq!(here, there, "both chains derive wallets alike");
    let here = client.read(&mirror::mirror_init_code_hash(elysium_factory)).await.unwrap();
    let there = mirror::mirror_init_code_hash(hyperevm_factory).on(&parent, BlockTag::Latest).await.unwrap();
    assert_eq!(here, there, "and mirrors");

    // Lock on Elysium: PROBE is OpenZeppelin 5's plain ERC-20, balances at slot 0 and allowances
    // at 1, approved to the wallet.
    let (sender, amount) = (address(SENDER), U256::from_u64(1_000_000_000_000_000_000));
    let lock = token::to_hyperevm(MAINNET, mirrored, sender, amount);
    let overrides = funded(probe, slot(0), slot(1), sender, wallet, amount);
    assert!(token::transfer_id(&simulate(client.rpc(), &lock, &overrides).await.unwrap()).is_some());
    let named_wrong = token::to_hyperevm(MAINNET, probe, sender, amount);
    let refused = simulate(client.rpc(), &named_wrong, &overrides).await.unwrap_err();
    assert!(format!("{refused:?}").contains("TOKEN_NOT_DEPLOYED"), "a transfer names the mirror: {refused:?}");

    // Release on HyperEVM: the mirror burns with no approval.
    let mirror_gateway = token::gateway(MAINNET, mirrored).on(&parent, BlockTag::Latest).await.unwrap();
    assert_eq!(Some(mirror_gateway), bridge.hyperevm_mirror_gateway);
    let calldata = token::outbound_calldata(mirror_gateway, mirrored, sender, sender, amount)
        .on(&parent, BlockTag::Latest)
        .await
        .unwrap();
    let fees =
        token::TokenFees::quote(calldata.len(), parent.gas_price().await.unwrap(), client.gas_price().await.unwrap());
    let release = token::to_elysium(MAINNET, mirrored, sender, amount, &fees).unwrap();
    let ns = address_word(OZ_ERC20);
    let overrides = funded(mirrored, ns, plus_one(ns), sender, Address::ZERO, amount);
    assert!(token::transfer_id(&simulate(&parent, &release, &overrides).await.unwrap()).is_some());

    // Registering the pair again re-sends both messages, at exactly its value.
    let registration = mirror::Registration::from_fees(fees, sender);
    let again = mirror::register_mirror(MAINNET, mirrored, &registration).unwrap();
    let rich = [StateOverride {
        address: sender,
        balance: Some(U256::from_u64(1_000_000_000_000_000_000)),
        state_diff: Vec::new(),
    }];
    simulate(&parent, &again, &rich).await.unwrap();
    let mismatched = Call { value: again.value.saturating_add(U256::ONE), ..again.clone() };
    let refused = simulate(&parent, &mismatched, &rich).await.unwrap_err();
    assert!(format!("{refused:?}").contains("0x4a094431"), "MsgValueMismatch(uint256,uint256): {refused:?}");
    let existing = mirror::create_and_register_mirror(MAINNET, probe, &metadata, &registration).unwrap();
    let refused = simulate(&parent, &existing, &rich).await.unwrap_err();
    assert!(format!("{refused:?}").contains("0x1c3198a5"), "L1MirrorExists(bytes32,address): {refused:?}");
}

fn address_word(text: &str) -> B256 {
    text.parse().unwrap()
}

#[tokio::test]
#[ignore = "mainnet"]
async fn a_hypercore_deposit_wallet_derives_from_its_salt_and_takes_only_whole_core_wei() {
    let parent = hyperevm();
    let wallet = address(EACCAT_WALLET);
    let underlying = hypercore::underlying(wallet).on(&parent, BlockTag::Latest).await.unwrap();
    let index = hypercore::ticker_index(wallet).on(&parent, BlockTag::Latest).await.unwrap();
    assert_eq!(index, 1332);
    assert_eq!(
        hypercore::wallet_system_address(wallet).on(&parent, BlockTag::Latest).await,
        Ok(hypercore::system_address(index))
    );
    let stored = parent
        .storage_at(wallet, U256::from_be_bytes(keccak256(b"HyperCore deployer")), BlockTag::Latest)
        .await
        .unwrap();
    let deployer = Address::from_bytes(stored.0[12..].try_into().unwrap());
    let read = |read: Option<df_elysium_core::client::Read<Address>>| {
        let parent = &parent;
        async move { read.unwrap().on(parent, BlockTag::Latest).await.unwrap() }
    };
    assert_eq!(read(hypercore::wallet_for(MAINNET, underlying, index, deployer)).await, wallet);
    assert_eq!(read(hypercore::predict_wallet(MAINNET, underlying, index, deployer)).await, wallet);
    assert_eq!(read(hypercore::wallet_by_salt(MAINNET, hypercore::salt(underlying, index, deployer))).await, wallet);

    // The underlying is an Elysium mirror: OpenZeppelin 5's upgradeable storage. 18 decimals
    // against HyperCore's 8: whole HyperCore wei are 10^10 units.
    let (sender, amount) = (address(SENDER), U256::from_u64(1_000_000_000_000_000_000));
    assert_eq!(hypercore::core_wei(amount, 10), Ok(U256::from_u64(100_000_000)));
    let ns = address_word(OZ_ERC20);
    let overrides = funded(underlying, ns, plus_one(ns), sender, wallet, amount);
    simulate(&parent, &hypercore::deposit(wallet, amount), &overrides).await.unwrap();
    simulate(
        &parent,
        &hypercore::deposit_for(wallet, address("0x582528641b1Eb420C57a335a747b374cD36d885d"), amount),
        &overrides,
    )
    .await
    .unwrap();
    let unaligned = amount.saturating_add(U256::ONE);
    let overrides = funded(underlying, ns, plus_one(ns), sender, wallet, unaligned);
    let refused = simulate(&parent, &hypercore::deposit(wallet, unaligned), &overrides).await.unwrap_err();
    assert!(format!("{refused:?}").contains("0x1f348bd4"), "AmountNotCoreAligned(uint256,uint256): {refused:?}");
}
