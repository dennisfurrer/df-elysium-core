use super::*;

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

fn perp(sz: u8) -> Market {
    Market::perp(PerpIndex::new(0, 3).unwrap(), "BTC", sz).unwrap()
}

#[test]
fn a_number_means_another_market_in_each_namespace() {
    let hip3 = MarketId::Perp(PerpIndex::from_id(10_001).unwrap());
    let spot = MarketId::Spot(SpotIndex::new(1).unwrap());
    assert_eq!(hip3.asset().unwrap().id(), 110_001);
    assert_eq!(spot.asset().unwrap().id(), 10_001);
    for id in
        [hip3, spot, MarketId::Perp(PerpIndex::new(0, 0).unwrap()), MarketId::Spot(SpotIndex::new(89_999).unwrap())]
    {
        assert_eq!(MarketId::from_asset(id.asset().unwrap()), Some(id), "there and back");
    }
    assert_eq!(PerpIndex::from_id(10_001).unwrap().dex(), 1);
    assert_eq!(PerpIndex::new(0, 10_000), None);
    assert_eq!(PerpIndex::from_id(99_900_000), None, "outcomes begin there");
    assert_eq!(SpotIndex::new(90_000), None);
    assert_eq!(MarketId::from_asset(Asset::from_id(100_000_040)), None);
}

#[test]
fn prices_and_sizes_go_there_and_back_exactly() {
    for sz in 0..=6 {
        let market = perp(sz);
        assert_eq!(market.px_decimals() + sz, 6);
        for raw in [0, 1, 9, 10, 481_481, u64::MAX] {
            assert_eq!(market.raw_price(market.price(raw)), Ok(raw));
            assert_eq!(market.raw_size(market.size(raw)), Ok(raw));
        }
    }
    let spot = Market::spot(SpotIndex::new(1035).unwrap(), "HYPE/USDC", 2, USDC).unwrap();
    assert_eq!(spot.price(68_302_000), dec("68.302"));
    assert_eq!(perp(5).price(481_480), dec("48148"));
    assert!(Market::perp(PerpIndex::new(0, 3).unwrap(), "X", 7).is_none());
    assert!(Market::spot(SpotIndex::new(1).unwrap(), "X", 9, USDC).is_none());
}

#[test]
fn what_does_not_fit_is_refused_or_rounded_as_asked() {
    let btc = perp(5);
    assert_eq!(btc.raw_price(dec("48148.15")), Err(BadScale::TooFine { places: 2, decimals: 1 }));
    assert_eq!(btc.raw_price_rounded(dec("48148.15"), Round::Down), Ok(481_481));
    assert_eq!(btc.raw_price_rounded(dec("48148.15"), Round::Up), Ok(481_482));
    assert_eq!(btc.raw_price_rounded(dec("48148.14"), Round::Nearest), Ok(481_481));
    assert_eq!(btc.raw_price(dec("-1")), Err(BadScale::Negative));
    assert_eq!(btc.raw_size(dec("184467440737095.51616")), Err(BadScale::TooLarge), "2^64 of the last decimal");
    assert_eq!(btc.raw_size(dec("184467440737095.51615")), Ok(u64::MAX));
}

#[test]
fn an_order_price_has_five_digits_or_is_whole() {
    let round = |sz, text: &str, how| perp(sz).order_price(dec(text), how).to_string();
    assert_eq!(round(5, "48148.7", Round::Down), "48148");
    assert_eq!(round(5, "48148.7", Round::Up), "48149");
    assert_eq!(round(2, "68.30249", Round::Down), "68.302");
    assert_eq!(round(2, "0.00012349", Round::Up), "0.0002", "four decimals at most");
    assert_eq!(round(0, "0.01234567", Round::Nearest), "0.012346");
    assert_eq!(round(5, "123456", Round::Down), "123456", "a whole number has no limit");
    assert_eq!(round(2, "9.99996", Round::Up), "10");
}
