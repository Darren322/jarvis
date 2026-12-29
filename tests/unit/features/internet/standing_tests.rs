use super::*;
use crate::clients::internet::Reach::{Answered, Unanswered, Unreachable};

use Standing::{NoInternet, NoNetwork, Online, OnlineFailedOnce, Unknown};

#[test]
fn each_state_is_reached_from_the_outcomes_that_prove_it() {
    let cases = [
        // The first check ends "not known" whatever it found.
        (Unknown, Answered, Online),
        (Unknown, Unanswered, NoInternet),
        (Unknown, Unreachable, NoNetwork),
        // One failure while online proves nothing.
        (Online, Answered, Online),
        (Online, Unanswered, OnlineFailedOnce),
        (Online, Unreachable, OnlineFailedOnce),
        // The second does, and its own kind says which.
        (OnlineFailedOnce, Answered, Online),
        (OnlineFailedOnce, Unanswered, NoInternet),
        (OnlineFailedOnce, Unreachable, NoNetwork),
        // Already offline: one success is enough, and the kind follows at once.
        (NoInternet, Answered, Online),
        (NoInternet, Unanswered, NoInternet),
        (NoInternet, Unreachable, NoNetwork),
        (NoNetwork, Answered, Online),
        (NoNetwork, Unanswered, NoInternet),
        (NoNetwork, Unreachable, NoNetwork),
    ];
    for (before, reached, after) in cases {
        assert_eq!(before.after(reached), after, "{before:?} then {reached:?}");
    }
}

#[test]
fn one_failed_check_is_still_shown_as_online() {
    let cases = [
        (Unknown, Connectivity::Unknown),
        (Online, Connectivity::Online),
        (OnlineFailedOnce, Connectivity::Online),
        (NoInternet, Connectivity::NoInternet),
        (NoNetwork, Connectivity::NoNetwork),
    ];
    for (standing, shown) in cases {
        assert_eq!(standing.internet(), shown, "{standing:?}");
    }
}
