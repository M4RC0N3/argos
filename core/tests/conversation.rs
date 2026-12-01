//! Whether a closed row has a conversation to resume (69838f03): "Retomar todas" counted every
//! closed row with an id, the empty ones too, whose conversation Claude Code never wrote down, so
//! with only those left the button showed and its click opened nothing. argosd tells the window,
//! per closed row, and the window counts only the rows it does not say are empty.

use argos_core::conversation::{AGAIN_AFTER, Known, due, empty};

#[test]
fn an_id_never_looked_up_is_looked_up() {
    assert!(due(None, 1_000));
}

#[test]
fn a_conversation_found_is_never_looked_up_again() {
    // Claude Code never takes a conversation back.
    let found = Known {
        written: true,
        at: 1_000,
    };
    assert!(!due(Some(found), 1_000 + AGAIN_AFTER * 100));
}

#[test]
fn one_not_found_is_looked_up_again_a_minute_later_not_at_every_turn() {
    let missing = Known {
        written: false,
        at: 1_000,
    };
    assert!(!due(Some(missing), 1_000 + AGAIN_AFTER - 1));
    assert!(due(Some(missing), 1_000 + AGAIN_AFTER));
    assert_eq!(AGAIN_AFTER, 60);
}

#[test]
fn only_a_closed_row_whose_id_no_account_wrote_is_empty() {
    let missing = Known {
        written: false,
        at: 1,
    };
    let found = Known {
        written: true,
        at: 1,
    };
    // (open, has an id, what is known of it)
    assert!(empty(false, true, Some(missing)));
    assert!(!empty(false, true, Some(found)));
    // Not looked up yet, or no account to read: counted, as before.
    assert!(!empty(false, true, None));
    // Open, or with no id at all (its own words already say there is nothing to resume).
    assert!(!empty(true, true, Some(missing)));
    assert!(!empty(false, false, Some(missing)));
}
