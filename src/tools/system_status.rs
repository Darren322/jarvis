//! What `system_status` tells the model: the figures the Dashboard shows, in the
//! Dashboard's units (`ui/src/panels/format.ts`), so the screen and the answer agree,
//! and how fast Jarvis has been answering, from the saved turn reports.

use std::time::Duration;

use jiff::Zoned;
use serde::{Serialize, Serializer};
use sysinfo::System;

use crate::features::stats::machine::{Machine, MachineReading};
use crate::storage::{AnswerPeriod, FirstSounds, TurnReportsRepository};

/// Wait between the two readings that make a CPU figure: `sysinfo` measures CPU
/// as the difference between two refreshes at least this far apart.
pub(crate) const CPU_WARM_UP: Duration = sysinfo::MINIMUM_CPU_UPDATE_INTERVAL;

/// Bytes in one GB of memory as the Dashboard counts it: 2^30.
const RAM_BYTES_PER_GB: f64 = 1_073_741_824.0;

/// Bytes in one GB of storage as the Dashboard counts it: 10^9.
const STORAGE_BYTES_PER_GB: u64 = 1_000_000_000;

/// What a figure that could not be read is called on the wire. Never 0.
const UNAVAILABLE: &str = "unavailable";

/// One figure, or the statement that it could not be read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Figure<T> {
    Known(T),
    Unavailable,
}

impl<T: Serialize> Serialize for Figure<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Known(value) => value.serialize(serializer),
            Self::Unavailable => serializer.serialize_str(UNAVAILABLE),
        }
    }
}

/// How long Jarvis has taken from the prompt to its first sound, in seconds.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct FirstSound {
    pub(crate) average: f64,
    /// The newest answer that was timed, which may not be the newest answer.
    pub(crate) last_timed: f64,
    /// How many answers `average` covers.
    pub(crate) answers: u32,
    pub(crate) period: &'static str,
}

impl From<FirstSounds> for FirstSound {
    fn from(sounds: FirstSounds) -> Self {
        Self {
            average: tenths_of_a_second(sounds.average.mean),
            last_timed: tenths_of_a_second(sounds.last),
            answers: sounds.average.counted,
            period: match sounds.period {
                AnswerPeriod::Today => "today",
                AnswerPeriod::Latest => "latest answers, none timed today",
            },
        }
    }
}

/// The Pi's state as the model reads it. The unit is in each figure's name.
#[derive(Debug, PartialEq, Serialize)]
pub struct SystemStatus {
    pub hostname: Option<String>,
    /// In words: given seconds, Gemma read out "over 3.7 million seconds".
    pub uptime: String,
    pub cpu_percent: Figure<u32>,
    pub temperature_c: Figure<i32>,
    pub memory_used_gb: Figure<f64>,
    pub memory_total_gb: Figure<f64>,
    pub storage_used_gb: Figure<u64>,
    pub storage_total_gb: Figure<u64>,
    pub(crate) seconds_to_first_sound: Figure<FirstSound>,
}

impl SystemStatus {
    fn from_reading(reading: Option<MachineReading>) -> Self {
        let mut status = Self {
            hostname: System::host_name(),
            uptime: in_words(System::uptime()),
            cpu_percent: Figure::Unavailable,
            temperature_c: Figure::Unavailable,
            memory_used_gb: Figure::Unavailable,
            memory_total_gb: Figure::Unavailable,
            storage_used_gb: Figure::Unavailable,
            storage_total_gb: Figure::Unavailable,
            seconds_to_first_sound: Figure::Unavailable,
        };
        let Some(reading) = reading else {
            return status;
        };
        status.apply(&reading);
        status
    }

