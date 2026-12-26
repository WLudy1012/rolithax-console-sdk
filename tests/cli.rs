use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;

fn sdk(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rolithax-schema-sdk"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}
fn success(root: &Path, args: &[&str]) -> Value {
    let out = sdk(root, args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
fn scaffolds_without_native_or_working_directory_assumptions() {
    let t = tempdir().unwrap();
    let p = t.path();
    for (name, engine, version) in [("legacy", "yaml", "2"), ("modern", "lua", "3")] {
        let args = [
            "init",
            name,
            "example.panel",
            "--engine",
            engine,
            "--sdk-version",
            version,
        ];
        success(p, &args);
        assert!(p.join(name).join("fixtures/logs.txt").is_file());
        assert!(!sdk(p, &args).status.success());
        let manifest: Value =
            serde_json::from_slice(&fs::read(p.join(name).join("plugin.json")).unwrap()).unwrap();
        assert_eq!(manifest["id"], "example.panel");
        assert_eq!(
            manifest["sdkVersion"].as_i64().unwrap().to_string(),
            version
        );
    }
    assert!(!sdk(p, &["init", "bad", "../escape"]).status.success());
}
#[test]
fn fixtures_packages_and_atomic_failure() {
    if std::env::var_os("ROLITHAX_SCHEMA_CLI").is_none() {
        return;
    }
    let t = tempdir().unwrap();
    let p = t.path();
    success(p, &["init", "panel", "example.panel"]);
    success(p, &["test", "panel"]);
    let fixtures = p.join("panel/fixtures");
    let case = fixtures.join("unrelated");
    fs::create_dir(&case).unwrap();
    fs::write(case.join("logs.txt"), "random\n").unwrap();
    fs::write(case.join("expected.json"), "{}").unwrap();
    assert_eq!(
        success(p, &["test", "panel"])["passed"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    fs::write(case.join("expected.json"), r#"{"nonexistent":"x"}"#).unwrap();
    assert!(!sdk(p, &["test", "panel"]).status.success());
    fs::write(case.join("expected.json"), "{}").unwrap();
    let commands = fixtures.join("actions.json");
    fs::write(&commands, r#"[{"actionId":"refresh-players","expected":"list"},{"actionId":"refresh-players","grant":false,"expected":null}]"#).unwrap();
    assert_eq!(success(p, &["test", "panel"])["actions"], 2);
    assert_eq!(success(p, &["test-actions", "panel"])["actions"], 2);
    fs::write(&commands, r#"[{"actionId":"typo","expected":null}]"#).unwrap();
    assert!(!sdk(p, &["test-actions", "panel"]).status.success());
    fs::write(
        &commands,
        r#"[{"actionId":"refresh-players","grant":false,"expected":"list"}]"#,
    )
    .unwrap();
    assert!(!sdk(p, &["test", "panel"]).status.success());
    let meta = success(p, &["pack", "panel", "out.zip"]);
    assert_eq!(
        meta["sha256"],
        success(p, &["pack", "panel", "other.zip"])["sha256"]
    );
    assert_eq!(
        success(p, &["check", "out.zip", "--format", "json"])["id"],
        "example.panel"
    );
    let before = fs::read(p.join("out.zip")).unwrap();
    fs::write(p.join("panel/assets/icon.png"), b"broken").unwrap();
    assert!(!sdk(p, &["pack", "panel", "out.zip"]).status.success());
    assert_eq!(before, fs::read(p.join("out.zip")).unwrap());
    fs::write(p.join("bad.zip"), b"broken").unwrap();
    let err = sdk(p, &["check", "bad.zip", "--format", "json"]);
    assert!(!err.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&err.stdout).unwrap()["ok"],
        json!(false)
    );
    let err = sdk(p, &["validate", "bad.zip"]);
    assert!(!err.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&err.stdout).unwrap()["ok"],
        json!(false)
    );
}

#[test]
fn source_index_updates_hashes_and_rejects_ambiguous_or_unsafe_sources() {
    if std::env::var_os("ROLITHAX_SCHEMA_CLI").is_none() {
        return;
    }
    let t = tempdir().unwrap();
    let root = t.path();
    success(
        root,
        &["init", "panel", "example.panel", "--sdk-version", "2"],
    );
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("panel/plugin.json")).unwrap()).unwrap();
    let files: Vec<_> = ["plugin.json", "rules.yaml", "ui.xml"]
        .iter()
        .map(|name| json!({"path":name,"sha256":"0".repeat(64),"size":0}))
        .collect();
    let mut catalog = json!({"schemaVersion":1,"id":"example.source","name":"Example","plugins":[{"id":"example.panel","name":"Panel","description":"Example","version":manifest["version"],"engine":"yaml","source":{"type":"files","path":"panel","files":files}}]});
    let fence = |doc: &Value| format!("```rolithax-schema-repository\n{doc}\n```\n");
    let write = |s: &str| fs::write(root.join("README.md"), s).unwrap();
    write(&fence(&catalog));
    assert!(!sdk(root, &["source-index", ".", "--check"])
        .status
        .success());
    let updated = success(root, &["source-index", "."]);
    assert_eq!(updated, success(root, &["source-index", ".", "--check"]));
    success(root, &["init", "modern", "example.modern"]);
    let mut modern: Value =
        serde_json::from_slice(&fs::read(root.join("modern/plugin.json")).unwrap()).unwrap();
    let icon = &modern["assets"][0];
    let icon = json!({"path":format!("modern/{}",icon["path"].as_str().unwrap()),
        "sha256":icon["sha256"],"size":icon["size"],"mediaType":"image/png"});
    modern["icon"] = icon.clone();
    modern["source"] = catalog["plugins"][0]["source"].clone();
    modern["source"]["path"] = "modern".into();
    let current = json!({"schemaVersion":2,"id":"example.source","name":"Modern",
        "description":"Current catalog","homepage":"https://example.org/source",
        "authors":["Example"],"icon":icon,"plugins":[modern]});
    let v2 = format!("```rolithax-schema-repository-v2\n{current}\n```\n");
    write(&(v2.clone() + &fence(&catalog)));
    let combined = success(root, &["source-index", "."]);
    assert_eq!(combined["schemaVersion"], 2);
    success(root, &["source-index", ".", "--check"]);
    fs::write(
        root.join("panel/rules.yaml"),
        fs::read_to_string(root.join("panel/rules.yaml")).unwrap() + "\n",
    )
    .unwrap();
    assert!(!sdk(root, &["source-index", ".", "--check"])
        .status
        .success());
    success(root, &["source-index", "."]);
    success(root, &["source-index", ".", "--check"]);
    write(&fence(&catalog).repeat(2));
    assert!(!sdk(root, &["source-index", "."]).status.success());
    catalog["plugins"][0]["readme"] = "../../escape".into();
    write(&fence(&catalog));
    assert!(!sdk(root, &["source-index", "."]).status.success());
    catalog["plugins"][0]
        .as_object_mut()
        .unwrap()
        .remove("readme");
    catalog["plugins"][0]["source"]["path"] = "../escape".into();
    write(&fence(&catalog));
    assert!(!sdk(root, &["source-index", "."]).status.success());
}

#[test]
fn rejects_duplicate_archive_entries_and_manifest_keys() {
    use std::io::Write;
    if std::env::var_os("ROLITHAX_SCHEMA_CLI").is_none() {
        return;
    }
    let t = tempdir().unwrap();
    let root = t.path();
    success(
        root,
        &["init", "panel", "example.panel", "--sdk-version", "2"],
    );
    let mut archive = zip::ZipWriter::new(fs::File::create(root.join("duplicate.zip")).unwrap());
    for name in ["plugin.json", "plugin.json", "ui.xml", "rules.yaml"] {
        archive
            .start_file(name, zip::write::FileOptions::default())
            .unwrap();
        archive
            .write_all(&fs::read(root.join("panel").join(name)).unwrap())
            .unwrap();
    }
    archive.finish().unwrap();
    assert!(!sdk(root, &["check", "duplicate.zip"]).status.success());
    let path = root.join("panel/plugin.json");
    let doc = fs::read_to_string(&path)
        .unwrap()
        .replacen('{', r#"{"id":"other.id","#, 1);
    fs::write(path, doc).unwrap();
    assert!(!sdk(root, &["check", "panel"]).status.success());
}

#[test]
fn sdk1_manifest_limits_and_reserved_id_are_enforced() {
    if std::env::var_os("ROLITHAX_SCHEMA_CLI").is_none() {
        return;
    }
    let t = tempdir().unwrap();
    let p = t.path();
    let legacy = p.join("legacy");
    fs::create_dir_all(&legacy).unwrap();
    let manifest = r#"{"id":"example.legacy","version":"1.0.0","sdkVersion":1,"server":"paper"}"#;
    fs::write(legacy.join("plugin.json"), manifest).unwrap();
    fs::write(
        legacy.join("ui.xml"),
        r#"<panel title="Legacy"><status id="state" label="状态" field="state"/></panel>"#,
    )
    .unwrap();
    fs::write(
        legacy.join("rules.yaml"),
        "initial:\n  state: \"waiting\"\n",
    )
    .unwrap();
    assert!(sdk(p, &["check", "legacy"]).status.success());

    fs::write(
        legacy.join("plugin.json"),
        format!("{manifest}{}", " ".repeat(9000 - manifest.len())),
    )
    .unwrap();
    let err = sdk(p, &["check", "legacy", "--format", "json"]);
    assert!(!err.status.success());
    assert!(String::from_utf8_lossy(&err.stdout).contains("8192"));

    fs::write(
        legacy.join("plugin.json"),
        r#"{"id":"rolithax.paper","version":"1.0.0","sdkVersion":1,"server":"paper"}"#,
    )
    .unwrap();
    let err = sdk(p, &["check", "legacy", "--format", "json"]);
    assert!(!err.status.success());
    assert!(String::from_utf8_lossy(&err.stdout).contains("Reserved"));
    assert!(!sdk(p, &["init", "reserved", "rolithax.paper"])
        .status
        .success());
}

#[test]
fn bench_defaults_to_five_runs() {
    if std::env::var_os("ROLITHAX_SCHEMA_CLI").is_none() {
        return;
    }
    let t = tempdir().unwrap();
    let p = t.path();
    success(p, &["init", "bench-panel", "example.bench-panel"]);
    let report = success(
        p,
        &["bench", "bench-panel", "bench-panel/fixtures/logs.txt"],
    );
    assert_eq!(report["runs"], 5);
    assert!(report["lines"].as_u64().unwrap() > 0);
}

#[test]
fn packing_never_replaces_its_source_or_fixtures() {
    if std::env::var_os("ROLITHAX_SCHEMA_CLI").is_none() {
        return;
    }
    let t = tempdir().unwrap();
    let p = t.path();
    success(p, &["init", "panel", "example.panel"]);
    for name in [
        "panel/plugin.json",
        "panel/ui.xml",
        "panel/rules.yaml",
        "panel/assets/icon.png",
        "panel/fixtures/logs.txt",
        "panel/assets/../ui.xml",
    ] {
        let path = p.join(name);
        let before = fs::read(&path).unwrap();
        let failure = sdk(p, &["pack", "panel", name]);
        assert!(!failure.status.success(), "{name}");
        assert!(String::from_utf8_lossy(&failure.stderr).contains("overwrite"));
        assert_eq!(before, fs::read(path).unwrap());
    }
    let dest = "panel/dist/plugin.zip";
    let first = success(p, &["pack", "panel", dest]);
    assert_eq!(first, success(p, &["pack", "panel", dest]));
    let before = fs::read(p.join(dest)).unwrap();
    assert!(!sdk(p, &["pack", dest, dest]).status.success());
    assert_eq!(before, fs::read(p.join(dest)).unwrap());
}
