//! The backup and the USB disk on the `stats` message (observability 03).

use orb_protocol::{
    BackupCopies, BackupStatus, CpuPercent, MAX_BACKUP_COPIES, MAX_BACKUP_LAST_CHARS,
    MAX_TO_ORB_LINE_BYTES, ProtocolError, ServiceHealth, StorageUsage, ToOrb,
};

fn stats(backup: Option<BackupStatus>, disk: Option<StorageUsage>) -> ToOrb {
    ToOrb::Stats {
        cpu_percent: CpuPercent::new(12.5).expect("in range"),
        temperature_c: None,
        ram_used_bytes: 2,
        ram_total_bytes: 8,
        storage: None,
        llama: ServiceHealth::Up,
        bge: ServiceHealth::Up,
        backup,
        disk,
    }
}

const WITHOUT: &str = r#"{"type":"stats","cpu_percent":12.5,"ram_used_bytes":2,"ram_total_bytes":8,"llama":"up","bge":"up""#;

fn line(rest: &str) -> String {
    format!("{WITHOUT}{rest}}}")
}

fn database(copies: &str) -> String {
    line(&format!(
        r#","backup":{{"database":{copies},"files":{{"state":"unreadable"}}}}"#
    ))
}

#[test]
fn each_state_has_its_documented_line_and_round_trips() {
    let disk = StorageUsage {
        available_bytes: 970_662_608_896,
        total_bytes: 983_349_346_304,
    };
    let cases = [
        (
            stats(
                Some(BackupStatus {
                    database: BackupCopies::Fine {
                        last: "Today, 3:30 AM".to_owned(),
                        copies: 12,
                    },
                    files: BackupCopies::Old {
                        last: "Monday 28 December, 3:30 AM".to_owned(),
                        copies: 12,
                    },
                }),
                Some(disk),
            ),
            r#","backup":{"database":{"state":"fine","last":"Today, 3:30 AM","copies":12},"files":{"state":"old","last":"Monday 28 December, 3:30 AM","copies":12}},"disk":{"available_bytes":970662608896,"total_bytes":983349346304}"#,
        ),
        (
            stats(
                Some(BackupStatus {
                    database: BackupCopies::Missing { copies: 0 },
                    files: BackupCopies::Unreadable {},
                }),
                None,
            ),
            r#","backup":{"database":{"state":"none","copies":0},"files":{"state":"unreadable"}}"#,
        ),
        (stats(None, None), ""),
    ];
    for (message, rest) in cases {
        let wire = line(rest);
        assert_eq!(message.encode().expect("encodes"), format!("{wire}\n"));
        assert_eq!(ToOrb::decode(&wire).expect("decodes"), message, "{wire}");
    }
}

#[test]
fn last_and_copies_are_accepted_at_their_limits_and_rejected_over_them() {
    let fine = |last: &str, copies: u8| {
        database(&format!(
            r#"{{"state":"fine","last":"{last}","copies":{copies}}}"#
        ))
    };
    // Characters, not bytes.
    let widest = "é".repeat(MAX_BACKUP_LAST_CHARS);
    assert!(ToOrb::decode(&fine(&widest, MAX_BACKUP_COPIES)).is_ok());
    assert!(ToOrb::decode(&fine("x", 0)).is_ok());
    assert_eq!(MAX_BACKUP_LAST_CHARS, 40);
    assert_eq!(MAX_BACKUP_COPIES, 30);
    for rejected in [
        fine(&"é".repeat(MAX_BACKUP_LAST_CHARS + 1), 1),
        fine("x", MAX_BACKUP_COPIES + 1),
    ] {
        assert!(
            matches!(ToOrb::decode(&rejected), Err(ProtocolError::Invalid(_))),
            "{rejected}"
        );
    }
}

#[test]
fn a_state_carries_exactly_its_own_fields() {
    for rejected in [
        database(r#"{"state":"fine","copies":1}"#),
        database(r#"{"state":"fine","last":"x"}"#),
        database(r#"{"state":"old","copies":1}"#),
        database(r#"{"state":"none","copies":1}"#),
        database(r#"{"state":"none","copies":0,"last":"x"}"#),
        database(r#"{"state":"unreadable","copies":0}"#),
        database(r#"{"state":"unreadable","last":"x"}"#),
        database(r#"{"state":"sideways"}"#),
        database(r#"{}"#),
        line(r#","backup":{"database":{"state":"unreadable"}}"#),
        line(
            r#","backup":{"database":{"state":"unreadable"},"files":{"state":"unreadable"},"x":1}"#,
        ),
        line(r#","backup":null"#),
        line(r#","disk":null"#),
        line(r#","disk":{"available_bytes":1}"#),
    ] {
        assert!(
            matches!(ToOrb::decode(&rejected), Err(ProtocolError::Invalid(_))),
            "{rejected}"
        );
    }
}

#[test]
fn the_widest_stats_message_with_the_backup_fits_the_line_to_the_orb() {
    let widest = BackupCopies::Old {
        last: "\u{1}".repeat(MAX_BACKUP_LAST_CHARS),
        copies: MAX_BACKUP_COPIES,
    };
    let space = StorageUsage {
        available_bytes: u64::MAX,
        total_bytes: u64::MAX,
    };
    let message = ToOrb::Stats {
        cpu_percent: CpuPercent::clamped(0.000_001_234_567_9),
        temperature_c: Some(-1_234_567_890_000_000.0),
        ram_used_bytes: u64::MAX,
        ram_total_bytes: u64::MAX,
        storage: Some(space),
        llama: ServiceHealth::Down,
        bge: ServiceHealth::Down,
        backup: Some(BackupStatus {
            database: widest.clone(),
            files: widest,
        }),
        disk: Some(space),
    };
    let line = message.encode().expect("fits");
    assert!(line.len() <= MAX_TO_ORB_LINE_BYTES + 1, "{}", line.len());
}
