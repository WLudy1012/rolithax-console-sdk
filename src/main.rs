mod actions;
mod catalog;
mod engine;
mod json;
mod package;
pub use crate::json::parse;
use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use engine::Engine;
use package::{atomic, checksum, Package};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Parser)]
#[command(version, about = "Develop, replay and package Rolithax Schema plugins")]
struct Cli {
    #[arg(long, global = true)]
    native: Option<PathBuf>,
    #[command(subcommand)]
    command: Cmd,
}
#[derive(Subcommand)]
enum Cmd {
    /// Generate a project with a working replay fixture
    Init {
        directory: PathBuf,
        #[arg(default_value = "example.paper-panel")]
        id: String,
        #[arg(long,default_value="yaml",value_parser=["yaml","lua"])]
        engine: String,
        #[arg(long,default_value_t=3,value_parser=clap::value_parser!(u8).range(2..=3))]
        sdk_version: u8,
    },
    /// Show CLI/runtime versions, SDK range, log batch limit and YAML features
    Doctor,
    /// Compatibility alias for `check --format json` (directory or ZIP)
    Validate {
        directory: PathBuf,
    },
    /// Validate a project directory or ZIP with the native engine
    Check {
        target: PathBuf,
        #[arg(long,default_value="text",value_parser=["text","json"])]
        format: String,
    },
    Replay {
        directory: PathBuf,
        logs: PathBuf,
        expected: Option<PathBuf>,
        #[arg(long)]
        events: Option<PathBuf>,
    },
    /// Run fixtures/logs.txt and each named fixtures/<case>/logs.txt
    Test {
        directory: PathBuf,
    },
    /// Assert rendered commands and host intents without running them
    TestActions {
        target: PathBuf,
        fixtures: Option<PathBuf>,
    },
    /// Time fixture ingestion and report lines per second
    Bench {
        directory: PathBuf,
        logs: PathBuf,
        #[arg(long,default_value_t=5,value_parser=clap::value_parser!(u8).range(1..=30))]
        runs: u8,
    },
    Pack {
        directory: PathBuf,
        output: PathBuf,
    },
    SourceIndex {
        directory: PathBuf,
        #[arg(long)]
        check: bool,
    },
    Fetch {
        repository: String,
        id: String,
        output: PathBuf,
        #[arg(long)]
        asset_cache: Option<PathBuf>,
    },
}
fn fixtures(dir: &Path, engine: &mut Engine, p: &Package) -> Result<Value> {
    let root = dir.join("fixtures");
    let mut logs = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            let log = path.join("logs.txt");
            if log.is_file() {
                logs.push(log);
            }
        } else if entry.file_type()?.is_file()
            && (path.file_name().is_some_and(|s| s == "logs.txt")
                || path.extension().is_some_and(|s| s == "log"))
        {
            logs.push(path);
        }
    }
    logs.sort();
    ensure!(!logs.is_empty(), "No fixture cases in {}", root.display());
    for log in &logs {
        let parent = log.parent().unwrap();
        let stem = log
            .file_stem()
            .and_then(|s| s.to_str())
            .context("Invalid fixture name")?;
        let specific = parent.join(format!("{stem}-expected.json"));
        let version = parent.join(format!(
            "{}-expected.json",
            stem.strip_suffix("-en").unwrap_or(stem)
        ));
        let expected = [specific, version]
            .into_iter()
            .find(|path| path.is_file())
            .unwrap_or_else(|| parent.join("expected.json"));
        let events = parent.join("events.json");
        engine
            .replay(
                p,
                log,
                Some(&expected),
                events.is_file().then_some(events.as_path()),
            )
            .with_context(|| log.display().to_string())?;
    }
    let action_fixtures = root.join("actions.json");
    let actions = if action_fixtures.is_file() {
        actions::test(engine, p, &action_fixtures)?
    } else {
        0
    };
    Ok(json!({"passed":logs,"actions":actions}))
}
fn run(cli: Cli) -> Result<Value> {
    if let Cmd::Init {
        directory,
        id,
        engine,
        sdk_version,
    } = cli.command
    {
        return package::init(&directory, &id, &engine, sdk_version);
    }
    let mut e = Engine::start(cli.native)?;
    match cli.command {
        Cmd::Init { .. } => unreachable!(),
        Cmd::Doctor => {
            ensure!(
                e.info["maxSdk"].as_u64().unwrap_or(0) >= 3,
                "Native parser needs SDK 3"
            );
            let mut v = e.info.clone();
            v["sdk"] = env!("CARGO_PKG_VERSION").into();
            v["native"] = json!(e.path);
            v["platform"] = std::env::consts::OS.into();
            v["architecture"] = std::env::consts::ARCH.into();
            Ok(v)
        }
        Cmd::Validate { directory }
        | Cmd::Check {
            target: directory, ..
        } => e.inspect(&Package::open(&directory)?),
        Cmd::Replay {
            directory,
            logs,
            expected,
            events,
        } => e.replay(
            &Package::open(&directory)?,
            &logs,
            expected.as_deref(),
            events.as_deref(),
        ),
        Cmd::Test { directory } => fixtures(&directory, &mut e, &Package::open(&directory)?),
        Cmd::TestActions { target, fixtures } => {
            let fixtures = fixtures.unwrap_or_else(|| target.join("fixtures/actions.json"));
            Ok(json!({"actions":actions::test(&mut e, &Package::open(&target)?, &fixtures)?}))
        }
        Cmd::Bench {
            directory,
            logs,
            runs,
        } => {
            let p = Package::open(&directory)?;
            let bytes = package::file(&logs, 16 << 20)?;
            let count = bytes.iter().filter(|&&b| b == b'\n').count()
                + usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"));
            drop(bytes);
            let mut times = Vec::new();
            for _ in 0..runs {
                let start = Instant::now();
                e.replay(&p, &logs, None, None)?;
                times.push(start.elapsed().as_secs_f64());
            }
            times.sort_by(f64::total_cmp);
            let mid = times.len() / 2;
            let seconds = (times[mid] + times[(times.len() - 1) / 2]) / 2.0;
            Ok(
                json!({"lines":count,"runs":runs,"medianSeconds":seconds,"linesPerSecond":count as f64/seconds}),
            )
        }
        Cmd::Pack { directory, output } => {
            let p = Package::open(&directory)?;
            let meta = e.inspect(&p)?;
            let b = p.zip()?;
            atomic(&output, &b)?;
            Ok(
                json!({"id":meta["id"],"version":meta["version"],"file":output,"size":b.len(),"sha256":checksum(&b)}),
            )
        }
        Cmd::SourceIndex { directory, check } => catalog::index(&directory, check, &mut e),
        Cmd::Fetch {
            repository,
            id,
            output,
            asset_cache,
        } => catalog::fetch(&repository, &id, &output, asset_cache, &mut e),
    }
}
fn main() {
    let cli = Cli::parse();
    let check = match &cli.command {
        Cmd::Check { format, .. } => Some(format.clone()),
        Cmd::Validate { .. } => Some("json".to_string()),
        _ => None,
    };
    match run(cli) {
        Ok(v) if check.as_deref() == Some("text") => println!(
            "OK {} {} (SDK {})",
            v["id"].as_str().unwrap_or(""),
            v["version"].as_str().unwrap_or(""),
            v["sdkVersion"]
        ),
        Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap()),
        Err(err) => {
            if check.as_deref() == Some("json") {
                println!("{}", json!({"ok":false,"error":format!("{err:#}")}));
            } else {
                eprintln!("error: {err:#}");
            }
            std::process::exit(1);
        }
    }
}
