mod live;

use clap::{CommandFactory, Parser, ValueEnum};
use regent_sdk::LiveSink;
use regent_sdk::hosts::inventory::{ConnectedInventory, Inventory};
use regent_sdk::hosts::managed_host::{ManagedHost, ManagedHostBuilder};
use regent_sdk::logging::{JsonLayer, NonBlocking, NonBlockingGuard, non_blocking_stdout};
use regent_sdk::runbook::InputValue;
use regent_sdk::secrets::SecretProvidersPool;
use regent_sdk::secrets::{SecretProvider, SecretProvidersPoolBuilder};
use regent_sdk::state::compliance::HostStatus;
use regent_sdk::task::CancellationToken;
use regent_sdk::{DesiredState, Runbook, RunbookCall};
use std::collections::HashMap;
use std::fs;
use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;
use tokio::task::JoinSet;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[derive(Debug, Clone, ValueEnum)]
enum Mode {
    Validate,
    Assess,
    Apply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum LogFormat {
    /// Human-readable logs, and the live view printed for humans
    Text,
    /// One flat JSON object per line (for Grafana Loki, Elasticsearch...), live view included
    Json,
}

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// Path to the inventory file
    #[clap(short, long)]
    inventory: Option<String>,

    /// Path to the desired state description file
    #[clap(short, long)]
    state: Option<String>,

    /// Assess compliance, apply the desired state if needed, or validate the given files
    #[clap(short, long)]
    #[arg(long, default_value = "assess")]
    mode: Mode,

    /// Folder of runbooks (`*.yaml`, `*.yml`) the desired state's attributes may
    /// name (`Remediate: !Runbook`), or to run with --runbook
    #[arg(short, long)]
    runbooks: Option<String>,

    /// Run this runbook of --runbooks on its own on every host of the inventory
    /// (with `-m apply`; no --state)
    #[arg(long, requires = "runbooks", conflicts_with = "state")]
    runbook: Option<String>,

    /// An input of --runbook, NAME=VALUE (VALUE read as YAML: numbers, booleans
    /// and lists keep their type); repeatable
    #[arg(long = "input", value_name = "NAME=VALUE", requires = "runbook")]
    inputs: Vec<String>,

    /// Do not show the live view (attributes, commands and their output, while they run)
    #[arg(long)]
    no_live: bool,

    /// Log format: `text` for a terminal, `json` to ship the logs (live view included)
    /// to a log database. The log level is set by RUST_LOG (default: info)
    #[arg(long, value_enum, default_value_t = LogFormat::Text)]
    log_format: LogFormat,
}

/// Capacity of the live view's channel; beyond it, updates are dropped (and
/// counted) rather than slowing the run down.
const LIVE_VIEW_CAPACITY: usize = 4096;

fn validate_inventory_file(inventory_path: &str) -> bool {
    match fs::read_to_string(inventory_path) {
        Ok(contents) => match Inventory::from_raw_yaml(&contents) {
            Ok(_inventory) => {
                info!(inventory_path, "Inventory file is valid");
                true
            }
            Err(error_detail) => {
                error!(inventory_path, "Invalid inventory file : {error_detail}");
                false
            }
        },
        Err(error_detail) => {
            error!(
                inventory_path,
                "Cannot read inventory file : {error_detail}"
            );
            false
        }
    }
}

fn validate_state_file(state_path: &str) -> bool {
    match fs::read_to_string(state_path) {
        Ok(contents) => match DesiredState::from_raw_yaml(&contents) {
            Ok(_desired_state) => {
                info!(state_path, "Desired state file is valid");
                true
            }
            Err(error_detail) => {
                error!(state_path, "Invalid desired state file : {error_detail}");
                false
            }
        },
        Err(error_detail) => {
            error!(
                state_path,
                "Cannot read desired state file : {error_detail}"
            );
            false
        }
    }
}

