use super::{CloudFeatures, online};
use crate::clients::internet::Reach;
use crate::features::control::Notice;
use crate::features::internet::InternetHandle;

const fn switched_on(calendar: bool, code_questions: bool) -> CloudFeatures {
    CloudFeatures {
        calendar,
        code_questions,
        web_search: false,
    }
}

const BOTH: CloudFeatures = switched_on(true, true);

#[tokio::test]
async fn the_answer_goes_by_a_check_made_for_it_and_names_only_what_is_configured() {
    use Reach::{Answered, Unanswered, Unreachable};
    let cases = [
        (Answered, BOTH, "Yes, sir. The internet works."),
        (
            Unanswered,
            BOTH,
            "No, sir. The network is there, but the internet is not. \
             The calendar and code questions must wait.",
        ),
        (
            Unanswered,
            switched_on(true, false),
            "No, sir. The network is there, but the internet is not. The calendar must wait.",
        ),
        (
            Unanswered,
            switched_on(false, true),
            "No, sir. The network is there, but the internet is not. Code questions must wait.",
        ),
        (
            Unreachable,
            BOTH,
            "No, sir. I have no network at all. The calendar and code questions must wait.",
        ),
        (
            Unreachable,
            switched_on(false, false),
            "No, sir. I have no network at all.",
        ),
        (
            Unanswered,
            CloudFeatures {
                web_search: true,
                ..BOTH
            },
            "No, sir. The network is there, but the internet is not. \
             The calendar, web searches and code questions must wait.",
        ),
    ];
    for (reached, configured, line) in cases {
        // Online until it is asked: one failed check leaves the state online, and
        // the answer must not.
        let (internet, _) = InternetHandle::scripted(&[Answered, reached]).await;

        let answer = online(Some(&internet), configured).await;

        assert_eq!(answer, Notice::Info(line.to_owned()), "{reached:?}");
    }
}

#[tokio::test]
async fn with_no_check_running_he_says_he_cannot_tell() {
    let line = Notice::Info("I cannot tell right now, sir.".to_owned());
    let stopped = InternetHandle::without_a_monitor(Reach::Answered).await;

    assert_eq!(online(Some(&stopped), BOTH).await, line);
    assert_eq!(online(None, BOTH).await, line);
}
