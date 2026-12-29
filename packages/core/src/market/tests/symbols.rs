use super::*;

fn perp(index: u32, name: &str) -> Market {
    Market::perp(PerpIndex::new(0, index).unwrap(), name, 2).unwrap()
}

fn spot(index: u32, name: &str) -> Market {
    Market::spot(SpotIndex::new(index).unwrap(), name, 2, 0).unwrap()
}

#[test]
fn a_name_is_looked_up_in_its_namespace() {
    let mut symbols = Symbols::new(Network::Testnet);
    symbols.insert(perp(135, "HYPE"));
    symbols.insert(spot(1035, "HYPE/USDC"));
    assert_eq!(symbols.perp("HYPE").unwrap().id, MarketId::Perp(PerpIndex::new(0, 135).unwrap()));
    assert_eq!(symbols.spot("HYPE"), Err(NoSymbol::Unknown("HYPE".to_owned())));
    assert_eq!(symbols.perp("hype"), Err(NoSymbol::Unknown("hype".to_owned())), "kPEPE is not KPEPE");
    assert_eq!((symbols.len(), symbols.network()), (2, Network::Testnet));
}

#[test]
fn a_name_two_markets_have_is_not_guessed() {
    let mut symbols = Symbols::new(Network::Testnet);
    symbols.insert(spot(1, "TEST/USDC"));
    symbols.insert(spot(2, "TEST/USDC"));
    assert!(matches!(symbols.spot("TEST/USDC"), Err(NoSymbol::Ambiguous(_, ids)) if ids.len() == 2));
    symbols.insert(spot(2, "NEW/USDC"));
    assert!(symbols.spot("TEST/USDC").is_ok(), "a renamed market gives its old name up");
    assert_eq!(symbols.len(), 2);
}
