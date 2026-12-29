use std::{fs, os::unix::fs::PermissionsExt, time::Duration};

use super::{
    LookupError, MAX_FILE_BYTES, MAX_LINE_CHARS, MAX_READ_LINES, MAX_SEARCH_HITS,
    MAX_SEARCH_WORDS_BYTES, PublishedRepo, RepoError, Snapshot, parse_listing,
};
use crate::features::code_questions::tests::TestCheckout;

async fn snapshot(checkout: &TestCheckout) -> Snapshot {
    PublishedRepo::new(checkout.path().to_path_buf())
        .published()
        .await
        .expect("origin/dev is published")
}

async fn published_error(repo: &PublishedRepo) -> RepoError {
    match repo.published().await {
        Ok(_) => panic!("nothing should be published"),
        Err(error) => error,
    }
}

async fn found(snapshot: &Snapshot, words: &str) -> Vec<String> {
    snapshot
        .search(words)
        .await
        .expect("the search runs")
        .hits
        .into_iter()
        .map(|hit| format!("{}:{}: {}", hit.path, hit.line, hit.text))
        .collect()
}

/// A checkout with one published file and everything that must stay at home:
/// untracked files, an edit, and a commit that was never pushed.
fn checkout_with_secrets() -> TestCheckout {
    let checkout = TestCheckout::new(&[("src/timers.rs", "fn set_timer() {}\n")]);
    checkout.write(".env", "OPENROUTER_API_KEY=SECRET-untracked-env\n");
    checkout.write("notes/private.md", "SECRET-untracked-note\n");
    checkout.write("unpushed.rs", "SECRET-unpushed-commit\n");
    checkout.git(&["add", "unpushed.rs"]);
    checkout.git(&["commit", "--quiet", "-m", "not pushed"]);
    checkout.write("src/timers.rs", "fn set_timer() {} // SECRET-edit\n");
    checkout.write("staged.rs", "SECRET-staged\n");
    checkout.git(&["add", "staged.rs"]);
    checkout
}

#[tokio::test]
async fn only_what_origin_dev_holds_is_searched_and_read() {
    let checkout = checkout_with_secrets();
    let snapshot = snapshot(&checkout).await;

    assert!(found(&snapshot, "SECRET").await.is_empty());
    assert_eq!(
        found(&snapshot, "SET_TIMER").await,
        ["src/timers.rs:1: fn set_timer() {}"]
    );
    let excerpt = snapshot.read("src/timers.rs", 1).await.expect("published");
    assert_eq!(excerpt.lines, ["fn set_timer() {}"]);
    for path in [".env", "notes/private.md", "unpushed.rs", "staged.rs"] {
        assert!(
            matches!(
                snapshot.read(path, 1).await,
                Err(LookupError::NotAPublishedFile)
            ),
            "{path}"
        );
    }
}

#[tokio::test]
async fn the_revision_and_its_date_are_known() {
    let checkout = TestCheckout::new(&[("a.rs", "a\n")]);
    let head = checkout.git(&["rev-parse", "--short", "HEAD"]);

    let snapshot = snapshot(&checkout).await;

    assert_eq!(snapshot.short_commit, head.trim());
    assert_eq!(snapshot.date, TestCheckout::DATE);
}

#[tokio::test]
async fn a_local_branch_or_tag_called_origin_dev_does_not_publish_anything() {
    let checkout = TestCheckout::new(&[("a.rs", "published\n")]);
    checkout.write("b.rs", "SECRET-local\n");
    checkout.git(&["add", "b.rs"]);
    checkout.git(&["commit", "--quiet", "-m", "local"]);
    checkout.git(&["branch", "origin/dev"]);
    checkout.git(&["tag", "origin/dev"]);

    assert!(found(&snapshot(&checkout).await, "SECRET").await.is_empty());
}

#[tokio::test]
async fn a_replaced_object_is_read_as_it_was_published() {
    let checkout = TestCheckout::new(&[("a.rs", "published\n")]);
    checkout.write("other", "SECRET-replacement\n");
    let original = checkout.git(&["rev-parse", "HEAD:a.rs"]);
    let replacement = checkout.git(&["hash-object", "-w", "other"]);
    checkout.git(&["replace", original.trim(), replacement.trim()]);
    let snapshot = snapshot(&checkout).await;

    let excerpt = snapshot.read("a.rs", 1).await.expect("published");

    assert_eq!(excerpt.lines, ["published"]);
    assert!(found(&snapshot, "SECRET").await.is_empty());
}

#[tokio::test]
async fn one_question_reads_one_commit_even_if_origin_dev_moves() {
    let checkout = TestCheckout::new(&[("a.rs", "first\n")]);
    let snapshot = snapshot(&checkout).await;

    checkout.write("a.rs", "second\n");
    checkout.git(&["commit", "--quiet", "-am", "moved"]);
    checkout.publish();

    assert_eq!(found(&snapshot, "first").await, ["a.rs:1: first"]);
    assert!(found(&snapshot, "second").await.is_empty());
}

