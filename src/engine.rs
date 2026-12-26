use crate::package::{field, file, Package};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

pub const MAX_FIXTURE_BYTES: u64 = 16 << 20;

pub struct Engine {
    child: Child,
    input: BufWriter<ChildStdin>,
    output: BufReader<ChildStdout>,
    pub path: PathBuf,
    pub info: Value,
    used: bool,
}
impl Engine {
    pub fn start(explicit: Option<PathBuf>) -> Result<Self> {
        let name = if cfg!(windows) {
            "rolithax-schema.exe"
        } else {
            "rolithax-schema"
        };
        let sibling = env::current_exe()?.with_file_name(name);
        let path = explicit
            .or_else(|| env::var_os("ROLITHAX_SCHEMA_CLI").map(Into::into))
            .unwrap_or_else(|| {
                if sibling.is_file() {
                    sibling
                } else {
                    name.into()
                }
            });
        let mut child = Command::new(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .with_context(|| {
                format!(
                    "Cannot start {} (set ROLITHAX_SCHEMA_CLI or pass --native)",
                    path.display()
                )
            })?;
        let input = BufWriter::new(child.stdin.take().unwrap());
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut engine = Self {
            child,
            input,
            output,
            path,
            info: Value::Null,
            used: false,
        };
        engine.info = engine.call(json!({"op":"version"}))?;
        Ok(engine)
    }
    pub fn call(&mut self, req: Value) -> Result<Value> {
        serde_json::to_writer(&mut self.input, &req)?;
        self.input.write_all(b"\n")?;
        self.input.flush()?;
        let mut line = String::new();
        self.output.by_ref().take(4 << 20).read_line(&mut line)?;
        ensure!(line.ends_with('\n'), "Missing or oversized native response");
        let mut resp: Value = serde_json::from_str(&line)?;
        if resp["ok"] != true {
            let e = &resp["error"];
            bail!(
                "{}:{}: {}",
                e["file"].as_str().unwrap_or("native"),
                e["line"],
                e["message"].as_str().unwrap_or("protocol error")
            )
        }
        Ok(resp["data"].take())
    }
    pub fn inspect(&mut self, p: &Package) -> Result<Value> {
        let info = self.call(json!({"op":"inspect","source":p.source}))?;
        ensure!(info["id"] == p.manifest["id"], "Identity mismatch");
        Ok(info)
    }
    fn flush_logs(&mut self, lines: &mut Vec<String>) -> Result<()> {
        if !lines.is_empty() {
            if self.info["maxLogBatch"].as_u64().unwrap_or(0) >= 128 {
                self.call(json!({"op":"logs","lines":lines}))?;
            } else {
                for line in lines.iter() {
                    self.call(json!({"op":"log","text":line}))?;
                }
            }
            lines.clear();
        }
        Ok(())
    }
    pub fn replay(
        &mut self,
        p: &Package,
        logs: &Path,
        expected: Option<&Path>,
        events: Option<&Path>,
    ) -> Result<Value> {
        let fp = fs::File::open(logs).with_context(|| logs.display().to_string())?;
        let meta = fp.metadata()?;
        ensure!(
            meta.is_file() && meta.len() <= MAX_FIXTURE_BYTES,
            "Expected a log file of at most 16 MiB"
        );
        let reader = BufReader::new(fp.take(MAX_FIXTURE_BYTES + 1));
        self.replay_reader(p, reader, expected, events)
    }

    pub fn replay_reader(
        &mut self,
        p: &Package,
        mut reader: impl BufRead,
        expected: Option<&Path>,
        events: Option<&Path>,
    ) -> Result<Value> {
        if self.used {
            self.call(json!({"op":"reset"}))?;
        }
        self.used = true;
        let rev = self.call(json!({"op":"reload","source":p.source,"allowedCommands":[]}))?
            ["packageRevision"]
            .clone();
        let mut lines = Vec::with_capacity(128);
        let (mut total, mut bytes, mut count) = (0, 0, 0);
        let mut raw = String::new();
        loop {
            raw.clear();
            let n = reader.read_line(&mut raw)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            count += 1;
            ensure!(
                count <= 100000 && total <= MAX_FIXTURE_BYTES,
                "Fixture limit exceeded"
            );
            let line = raw.trim_end_matches(['\r', '\n']);
            let line = if count == 1 {
                line.trim_start_matches('\u{feff}')
            } else {
                line
            };
            if line.len() > 8192 {
                self.flush_logs(&mut lines)?;
                self.call(json!({"op":"gap"}))?;
                bytes = 0;
                continue;
            }
            bytes += line.len();
            lines.push(line.to_owned());
            if lines.len() == 128 || bytes >= 48 * 1024 {
                self.flush_logs(&mut lines)?;
                bytes = 0;
            }
        }
        self.flush_logs(&mut lines)?;
        if let Some(path) = events {
            let v = crate::parse(&file(path, 256 << 10)?)?;
            let events = v.as_array().context("Expected event array")?;
            ensure!(events.len() <= 256, "Too many events");
            for event in events {
                ensure!(
                    event.as_object().is_some_and(|m| m.len() == 2)
                        && matches!(field(event, "eventType")?, "preflight" | "action")
                        && event["result"].is_object(),
                    "Invalid fixture event"
                );
                self.call(json!({"op":"event","expectedRevision":rev,"eventType":event["eventType"],"result":event["result"]}))?;
            }
        }
        let snapshot = self.call(json!({"op":"snapshot"}))?;
        if let Some(path) = expected {
            let v = crate::parse(&file(path, 1 << 20)?)?;
            for (k, target) in v.as_object().context("Expected field map")? {
                ensure!(
                    snapshot["values"].get(k) == Some(target),
                    "{}: {k}: expected {target}, found {}",
                    path.display(),
                    snapshot["values"][k]
                );
            }
        }
        Ok(snapshot)
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
