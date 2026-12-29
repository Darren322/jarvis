mod app;
mod clients;
mod config;
mod error_chain;
mod features;
mod interfaces;
mod storage;
mod telemetry;
mod tools;

use std::{process::ExitCode, time::Duration};

use crate::{app::App, error_chain::error_chain, telemetry::Telemetry};
use config::AppConfig;

// LEARNING: the explicit runtime is equivalent to the multi-thread runtime
// created by `#[tokio::main]`, but lets process shutdown use a finite wait for
// started blocking work.
fn main() -> ExitCode {
    let config = match AppConfig::load() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Error: {error}");
            return ExitCode::FAILURE;
        }
    };
    // Outside the runtime: the trace exporter's client blocks, and would panic
    // inside one.
    let telemetry = match Telemetry::start(config.telemetry.as_ref()) {
        Ok(telemetry) => telemetry,
        Err(error) => {
            eprintln!("Warning: running without traces: {}", error_chain(&error));
            None
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("Error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(run(&config));
    // LEARNING: Tokio documents that `shutdown_timeout` bounds how long runtime
    // shutdown waits for blocking tasks. It does not prove native inference or
    // remote model work completed before this process exits.
    runtime.shutdown_timeout(Duration::from_secs(5));
    // After the runtime, so that the spans of its last tasks have ended.
    if let Some(telemetry) = telemetry
        && let Err(error) = telemetry.shutdown()
    {
        eprintln!("Warning: {}", error_chain(&error));
    }

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

// LEARNING: `Result<T, E>` stores `Ok(T)` or `Err(E)`; `?` returns an error
// early, similar to exception propagation, but it remains a value to handle.
// Here `()` means no meaningful success value (like Java `void`).
// `Box<dyn Error>` owns a concrete error behind a trait-object interface,
// allowing different error types in this return position.
async fn run(config: &AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    let app = App::new(config)?;
    app.run().await?;
    // LEARNING: Without a semicolon, this final `Ok(())` is returned by `run`.
    Ok(())
}
