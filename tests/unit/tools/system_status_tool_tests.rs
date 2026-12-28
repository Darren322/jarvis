use std::time::Duration;

use orb_protocol::StorageUsage;
use rig_agent::tool::{Tool, ToolContext};

use crate::features::stats::machine::{Machine, MachineError, MachineReading};
use crate::storage::{
    ArchiveOutcome, ConversationArchive, MemoryEligibility, TurnKind, TurnReport,
};
use crate::tools::system_status::Figure;
use crate::tools::system_status_tool::{AnswerReports, SystemStatusArgs, SystemStatusTool};

struct Scripted(MachineReading);

impl Machine for Scripted {
    async fn read(&mut self) -> Result<MachineReading, MachineError> {
        Ok(self.0)
    }
}

fn scripted_tool() -> SystemStatusTool<Scripted> {
    scripted_tool_with(AnswerReports::default())
}

fn scripted_tool_with(reports: AnswerReports) -> SystemStatusTool<Scripted> {
    let machine = Scripted(MachineReading {
        cpu_percent: 7.0,
        temperature_c: None,
        ram_used_bytes: 1_073_741_824,
        ram_total_bytes: 2_147_483_648,
        storage: Some(StorageUsage {
            available_bytes: 4_000_000_000,
            total_bytes: 10_000_000_000,
        }),
    });
    SystemStatusTool::with_machine(machine, reports)
}

#[test]
fn system_status_tool_has_expected_contract() {
    let tool = scripted_tool();

    assert_eq!(SystemStatusTool::<Scripted>::NAME, "system_status");

    assert_eq!(
        tool.parameters(),
        rig_core::serde_json::json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        })
    );
}

#[test]
fn the_description_names_every_figure_a_question_may_ask_about() {
    let description = scripted_tool().description();

    for word in [
        "storage",
        "disk space",
        "CPU",
        "temperature",
        "memory",
        "uptime",
        "how fast",
        "how long",
    ] {
        assert!(description.contains(word), "{word}");
    }
}

#[tokio::test(start_paused = true)]
async fn system_status_tool_returns_the_machines_figures() {
    let tool = scripted_tool();
    let mut context = ToolContext::new();

    let status = tool.call(&mut context, SystemStatusArgs {}).await.unwrap();

    assert_eq!(status.cpu_percent, Figure::Known(7));
    assert_eq!(status.temperature_c, Figure::Unavailable);
    assert_eq!(status.memory_used_gb, Figure::Known(1.0));
    assert_eq!(status.memory_total_gb, Figure::Known(2.0));
    assert_eq!(status.storage_used_gb, Figure::Known(6));
    assert_eq!(status.storage_total_gb, Figure::Known(10));
}

#[tokio::test]
async fn reports_handed_over_after_the_tool_is_built_are_read() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let slot = AnswerReports::default();
    let tool = scripted_tool_with(slot.clone());
    let report = TurnReport {
        kind: TurnKind::Prompt,
        total: Duration::from_secs(8),
        searched_memory: false,
        tool: None,
        stages: Vec::new(),
    };
    let turn = archive
        .append_turn(
            "What time is it?",
            ArchiveOutcome::Completed("It is noon.".to_owned()),
            MemoryEligibility::ArchiveOnly,
            &[],
            Some(report),
        )
        .await
        .expect("turn is archived")
        .turn_id;
    let reports = archive.turn_reports_repository();
    reports
        .set_first_audio(turn, Duration::from_secs(6))
        .await
        .expect("first audio is written");
    let mut context = ToolContext::new();

    let before = tool.call(&mut context, SystemStatusArgs {}).await.unwrap();
    assert_eq!(before.seconds_to_first_sound, Figure::Unavailable);

    assert!(slot.set(reports).is_ok());
    let after = tool.call(&mut context, SystemStatusArgs {}).await.unwrap();
    // The period depends on the real clock, so it is tested with fixed times elsewhere.
    let Figure::Known(first_sound) = after.seconds_to_first_sound else {
        panic!("the answer was timed");
    };
    assert_eq!((first_sound.average, first_sound.answers), (6.0, 1));
    assert_eq!(after.cpu_percent, Figure::Known(7));
}

#[test]
fn system_status_args_accepts_empty_object() {
    let result =
        rig_core::serde_json::from_value::<SystemStatusArgs>(rig_core::serde_json::json!({}));

    assert!(result.is_ok());
}

#[test]
fn system_status_args_rejects_unknown_fields() {
    let result =
        rig_core::serde_json::from_value::<SystemStatusArgs>(rig_core::serde_json::json!({
            "unexpected": true
        }));

    assert!(result.is_err());
}