/// Install the logs: everything is written by a separate thread, so a slow output
/// never slows a run down (lines are dropped and counted instead).
fn init_logging(format: LogFormat) -> (NonBlocking, NonBlockingGuard) {
    let (writer, guard) = non_blocking_stdout();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    match format {
        LogFormat::Text => {
            // The live view is printed for humans by `live::print`, not as log lines
            let not_live = filter_fn(|metadata| !metadata.target().starts_with("regent_sdk::live"));
            tracing_subscriber::registry()
                .with(filter)
                .with(
                    tracing_subscriber::fmt::layer()
                        .with_writer(writer.clone())
                        .with_ansi(std::io::stdout().is_terminal())
                        .with_filter(not_live),
                )
                .init();
        }
        LogFormat::Json => {
            tracing_subscriber::registry()
                .with(filter)
                .with(
                    JsonLayer::new(writer.clone())
                        .with_field("service", "reg")
                        .with_field("version", env!("CARGO_PKG_VERSION")),
                )
                .init();
        }
    }
    (writer, guard)
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    let (writer, guard) = init_logging(args.log_format);

    let code = run(&args).await;

    drop(guard); // writes the queued lines
    if writer.dropped_lines() > 0 {
        eprintln!(
            "reg: {} log line(s) dropped (output too slow)",
            writer.dropped_lines()
        );
    }
    code
}

async fn run(args: &Args) -> ExitCode {
    match &args.mode {
        Mode::Validate => {
            if args.inventory.is_none() && args.state.is_none() && args.runbooks.is_none() {
                Args::command()
                    .error(
                        clap::error::ErrorKind::MissingRequiredArgument,
                        "at least one of --inventory, --state or --runbooks is required in validate mode",
                    )
                    .exit();
            }

            let mut all_valid = true;
            if let Some(inventory_path) = &args.inventory
                && !validate_inventory_file(inventory_path)
            {
                all_valid = false;
            }
            if let Some(state_path) = &args.state
                && !validate_state_file(state_path)
            {
                all_valid = false;
            }
            if let Some(dir) = &args.runbooks {
                match load_runbooks(Path::new(dir)) {
                    Ok(runbooks) => info!(dir, count = runbooks.len(), "Runbooks are valid"),
                    Err(details) => {
                        error!(dir, "Invalid runbook : {details}");
                        all_valid = false;
                    }
                }
            }
            if all_valid {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Mode::Assess | Mode::Apply => {
            let work = match (&args.inventory, &args.state, &args.runbook, &args.mode) {
                (Some(_), None, Some(_), Mode::Assess) => Args::command()
                    .error(
                        clap::error::ErrorKind::ArgumentConflict,
                        "a runbook run changes hosts: use -m apply",
                    )
                    .exit(),
                (Some(_), None, Some(name), _) => match runbook_call(name, &args.inputs) {
                    Ok(call) => Work::Runbook(call),
                    Err(details) => Args::command()
                        .error(clap::error::ErrorKind::InvalidValue, details)
                        .exit(),
                },
                (Some(_), Some(state), None, _) => Work::State(state.clone()),
                _ => Args::command()
                    .error(
                        clap::error::ErrorKind::MissingRequiredArgument,
                        "--inventory and either --state or --runbook are required in assess and apply modes",
                    )
                    .exit(),
            };
            let inventory_path = args.inventory.as_deref().unwrap_or_default();
            let runbooks = match &args.runbooks {
                Some(dir) => match load_runbooks(Path::new(dir)) {
                    Ok(runbooks) => runbooks,
                    Err(details) => {
                        error!(dir, "Invalid runbook : {details}");
                        return ExitCode::FAILURE;
                    }
                },
                None => Vec::new(),
            };
            let live = match (args.no_live, args.log_format) {
                (true, _) => Live::Off,
                (false, LogFormat::Text) => Live::Printed,
                (false, LogFormat::Json) => Live::Logged,
            };
            run_compliance(inventory_path, work, runbooks, &args.mode, live).await
        }
    }
}

/// What an Assess or Apply runs.
enum Work {
    /// The desired state of this file.
    State(String),
    /// A runbook on its own.
    Runbook(RunbookCall),
}

fn runbook_call(name: &str, inputs: &[String]) -> Result<RunbookCall, String> {
    let mut call = RunbookCall::new(name);
    for input in inputs {
        let Some((key, value)) = input.split_once('=') else {
            return Err(format!("--input {input}: expected NAME=VALUE"));
        };
        let value = yaml_serde::from_str::<InputValue>(value)
            .ok()
            .filter(|parsed| !matches!(parsed, InputValue::Secret(_)))
            .unwrap_or_else(|| InputValue::Text(value.to_string()));
        call = call.with_input(key, value);
    }
    Ok(call)
}

/// The runbooks of `dir` (`*.yaml`, `*.yml`, script files relative to each).
fn load_runbooks(dir: &Path) -> Result<Vec<Runbook>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut files: Vec<_> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "yaml" || extension == "yml")
        })
        .collect();
    files.sort();
    let mut runbooks: Vec<Runbook> = Vec::new();
    for file in files {
        let runbook = Runbook::from_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        runbook
            .check()
            .map_err(|e| format!("{}: {e}", file.display()))?;
        if runbooks.iter().any(|known| known.name == runbook.name) {
            return Err(format!(
                "{}: a runbook named {} is defined twice",
                file.display(),
                runbook.name
            ));
        }
        runbooks.push(runbook);
    }
    Ok(runbooks)
}

