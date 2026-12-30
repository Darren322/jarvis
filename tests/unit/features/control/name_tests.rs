use super::*;

const fn answered(was: Option<WakeWordStatus>, now: WakeWordStatus) -> Switched {
    Switched::Answered(Answer { was, now })
}

#[test]
fn the_reply_says_what_came_of_the_switch() {
    use WakeWordStatus::{Failed, Off, On};
    use WakeWordSwitch as Want;

    let cases = [
        (Want::Off, answered(Some(On), Off), NOW_OFF),
        // Not working is not off, so this stops him.
        (Want::Off, answered(Some(Failed), Off), NOW_OFF),
        (Want::Off, answered(None, Off), NOW_OFF),
        (Want::Off, answered(Some(Off), Off), ALREADY_OFF),
        (Want::On, answered(Some(Off), On), NOW_ON),
        (Want::On, answered(Some(Failed), On), NOW_ON),
        (Want::On, answered(None, On), NOW_ON),
        (Want::On, answered(Some(On), On), ALREADY_ON),
        (Want::On, answered(Some(Off), Failed), NOT_WORKING),
        (Want::On, answered(Some(Failed), Failed), NOT_WORKING),
        (Want::On, answered(Some(On), Off), CANNOT_TELL),
        (Want::Off, answered(Some(Off), On), CANNOT_TELL),
        (Want::On, Switched::NoAnswer, CANNOT_TELL),
        (Want::Off, Switched::NotSetUp, NOT_SET_UP),
    ];
    for (wanted, switched, said) in cases {
        assert_eq!(reply(wanted, switched), said, "{wanted:?} {switched:?}");
    }
    assert_eq!(NOW_OFF, "Very well, sir.");
}
