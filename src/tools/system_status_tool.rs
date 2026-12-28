use std::{
    convert::Infallible,
    sync::{Arc, OnceLock},
};

use jiff::Zoned;
use rig_agent::tool::{Tool, ToolContext};
use rig_core::serde_json::json;
use tokio::sync::Mutex;

use crate::features::stats::machine::{Machine, SystemMachine};
use crate::storage::TurnReportsRepository;
use crate::tools::system_status::{SystemStatus, collect_first_sound, collect_system_status};

/// The turn reports, for how fast Jarvis answers. The tools are registered before
/// the archive is open, so `App` fills this once it is. Empty means unavailable.
pub(crate) type AnswerReports = Arc<OnceLock<TurnReportsRepository>>;

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemStatusArgs {}

/// Tells the model what the Dashboard shows, read from the same [`Machine`], and
/// how fast Jarvis has been answering.
/// Calls queue on the machine: two readings at once would disturb each other's CPU figure.
pub(crate) struct SystemStatusTool<M = SystemMachine> {
    machine: Mutex<M>,
    reports: AnswerReports,
}

impl SystemStatusTool {
    pub(crate) fn new(reports: AnswerReports) -> Self {
        Self::with_machine(SystemMachine::new(), reports)
    }
}

impl<M: Machine> SystemStatusTool<M> {
    pub(crate) fn with_machine(machine: M, reports: AnswerReports) -> Self {
        Self {
            machine: Mutex::new(machine),
            reports,
        }
    }
}

impl<M: Machine> Tool for SystemStatusTool<M> {
    const NAME: &'static str = "system_status";

    type Args = SystemStatusArgs;
    type Output = SystemStatus;
    type Error = Infallible;

    fn description(&self) -> String {
        "Returns this Pi's current status: storage (disk space) used and total in GB, CPU load \
         in percent, temperature in degrees C, memory used and total in GB, uptime, hostname \
         and how many seconds you take to answer. Use it for any question about storage, disk \
         space, CPU, temperature, memory, RAM, uptime, or how fast you are or how long you take \
         to answer. A figure the Pi could not read is \"unavailable\"; say so and never guess it."
            .to_string()
    }
    fn parameters(&self) -> rig_core::serde_json::Value {
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        })
    }
    async fn call(
        &self,
        _context: &mut ToolContext,
        _args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        let now = Zoned::now();
        let mut machine = self.machine.lock().await;
        // Together, so the reports add nothing to the CPU's warm-up wait.
        let (status, first_sound) = tokio::join!(
            collect_system_status(&mut *machine),
            collect_first_sound(self.reports.get(), &now),
        );
        Ok(SystemStatus {
            seconds_to_first_sound: first_sound,
            ..status
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/tools/system_status_tool_tests.rs"]
mod tests;
