//! The codes of Kinetiq's docs, and the hooks' selectors.

use crate::utils::hex;

use super::*;

#[test]
fn hooks_have_the_published_selectors() {
    let hooks = [(ON_VERDICT, "cee539e2"), (ON_BATCH_VERDICT, "60df6ab0"), (ON_FILL_VERDICT, "31e5a612")];
    for (hook, selector) in hooks {
        assert_eq!(hex::encode(&hook.selector()), selector, "{}", hook.signature);
    }
}

#[test]
fn codes_go_both_ways() {
    for code in 0..=9 {
        assert_eq!(Verdict::from_code(code).code(), code);
        assert_eq!(ElementStatus::from_code(code).code(), code);
    }
    assert_eq!((Verdict::from_code(0), ElementStatus::from_code(9)), (Verdict::Other(0), ElementStatus::Other(9)));
}

#[test]
fn only_a_refusal_ends_an_action() {
    let dead: Vec<u8> = (0..=9).filter(|code| Verdict::from_code(*code).is_dead()).collect();
    assert_eq!(dead, [2, 3, 4], "unknown, partial and unnamed codes stay open");
}