    fn apply(&mut self, reading: &MachineReading) {
        if reading.cpu_percent.is_finite() {
            // Clamped to 0..=100 first, so the value fits `u32`.
            self.cpu_percent = Figure::Known(reading.cpu_percent.clamp(0.0, 100.0).round() as u32);
        }
        if let Some(celsius) = reading.temperature_c.filter(|celsius| celsius.is_finite()) {
            // `as` saturates; a real temperature is far inside `i32`.
            self.temperature_c = Figure::Known(celsius.round() as i32);
        }
        // A total of 0 is how `sysinfo` reports a failed read, not an empty machine.
        if reading.ram_total_bytes > 0 {
            self.memory_used_gb = Figure::Known(ram_gb(reading.ram_used_bytes));
            self.memory_total_gb = Figure::Known(ram_gb(reading.ram_total_bytes));
        }
        if let Some(storage) = reading.storage {
            let used = storage.total_bytes.saturating_sub(storage.available_bytes);
            self.storage_used_gb = Figure::Known(storage_gb(used));
            self.storage_total_gb = Figure::Known(storage_gb(storage.total_bytes));
        }
    }
}

/// An uptime in its two largest units, such as "43 days 2 hours".
fn in_words(seconds: u64) -> String {
    let minutes = seconds / 60;
    let (days, hours) = (minutes / (24 * 60), minutes / 60 % 24);
    let count = |number: u64, unit: &str| match number {
        1 => format!("1 {unit}"),
        _ => format!("{number} {unit}s"),
    };
    match (days, hours) {
        (0, 0) => count(minutes, "minute"),
        (0, _) => format!("{} {}", count(hours, "hour"), count(minutes % 60, "minute")),
        _ => format!("{} {}", count(days, "day"), count(hours, "hour")),
    }
}

/// Memory bytes as GB of 2^30 to one decimal place; a tie rounds up, as `toFixed(1)` does.
fn ram_gb(bytes: u64) -> f64 {
    // Precision loss above 2^53 bytes is far beyond any memory.
    (bytes as f64 / RAM_BYTES_PER_GB * 10.0).round() / 10.0
}

/// Storage bytes as whole GB of 10^9; half a GB rounds up, as `Math.round` does.
fn storage_gb(bytes: u64) -> u64 {
    bytes.saturating_add(STORAGE_BYTES_PER_GB / 2) / STORAGE_BYTES_PER_GB
}

/// Seconds to one decimal place. A measured time never reads as 0, which would
/// look like nothing was measured.
fn tenths_of_a_second(duration: Duration) -> f64 {
    // Precision loss above 2^53 ms is far beyond any answer.
    (duration.as_millis() as f64 / 100.0).round().max(1.0) / 10.0
}

/// How fast Jarvis answered today, where the day starts at midnight in `now`'s
/// zone. With no archive, no timed answer or a failed read it is unavailable.
pub(crate) async fn collect_first_sound(
    reports: Option<&TurnReportsRepository>,
    now: &Zoned,
) -> Figure<FirstSound> {
    let Some(reports) = reports else {
        return Figure::Unavailable;
    };
    let Ok(midnight) = now.start_of_day() else {
        return Figure::Unavailable;
    };
    match reports
        .first_sounds(midnight.timestamp().as_millisecond())
        .await
    {
        Ok(Some(sounds)) => Figure::Known(sounds.into()),
        Ok(None) | Err(_) => Figure::Unavailable,
    }
}

/// Reads the machine twice, [`CPU_WARM_UP`] apart, so the CPU figure covers that
/// interval, and reports the second reading. A failed reading leaves every
/// machine figure unavailable; the hostname and uptime do not come from it, nor
/// does the first sound, which [`collect_first_sound`] reads.
pub(crate) async fn collect_system_status(machine: &mut impl Machine) -> SystemStatus {
    SystemStatus::from_reading(read_warm(machine).await)
}

async fn read_warm(machine: &mut impl Machine) -> Option<MachineReading> {
    machine.read().await.ok()?;
    tokio::time::sleep(CPU_WARM_UP).await;
    machine.read().await.ok()
}

#[cfg(test)]
#[path = "../../tests/unit/tools/system_status_tests.rs"]
mod tests;