/// The inventory's name and hosts, connected, each knowing `runbooks`.
async fn connect(
    inventory: &Inventory,
    pool: SecretProvidersPool,
    runbooks: &[Runbook],
) -> Result<(String, HashMap<String, ManagedHost>), String> {
    let form = yaml_serde::to_value(inventory).map_err(|e| e.to_string())?;
    let name: String = form
        .get("Name")
        .and_then(|name| name.as_str())
        .unwrap_or_default()
        .to_string();
    let builders: HashMap<String, ManagedHostBuilder> = match form.get("Hosts") {
        Some(hosts) => yaml_serde::from_value(hosts.clone()).map_err(|e| e.to_string())?,
        None => HashMap::new(),
    };
    let mut set = JoinSet::new();
    for (host_id, builder) in builders {
        let pool = pool.clone();
        let runbooks = runbooks.to_vec();
        set.spawn(async move {
            let mut host = builder
                .build(Some(pool))
                .await
                .map_err(|e| format!("{host_id}: {e}"))?;
            host.connect()
                .await
                .map_err(|e| format!("{host_id}: {e}"))?;
            host.set_runbooks(runbooks);
            Ok::<(String, ManagedHost), String>((host_id, host))
        });
    }
    let mut hosts = HashMap::new();
    let mut failures = Vec::new();
    for result in set.join_all().await {
        match result {
            Ok((host_id, host)) => {
                hosts.insert(host_id, host);
            }
            Err(details) => failures.push(details),
        }
    }
    if failures.is_empty() {
        info!("Connected to {} host(s)", hosts.len());
        Ok((name, hosts))
    } else {
        Err(failures.join(", "))
    }
}

/// Where the live view goes.
enum Live {
    Off,
    /// Printed for humans (text logs)
    Printed,
    /// In the logs only (JSON logs)
    Logged,
}

