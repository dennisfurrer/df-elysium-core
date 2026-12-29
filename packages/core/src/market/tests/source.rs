use super::*;

const T: u64 = 1_798_551_899_454;

fn at(height: u64, time_ms: u64) -> Source {
    Source { height, time_ms, epoch: Some(0) }
}

#[test]
fn age_is_from_the_source_block_to_now() {
    let policy = Policy::new(2_000);
    let origin = Origin::Reported(at(10, T));
    assert_eq!(policy.check(origin, Now::at(T + 2_000)), Ok(()), "the limit itself passes");
    assert_eq!(policy.check(origin, Now::at(T + 2_001)), Err(Unfit::Old { age_ms: 2_001, max_ms: 2_000 }));
    assert_eq!(policy.check(origin, Now::at(T - 1_000)), Ok(()));
    assert_eq!(policy.check(origin, Now::at(T - 1_001)), Err(Unfit::Ahead { ahead_ms: 1_001, max_ms: 1_000 }));
    assert_eq!(Policy::new(u64::MAX).check(Origin::Pinned(at(1, 1)), Now::at(u64::MAX)), Ok(()));
}

#[test]
fn a_missing_or_invalid_source_is_its_own_answer() {
    let (policy, now) = (Policy::new(2_000), Now::at(T));
    assert_eq!(policy.check(Origin::Missing, now), Err(Unfit::Missing));
    assert_eq!(policy.allow_missing().check(Origin::Missing, now), Ok(()));
    for source in [at(0, T), at(5, 0)] {
        assert_eq!(policy.allow_missing().check(Origin::Pinned(source), now), Err(Unfit::Invalid));
    }
    assert_eq!(policy.pinned().check(Origin::Reported(at(5, T)), now), Err(Unfit::NotPinned));
    assert_eq!(policy.pinned().check(Origin::Pinned(at(5, T)), now), Ok(()));
}

#[test]
fn blocks_are_counted_only_within_an_epoch() {
    let policy = Policy::new(2_000).max_blocks(3);
    let origin = Origin::Pinned(at(10, T));
    assert_eq!(policy.check(origin, Now::at(T)), Err(Unfit::NewestUnknown));
    assert_eq!(policy.check(origin, Now::at(T).with_newest(at(13, T))), Ok(()));
    assert_eq!(policy.check(origin, Now::at(T).with_newest(at(14, T))), Err(Unfit::Behind { blocks: 4, max: 3 }));
    assert_eq!(policy.check(origin, Now::at(T).with_newest(at(9, T))), Ok(()), "newer than the newest known");
    let other = Source { epoch: Some(1), ..at(11, T) };
    assert_eq!(policy.check(origin, Now::at(T).with_newest(other)), Err(Unfit::OtherEpoch));
}

#[test]
fn one_reported_block_is_not_proof_of_one_source() {
    let (pinned, reported) = (Origin::Pinned(at(10, T)), Origin::Reported(at(10, T)));
    assert!(Spread::of([pinned, pinned]).unwrap().same_source());
    assert!(!Spread::of([pinned, reported]).unwrap().same_source());
    assert_eq!(Skew::SAME_SOURCE.check([pinned, reported]), Err(Apart::NotProven));
    assert!(Skew::within(0, 0).check([reported, reported]).is_ok());
    assert_eq!(Skew::within(0, 0).proven().check([reported, reported]), Err(Apart::NotProven));
}

#[test]
fn skew_is_between_the_first_and_the_last() {
    let of = |height, ms| Origin::Pinned(at(height, T + ms));
    let spread = Spread::of([of(12, 100), of(10, 0), of(15, 260)]).unwrap();
    assert_eq!((spread.blocks, spread.ms, spread.proven), (5, 260, true));
    assert!(Skew::within(5, 260).check([of(10, 0), of(15, 260)]).is_ok());
    for skew in [Skew::within(4, 260), Skew::within(5, 259)] {
        assert_eq!(skew.check([of(10, 0), of(15, 260)]), Err(Apart::TooFar { blocks: 5, ms: 260 }));
    }
    assert_eq!(Spread::of([of(1, 0), Origin::Missing]), Err(Apart::Unknown));
    let unknown = Origin::Pinned(Source { epoch: None, ..at(1, T) });
    let other = Origin::Pinned(Source { epoch: Some(1), ..at(1, T) });
    assert!(Spread::of([of(1, 0), unknown]).is_ok());
    assert_eq!(Spread::of([unknown, of(1, 0), other]), Err(Apart::OtherEpoch), "whatever comes first");
    assert!(Spread::of([]).unwrap().same_source());
}
