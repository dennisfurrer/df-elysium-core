use crate::market::{Consistency, Origin, PerpIndex, Provenance, Source, Value};

use super::*;

const T: u64 = 1_798_551_899_454;

fn feed(index: u32) -> Feed {
    Feed::Mark(PerpIndex::new(0, index).unwrap())
}

fn view(index: u32, price: u64, height: u64, epoch: u64) -> View {
    let origin = Origin::Pinned(Source { height, time_ms: T + height, epoch: Some(epoch) });
    let provenance = Provenance { origin, execution: None, observed_ms: Some(T + 999_999) };
    View::of(vec![Quote { feed: feed(index), value: Value::Price(price), provenance }])
}

fn price(cache: &Cache, index: u32, now: u64) -> Option<u64> {
    cache.get(feed(index), &Policy::new(1_000), Now::at(T + now)).and_then(|quote| quote.value.price())
}

#[test]
fn a_value_is_given_out_by_the_age_of_its_block() {
    let mut cache = Cache::new();
    cache.keep(&view(3, 5, 10, 0));
    assert_eq!(price(&cache, 3, 1_010), Some(5));
    assert_eq!(price(&cache, 3, 1_011), None, "whenever it arrived");
    assert_eq!(price(&cache, 4, 10), None);
    cache.clear();
    assert_eq!(price(&cache, 3, 10), None);
}

#[test]
fn an_older_block_does_not_replace_a_newer_one() {
    let mut cache = Cache::new();
    cache.keep(&view(3, 5, 10, 0));
    cache.keep(&view(3, 4, 9, 0));
    assert_eq!(price(&cache, 3, 100), Some(5));
    cache.keep(&view(3, 6, 10, 0));
    assert_eq!(price(&cache, 3, 100), Some(6));
    cache.keep(&view(3, 7, 1, 1));
    assert_eq!(price(&cache, 3, 100), Some(7), "heights start over in a new epoch");
}

#[test]
fn only_what_is_missing_is_read_again() {
    let mut cache = Cache::new();
    cache.keep(&view(3, 5, 10, 0));
    let batch = Batch::new(Consistency::Live).feeds([feed(3), feed(4)]);
    let need = |now| cache.missing(&batch, &Policy::new(1_000), Now::at(T + now)).asked().to_vec();
    assert_eq!(need(100), [feed(4)]);
    assert_eq!(need(5_000), [feed(3), feed(4)]);
}