async fn run_compliance(
    inventory_path: &str,
    work: Work,
    runbooks: Vec<Runbook>,
    mode: &Mode,
    live: Live,
) -> ExitCode {
    let inventory_contents = match fs::read_to_string(inventory_path) {
        Ok(contents) => contents,
        Err(error_detail) => {
            error!(
                inventory_path,
                "Cannot read inventory file : {error_detail}"
            );
            return ExitCode::FAILURE;
        }
    };
    let inventory = match Inventory::from_raw_yaml(&inventory_contents) {
        Ok(inventory) => inventory,
        Err(error_detail) => {
            error!(inventory_path, "Invalid inventory file : {error_detail}");
            return ExitCode::FAILURE;
        }
    };

    let secrets_providers_pool = SecretProvidersPoolBuilder::new()
        .with_default_provider(&SecretProvider::env_var("env_var"))
        .add_provider(&SecretProvider::files("file"))
        .build()
        .unwrap();

    let (name, mut hosts) = match connect(&inventory, secrets_providers_pool, &runbooks).await {
        Ok(connected) => connected,
        Err(details) => {
            error!("Failed to connect : {details}");
            return ExitCode::FAILURE;
        }
    };

    // Live view: what each host does while the run goes on
    let (sink, printer) = match live {
        Live::Off => (None, None),
        Live::Printed => {
            let (sink, updates) = LiveSink::channel(LIVE_VIEW_CAPACITY);
            let printer = tokio::spawn(live::print(updates, live::Style::detect()));
            (Some(Some(sink)), Some(printer))
        }
        Live::Logged => (Some(None), None),
    };

    let desired_state_path = match work {
        Work::State(path) => path,
        Work::Runbook(call) => {
            for host in hosts.values_mut() {
                if let Some(sink) = &sink {
                    host.enable_live(sink.clone());
                }
            }
            drop(sink);
            let mut runs = JoinSet::new();
            for (host_id, mut host) in hosts {
                let call = call.clone();
                runs.spawn(async move {
                    let report = host.run_runbook(&call, &CancellationToken::new()).await;
                    host.disable_live();
                    (host_id, report)
                });
            }
            let reports = runs.join_all().await;
            if let Some(printer) = printer {
                let _ = printer.await;
            }
            let mut all_succeeded = true;
            for (host_id, report) in reports {
                match report {
                    Ok(report) if report.succeeded() => {
                        info!(host_id, runbook = report.summary(), "Runbook succeeded")
                    }
                    Ok(report) => {
                        all_succeeded = false;
                        error!(host_id, runbook = report.summary(), "Runbook failed")
                    }
                    Err(details) => {
                        all_succeeded = false;
                        error!(host_id, "Runbook not run : {details}")
                    }
                }
            }
            return if all_succeeded {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };

    let desired_state = match fs::read_to_string(&desired_state_path)
        .map_err(|e| e.to_string())
        .and_then(|text| DesiredState::from_raw_yaml(&text).map_err(|e| format!("{e:?}")))
    {
        Ok(state) => state,
        Err(error_detail) => {
            error!("Wrong yaml content : {error_detail}");
            return ExitCode::FAILURE;
        }
    };
    let mut connected_inventory = ConnectedInventory::from(name, hosts);
    if let Some(sink) = sink {
        connected_inventory.enable_live(sink);
    }

    let compliance_result = match mode {
        Mode::Assess => connected_inventory.assess_compliance(&desired_state).await,
        Mode::Apply => {
            connected_inventory
                .apply_desired_state(&desired_state)
                .await
        }
        Mode::Validate => unreachable!("validate mode does not run compliance operations"),
    };

    // Release the hosts' senders so that the printer finishes before the summary
    connected_inventory.disable_live();
    if let Some(printer) = printer {
        let _ = printer.await;
    }

    match compliance_result {
        Ok(inventory_compliance) => {
            for (host_id, host_status) in inventory_compliance {
                match host_status.state {
                    HostStatus::Compliant => {
                        info!(host_id, "Already compliant");
                    }
                    HostStatus::NonCompliant => {
                        warn!(host_id, "Not compliant");
                    }
                    HostStatus::Remediated => {
                        info!(host_id, "Desired state applied");
                    }
                    HostStatus::Failed => {
                        error!(host_id, "Failed to apply the desired state");
                    }
                    HostStatus::Cancelled => {
                        warn!(host_id, "Cancelled");
                    }
                    HostStatus::PartiallyAssessed => {
                        warn!(host_id, "Partially assessed (some tasks cannot be checked)");
                    }
                }
                for attribute in host_status.attributes() {
                    if let Some(limit) = &attribute.remediation_limit_reached {
                        warn!(
                            host_id,
                            attribute = attribute.name,
                            failures = limit.failures,
                            "Not remediated: remediation limit reached"
                        );
                    }
                    if let Some(reason) = &attribute.refused {
                        warn!(
                            host_id,
                            attribute = attribute.name,
                            reason,
                            "Not remediated"
                        );
                    }
                    if let Some(runbook) = attribute.runbook.as_ref().filter(|r| !r.succeeded()) {
                        warn!(
                            host_id,
                            attribute = attribute.name,
                            runbook = runbook.summary(),
                            "Runbook failed"
                        );
                    }
                }
            }
        }
        Err(_error_detail) => {
            // Not showing the error details here as they are already logged by regent-sdk
            error!("Compliance not reached");
        }
    }
    ExitCode::SUCCESS
}
