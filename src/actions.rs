use crate::engine::Engine;
use crate::package::{field, file, Package};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::path::Path;

pub fn test(engine: &mut Engine, package: &Package, path: &Path) -> Result<usize> {
    let source = crate::parse(&file(path, 256 << 10)?)?;
    let cases = source.as_array().context("Expected action fixture array")?;
    ensure!(
        (1..=256).contains(&cases.len()),
        "Expected 1 to 256 action cases"
    );
    let metadata = engine.inspect(package)?;
    for (index, case) in cases.iter().enumerate() {
        check(engine, package, &metadata, case)
            .with_context(|| format!("{} case {}", path.display(), index + 1))?;
    }
    Ok(cases.len())
}

fn check(engine: &mut Engine, package: &Package, metadata: &Value, case: &Value) -> Result<()> {
    let object = case.as_object().context("Expected action fixture object")?;
    ensure!(
        object
            .keys()
            .all(|key| ["actionId", "arguments", "grant", "expected"].contains(&key.as_str())),
        "Unexpected action fixture key"
    );
    let id = field(case, "actionId")?;
    let expected = object.get("expected").context("Missing expected result")?;
    let arguments = object
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    ensure!(arguments.is_object(), "Expected an arguments object");
    let grant = object
        .get("grant")
        .map(|value| value.as_bool().context("Expected boolean grant"))
        .transpose()?
        .unwrap_or(true);
    let operation = if metadata["commands"].get(id).is_some() {
        ensure!(
            expected.is_null() || expected.is_string(),
            "Expected command text or null"
        );
        "command"
    } else {
        ensure!(metadata["actions"].get(id).is_some(), "Unknown action {id}");
        ensure!(
            expected.is_null() || expected.is_object(),
            "Expected host intent or null"
        );
        "prepareAction"
    };
    let grants = if grant { vec![id] } else { Vec::new() };
    engine.call(json!({"op":"reset"}))?;
    let snapshot =
        engine.call(json!({"op":"reload","source":package.source,"allowedCommands":grants}))?;
    let actual = engine.call(json!({
        "op":operation,"actionId":id,"arguments":arguments,
        "expectedRevision":snapshot["packageRevision"]
    }))?;
    ensure!(
        actual == *expected,
        "{id}: expected {expected}, found {actual}"
    );
    Ok(())
}