#[tokio::test]
async fn a_path_that_git_does_not_list_is_refused() {
    let checkout = checkout_with_secrets();
    std::os::unix::fs::symlink("/etc/hosts", checkout.path().join("link")).expect("a link");
    checkout.git(&["add", "link"]);
    checkout.git(&["commit", "--quiet", "-m", "link"]);
    checkout.publish();
    let snapshot = snapshot(&checkout).await;

    for path in [
        "",
        ".",
        "..",
        "src",
        "src/",
        "./src/timers.rs",
        "src/../src/timers.rs",
        "SRC/timers.rs",
        "/etc/passwd",
        "../secret",
        ".git/config",
        "HEAD:src/timers.rs",
        "origin/dev:src/timers.rs",
        ":(top)src/timers.rs",
        ":/src/timers.rs",
        "src/*.rs",
        "--output=stolen",
        "-p",
        "link",
        "src/timers.rs\0",
        "src/timers.rs\nHEAD",
    ] {
        assert!(
            matches!(
                snapshot.read(path, 1).await,
                Err(LookupError::NotAPublishedFile)
            ),
            "{path:?}"
        );
    }
    assert!(!checkout.path().join("stolen").exists());
}

#[tokio::test]
async fn words_that_look_like_options_or_patterns_are_only_words() {
    let checkout = TestCheckout::new(&[("a.rs", "a --no-index b\n.*\n:(top)x\nplain\n")]);
    checkout.write("untracked", "SECRET\n");
    let snapshot = snapshot(&checkout).await;

    assert_eq!(
        found(&snapshot, "--no-index").await,
        ["a.rs:1: a --no-index b"]
    );
    assert_eq!(found(&snapshot, ".*").await, ["a.rs:2: .*"]);
    assert_eq!(found(&snapshot, ":(top)x").await, ["a.rs:3: :(top)x"]);
    for words in [
        "--open-files-in-pager=touch made",
        "-Otouch made",
        "--untracked",
        "-e",
        "--",
        "HEAD",
    ] {
        let hits = found(&snapshot, words).await;

        assert!(
            hits.iter().all(|hit| hit.contains(words)),
            "{words}: {hits:?}"
        );
    }
    assert!(found(&snapshot, "SECRET").await.is_empty());
    assert!(!checkout.path().join("made").exists());
}

#[tokio::test]
async fn words_must_be_one_line_of_a_bounded_length() {
    let longest = "w".repeat(MAX_SEARCH_WORDS_BYTES);
    assert_eq!(MAX_SEARCH_WORDS_BYTES, 200);
    let checkout = TestCheckout::new(&[("a.rs", &format!("{longest}\n\tx\n"))]);
    let snapshot = snapshot(&checkout).await;

    assert_eq!(found(&snapshot, &longest).await.len(), 1);
    assert_eq!(found(&snapshot, "\tx").await, ["a.rs:2: \tx"]);
    for words in [&*format!("{longest}w"), "", "  ", "a\nb", "a\r", "a\0b"] {
        assert!(
            matches!(snapshot.search(words).await, Err(LookupError::Words)),
            "{words:?}"
        );
    }
}

#[tokio::test]
async fn a_search_gives_fifty_lines_and_says_when_there_are_more() {
    assert_eq!(MAX_SEARCH_HITS, 50);
    for (lines, more) in [(50, false), (51, true)] {
        let checkout = TestCheckout::new(&[("a.rs", &"hit\n".repeat(lines))]);

        let matches = snapshot(&checkout)
            .await
            .search("hit")
            .await
            .expect("the search runs");

        assert_eq!(matches.hits.len(), 50, "{lines}");
        assert_eq!(matches.more, more, "{lines}");
    }
}

#[tokio::test]
async fn a_search_that_finds_too_much_to_read_still_gives_its_first_lines() {
    let line = format!("hit {}\n", "x".repeat(10_000));
    let checkout = TestCheckout::new(&[("a.rs", &line.repeat(40))]);

    let matches = snapshot(&checkout)
        .await
        .search("hit")
        .await
        .expect("the search runs");

    assert!(matches.more);
    assert!(!matches.hits.is_empty() && matches.hits.len() < 40);
}

#[tokio::test]
async fn a_read_gives_a_hundred_lines_from_the_line_asked_for() {
    assert_eq!(MAX_READ_LINES, 100);
    let lines: String = (1..=250).map(|line| format!("line {line}\n")).collect();
    let checkout = TestCheckout::new(&[("a.rs", &lines)]);
    let snapshot = snapshot(&checkout).await;

    // (asked, first given, lines given)
    for (asked, first, given) in [(0, 1, 100), (1, 1, 100), (151, 151, 100), (152, 152, 99)] {
        let excerpt = snapshot.read("a.rs", asked).await.expect("published");

        assert_eq!(excerpt.first_line, first, "{asked}");
        assert_eq!(excerpt.lines.len(), given, "{asked}");
        assert_eq!(excerpt.lines[0], format!("line {first}"), "{asked}");
        assert_eq!(excerpt.total_lines, 250);
        assert!(!excerpt.file_cut);
    }
    for past in [251, u64::MAX] {
        let excerpt = snapshot.read("a.rs", past).await.expect("published");

        assert!(excerpt.lines.is_empty(), "{past}");
    }
}

