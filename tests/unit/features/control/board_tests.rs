use std::fs;

use orb_protocol::{PanelName, ToOrb};
use tempfile::TempDir;
use tokio::sync::{mpsc, watch};

use super::*;
use crate::features::{
    control::what_is_shown,
    panel::{PANEL_TIMEOUT, channel},
};
use crate::interfaces::orb::OrbHandle;

/// A directory with one ticket to do and one file that is no ticket.
fn specs() -> TempDir {
    let dir = TempDir::new().expect("a directory");
    let issues = dir.path().join("e/issues");
    fs::create_dir_all(&issues).expect("directories");
    fs::write(
        issues.join("01-a.md"),
        "# 01: A\n\nStatus: ready-for-agent\n",
    )
    .expect("writes");
    fs::write(issues.join("02-b.md"), "# 02: B\n").expect("writes");
    dir
}

/// A running panel state with `screens` screens, and what it sends to the orb.
fn panels(screens: usize) -> (PanelHandle, mpsc::Receiver<ToOrb>) {
    let (panels, inbox) = channel();
    let (to_orb, shown_to_orb) = mpsc::channel(16);
    let (events, from_orb) = mpsc::channel(16);
    let orb = OrbHandle {
        to_orb,
        from_orb,
        screens: watch::channel(screens).1,
    };
    tokio::spawn(async move {
        // Held so that the orb's side of the channel stays open.
        let _events = events;
        match inbox.run(Some(orb), PANEL_TIMEOUT).await {}
    });
    (panels, shown_to_orb)
}

fn texts(notices: &[Notice]) -> Vec<String> {
    notices
        .iter()
        .map(|notice| notice.text().to_owned())
        .collect()
}

#[tokio::test]
async fn the_board_is_put_on_the_screen_and_a_file_left_out_is_one_warning() {
    let dir = specs();
    let (panels, mut shown_to_orb) = panels(1);

    let reply = show_board(&panels, dir.path()).await;

    let left_out = format!(
        "the board left out {}: it has no Status line",
        dir.path().join("e/issues/02-b.md").display()
    );
    assert_eq!(
        reply.printed,
        [
            Notice::Warning(left_out),
            Notice::Info("Showing the board.".to_owned()),
        ]
    );
    assert_eq!(reply.said, None);
    let Some(ToOrb::ShowBoard(board)) = shown_to_orb.recv().await else {
        panic!("the board is sent");
    };
    assert_eq!(board.todo().cards[0].title, "A");
    assert_eq!(panels.shown(), Some(PanelName::Board));
    assert_eq!(
        what_is_shown(&panels),
        Notice::Info("On the screen: the work board.".to_owned())
    );
}

#[tokio::test]
async fn with_no_files_nothing_opens_and_jarvis_says_it_cannot_find_them() {
    let empty = TempDir::new().expect("a directory");
    for dir in [empty.path().to_owned(), empty.path().join("nowhere")] {
        let (panels, mut shown_to_orb) = panels(1);

        let reply = show_board(&panels, &dir).await;

        assert_eq!(
            reply.said,
            Some(Notice::Info("I cannot find the board's files.".to_owned())),
        );
        assert_eq!(
            texts(&reply.printed),
            [format!("no ticket could be read in {}", dir.display())]
        );
        assert_eq!(panels.shown(), None);
        assert!(shown_to_orb.try_recv().is_err());
    }
}

#[tokio::test]
async fn with_no_screen_it_says_so_in_print() {
    let dir = specs();
    let (panels, _shown_to_orb) = panels(0);

    let reply = show_board(&panels, dir.path()).await;

    assert_eq!(
        reply.printed.last(),
        Some(&Notice::Info(
            "No screen is connected to show it on.".to_owned()
        ))
    );
    assert_eq!(reply.said, None);
    assert_eq!(panels.shown(), None);
}

#[tokio::test]
async fn a_stopped_panel_service_is_a_warning_not_a_crash() {
    let dir = specs();
    let (panels, inbox) = channel();
    drop(inbox);

    let reply = show_board(&panels, dir.path()).await;

    assert!(matches!(reply.printed.last(), Some(Notice::Warning(_))));
    assert_eq!(reply.said, None);
}
