use crate::el1read::Refusal;

use super::*;

const T: u64 = 1_798_551_899_454;
const SOURCE: Source = Source { height: 832_915_296, time_ms: T, epoch: Some(0) };

fn perp(index: u32) -> PerpIndex {
    PerpIndex::new(0, index).unwrap()
}

fn words(values: &[u64]) -> Vec<u8> {
    values.iter().flat_map(|value| crate::U256::from_u64(*value).to_be_bytes()).collect()
}

fn ok(data: Vec<u8>) -> Outcome {
    Outcome { success: true, data }
}

/// A node's answer to one part: status, block and time, then the feeds' own.
fn answered(status: u64, height: u64, block: u64, feeds: Vec<Outcome>) -> Vec<Outcome> {
    let mut all = vec![
        ok(words(&[status, 0, 0, height, if height == 0 { 0 } else { T }, 0, 246, 0])),
        ok(words(&[block])),
        ok(words(&[T + 246])),
    ];
    all.extend(feeds);
    all
}

/// The dispatcher's `bytes` around an answer.
fn at(values: &[u64]) -> Outcome {
    let inner = words(values);
    ok([words(&[32, inner.len() as u64]), inner].concat())
}

fn unavailable() -> Outcome {
    let mut data = crate::el1read::UNAVAILABLE.to_vec();
    data.extend(words(&[2]));
    Outcome { success: false, data }
}

#[test]
fn a_feed_asked_for_twice_is_read_once() {
    let batch = Batch::new(Consistency::Live).mark(perp(3)).oracle(perp(3)).mark(perp(3)).feeds([
        Feed::Mark(perp(3)),
        Feed::Mark(perp(4)),
        Feed::Mark(perp(4)),
    ]);
    assert_eq!(batch.asked(), [Feed::Mark(perp(3)), Feed::Oracle(perp(3)), Feed::Mark(perp(4))]);
    assert_eq!(batch.access_plan().len(), 3);
}

#[test]
fn parts_keep_to_what_one_call_can_read() {
    let batch = Batch::new(Consistency::Live).feeds((0..200).map(|index| Feed::Mark(perp(index))));
    assert_eq!(batch.parts(None).len(), 2, "128 live reads");
    assert_eq!(batch.parts(Some(SOURCE)).len(), 13, "16 at a height");
    assert!(Batch::new(Consistency::Live).parts(None).is_empty());
}

#[test]
fn live_values_only_report_their_block() {
    let batch = Batch::new(Consistency::Live).mark(perp(3)).bbo(MarketId::Perp(perp(3)));
    let part = &batch.parts(None)[0];
    let feeds = vec![ok(words(&[481_480])), ok(words(&[481_170, 481_280]))];
    let view = part.view(&answered(0, SOURCE.height, 9, feeds)).unwrap().observed_at(T + 700);
    let mark = view.get(Feed::Mark(perp(3))).unwrap();
    assert_eq!((mark.value.price(), mark.provenance.origin), (Some(481_480), Origin::Reported(SOURCE)));
    assert_eq!(mark.provenance.execution, Some(Execution { block: 9, time_ms: T + 246 }));
    assert_eq!(mark.provenance.observed_ms, Some(T + 700));
    assert_eq!(view.get(Feed::Bbo(MarketId::Perp(perp(3)))).unwrap().value.book(), Some((481_170, 481_280)));
    let sure = view.guarantees();
    assert_eq!((sure.same_call, sure.same_elysium_block, sure.same_source), (true, true, false));
    let policy = Policy::new(2_000);
    assert_eq!(view.strict(&policy, &Skew::SAME_SOURCE, view.now()), Err(NotStrict::Apart(Apart::NotProven)));
    assert_eq!(view.strict(&policy, &Skew::within(0, 0), view.now()).unwrap().len(), 2);
}

#[test]
fn values_at_a_height_are_from_it_across_requests() {
    let batch = Batch::new(Consistency::SameSource).mark(perp(3)).oracle(perp(3));
    let part = &batch.parts(Some(SOURCE))[0];
    let first = part.view(&answered(0, SOURCE.height + 5, 9, vec![at(&[481_480]), at(&[481_654])])).unwrap();
    let second = part.view(&answered(0, SOURCE.height + 9, 11, vec![at(&[481_480]), at(&[481_654])])).unwrap();
    let view = first.join(second);
    let sure = view.guarantees();
    assert_eq!((sure.same_call, sure.same_elysium_block, sure.same_source), (false, false, true));
    assert_eq!((view.requests(), view.newest.unwrap().height), (2, SOURCE.height + 9));
    assert_eq!(view.strict(&Policy::new(2_000).pinned(), &Skew::SAME_SOURCE, view.now()).unwrap().len(), 4);
    let near = Policy::new(2_000).max_blocks(8);
    assert!(matches!(
        view.strict(&near, &Skew::SAME_SOURCE, view.now()),
        Err(NotStrict::Unfit(_, Unfit::Behind { blocks: 9, max: 8 }))
    ));
}

#[test]
fn one_failed_feed_leaves_the_others() {
    let batch = Batch::new(Consistency::Live).feeds((0..5).map(|index| Feed::Mark(perp(index))));
    let refused = Outcome { success: false, data: Vec::new() };
    let feeds = vec![ok(words(&[5])), refused, unavailable(), ok(words(&[0])), ok(vec![1, 2])];
    let view = batch.parts(None)[0].view(&answered(0, SOURCE.height, 9, feeds)).unwrap();
    let errors: Vec<_> = view.failures().map(|(_, error)| error.clone()).collect();
    assert_eq!(
        errors[..3],
        [FeedError::Rejected, FeedError::Refused(Refusal::Unavailable { reason: 2 }), FeedError::Zero]
    );
    assert!(matches!(errors[3], FeedError::Unreadable(_)));
    let policy = Policy::new(2_000);
    assert_eq!(
        view.strict(&policy, &Skew::within(0, 0), view.now()),
        Err(NotStrict::Failed(Feed::Mark(perp(1)), FeedError::Rejected))
    );
    let (usable, rest) = view.best_effort(&policy, view.now());
    assert_eq!((usable.len(), rest.len()), (1, 4));
    let (usable, rest) = view.best_effort(&policy, Now::at(T + 2_001));
    assert_eq!((usable.len(), rest.len()), (0, 5), "too old for all");
    assert!(matches!(rest[0].1, NotUsable::Unfit(Unfit::Old { .. })));
}

#[test]
fn an_outage_or_no_pin_is_not_live() {
    let batch = Batch::new(Consistency::Live).mark(perp(3));
    let view = |status, height| batch.parts(None)[0].view(&answered(status, height, 9, vec![ok(words(&[5]))])).unwrap();
    let (policy, skew) = (Policy::new(2_000), Skew::within(0, 0));
    let down = view(2, SOURCE.height);
    assert_eq!(down.strict(&policy, &skew, down.now()), Err(NotStrict::NotLive(Condition::Down)));
    let unpinned = view(0, 0);
    assert_eq!(unpinned.newest, None);
    assert_eq!(unpinned.quotes().next().unwrap().provenance.origin, Origin::Missing);
    assert!(matches!(unpinned.strict(&policy, &skew, unpinned.now()), Err(NotStrict::Unfit(_, Unfit::Missing))));
}

#[test]
fn an_answer_cut_short_is_an_error() {
    let part = &Batch::new(Consistency::Live).mark(perp(3)).mark(perp(4)).parts(None)[0];
    assert_eq!(part.view(&answered(0, 1, 9, vec![ok(words(&[5]))])), Err(MarketError::Short));
    assert_eq!(part.view(&[]), Err(MarketError::Short));
}