#[tokio::test]
async fn a_long_line_is_cut() {
    assert_eq!(MAX_LINE_CHARS, 200);
    let kept = "é".repeat(MAX_LINE_CHARS);
    let checkout = TestCheckout::new(&[("a.rs", &format!("{kept}\n{kept}z\r\n"))]);
    let snapshot = snapshot(&checkout).await;

    let excerpt = snapshot.read("a.rs", 1).await.expect("published");

    assert_eq!(excerpt.lines, [kept.clone(), format!("{kept}...")]);
    assert_eq!(found(&snapshot, "éz").await, [format!("a.rs:2: {kept}...")]);
}

#[tokio::test]
async fn a_very_large_file_is_read_only_so_far() {
    let fits = "x".repeat(MAX_FILE_BYTES);
    let checkout = TestCheckout::new(&[("fits", &fits), ("over", &format!("{fits}y"))]);
    let snapshot = snapshot(&checkout).await;

    assert!(!snapshot.read("fits", 1).await.expect("published").file_cut);
    assert!(snapshot.read("over", 1).await.expect("published").file_cut);
}

#[tokio::test]
async fn a_file_that_is_not_text_is_not_sent() {
    let checkout = TestCheckout::new(&[("data.bin", "SECRET\0bytes\n")]);
    let snapshot = snapshot(&checkout).await;

    assert!(matches!(
        snapshot.read("data.bin", 1).await,
        Err(LookupError::NotText)
    ));
    assert!(found(&snapshot, "SECRET").await.is_empty());
}

#[tokio::test]
async fn without_a_published_branch_nothing_is_read() {
    let checkout = TestCheckout::new(&[("a.rs", "a\n")]);
    checkout.git(&["update-ref", "-d", "refs/remotes/origin/dev"]);
    let repo = PublishedRepo::new(checkout.path().to_path_buf());

    assert!(matches!(
        published_error(&repo).await,
        RepoError::NotPublished
    ));
}

#[tokio::test]
async fn a_folder_inside_a_checkout_is_not_that_checkout() {
    let checkout = TestCheckout::new(&[("src/a.rs", "a\n")]);
    let repo = PublishedRepo::new(checkout.path().join("src"));

    assert!(matches!(
        published_error(&repo).await,
        RepoError::NotACheckout
    ));
}

/// The repository read through a stand-in for `git`.
fn with_program(checkout: &TestCheckout, script: &str, timeout: Duration) -> PublishedRepo {
    let program = checkout.path().join("fake-git");
    fs::write(&program, format!("#!/bin/sh\n{script}\n")).expect("the script is written");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("it is runnable");
    PublishedRepo {
        checkout: checkout.path().to_path_buf(),
        program: program.into(),
        timeout,
    }
}

#[tokio::test]
async fn a_git_that_hangs_is_given_up_on_and_killed() {
    let checkout = TestCheckout::new(&[("a.rs", "a\n")]);
    let outlived = checkout.path().join("outlived");
    let repo = with_program(
        &checkout,
        &format!("sleep 1\ntouch '{}'", outlived.display()),
        Duration::from_millis(200),
    );

    assert!(matches!(published_error(&repo).await, RepoError::TimedOut));

    // Past the time the script would have written, had it lived.
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert!(!outlived.exists());
}

#[tokio::test]
async fn git_is_told_not_to_fetch_and_to_use_no_replacements() {
    let checkout = TestCheckout::new(&[("a.rs", "a\n")]);
    let seen = checkout.path().join("seen");
    let repo = with_program(
        &checkout,
        &format!(
            "echo \"$GIT_NO_LAZY_FETCH $*\" > '{}'\nexit 1",
            seen.display()
        ),
        Duration::from_secs(5),
    );

    let _ = published_error(&repo).await;

    let seen = fs::read_to_string(seen).expect("the script ran");
    assert!(seen.starts_with("1 -C "), "{seen}");
    assert!(seen.contains(" --no-replace-objects log "), "{seen}");
    assert!(seen.contains("refs/remotes/origin/dev --"), "{seen}");
}

#[test]
fn the_file_list_keeps_whole_records_of_regular_files() {
    let listing = b"100644 blob aaa\tsrc/a.rs\x00100755 blob bbb\trun.sh\x00\
                    120000 blob ccc\tlink\x00160000 commit ddd\tsub\x00100644 blob eee\tcut";

    let mut files: Vec<(String, String)> = parse_listing(listing).into_iter().collect();
    files.sort();

    assert_eq!(
        files,
        [
            ("run.sh".to_owned(), "bbb".to_owned()),
            ("src/a.rs".to_owned(), "aaa".to_owned()),
        ]
    );
}
