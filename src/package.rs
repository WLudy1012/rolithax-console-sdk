use anyhow::{anyhow, bail, ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use zip::{write::FileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub const MODERN: u64 = 128 << 20;
pub const LEGACY: u64 = 512 << 10;
pub const README: u64 = 256 << 10;
pub fn limit(name: &str) -> Option<u64> {
    match name {
        "plugin.json" => Some(16384),
        "ui.xml" | "rules.yaml" => Some(65536),
        "business.lua" => Some(131072),
        _ => None,
    }
}
pub fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .with_context(|| format!("Expected string {k}"))
}
pub fn array<'a>(v: &'a Value, k: &str) -> Result<&'a Vec<Value>> {
    v[k].as_array()
        .with_context(|| format!("Expected array {k}"))
}
pub fn text(data: &[u8]) -> Result<&str> {
    Ok(std::str::from_utf8(
        data.strip_prefix(&[239, 187, 191]).unwrap_or(data),
    )?)
}
pub fn checksum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn safe(path: &str) -> Result<()> {
    ensure!(
        !path.is_empty()
            && path.len() <= 512
            && !path
                .chars()
                .any(|c| c.is_control() || "\\:%?#<>|*\"".contains(c)),
        "Invalid path {path}"
    );
    for part in path.split('/') {
        ensure!(
            !part.is_empty() && !part.ends_with(['.', ' ']),
            "Invalid path {path}"
        );
        let stem = part.split('.').next().unwrap().to_ascii_uppercase();
        ensure!(
            !matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX")
                && !(stem.len() == 4
                    && (stem.starts_with("LPT") || stem.starts_with("COM"))
                    && stem.as_bytes()[3].is_ascii_digit()),
            "Reserved path {path}"
        );
    }
    Ok(())
}
pub fn inside(root: &Path, name: &str) -> Result<PathBuf> {
    safe(name)?;
    let root = root.canonicalize()?;
    let mut path = root.clone();
    for part in name.split('/') {
        path.push(part);
        ensure!(
            !fs::symlink_metadata(&path)?.file_type().is_symlink(),
            "Link in {name}"
        );
    }
    ensure!(path.canonicalize()?.starts_with(root), "Path escapes root");
    Ok(path)
}
pub fn read(reader: impl Read, cap: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(cap + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= cap, "Input exceeds {cap} bytes");
    Ok(bytes)
}
pub fn file(path: &Path, cap: u64) -> Result<Vec<u8>> {
    let meta = fs::metadata(path).with_context(|| path.display().to_string())?;
    ensure!(
        meta.is_file() && meta.len() <= cap,
        "Expected file up to {cap} bytes: {}",
        path.display()
    );
    read(
        fs::File::open(path).with_context(|| path.display().to_string())?,
        cap,
    )
}
pub fn atomic(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(data)?;
    tmp.persist(path)?;
    Ok(())
}
pub fn hash_meta(v: &Value, cap: u64) -> Result<u64> {
    let n = v["size"].as_u64().context("Invalid size")?;
    let sha = field(v, "sha256")?;
    ensure!(
        n <= cap
            && sha.len() == 64
            && sha
                .bytes()
                .all(|x| x.is_ascii_digit() || (b'a'..=b'f').contains(&x)),
        "Invalid size or SHA-256"
    );
    Ok(n)
}
pub fn media(v: &Value, data: &[u8]) -> Result<()> {
    let kind = field(v, "mediaType")?;
    ensure!(
        match kind {
            "image/png" => data.starts_with(b"\x89PNG\r\n\x1a\n"),
            "image/jpeg" => data.starts_with(&[255, 216, 255]),
            "image/webp" => data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP"),
            "video/mp4" => data.get(4..8) == Some(b"ftyp"),
            _ => false,
        },
        "Invalid {kind} data"
    );
    Ok(())
}
pub fn verified(v: &Value, b: &[u8]) -> Result<()> {
    ensure!(
        v["size"].as_u64() == Some(b.len() as u64) && field(v, "sha256")? == checksum(b),
        "SHA-256 or size mismatch"
    );
    Ok(())
}
pub fn media_limit(v: &Value) -> Result<u64> {
    Ok(match field(v, "mediaType")? {
        "image/png" | "image/jpeg" | "image/webp" => 8 << 20,
        "video/mp4" => 64 << 20,
        x => bail!("Unsupported media {x}"),
    })
}

pub struct Package {
    pub manifest: Value,
    pub files: BTreeMap<String, Vec<u8>>,
    pub source: Value,
}
impl Package {
    pub fn budget(&self) -> u64 {
        if self.manifest["sdkVersion"] == 3 {
            MODERN
        } else {
            LEGACY
        }
    }
    fn load(mut get: impl FnMut(&str, u64) -> Result<Vec<u8>>, rules: bool) -> Result<Self> {
        let mut files = BTreeMap::new();
        let manifest = get("plugin.json", 16384)?;
        let raw = text(&manifest)?.to_owned();
        let m: Value = crate::parse(raw.as_bytes())?;
        ensure!(
            m["id"] != "rolithax.paper",
            "Reserved built-in plugin ID: rolithax.paper"
        );
        ensure!(
            !(m["sdkVersion"] == 1 && manifest.len() > 8192),
            "SDK 1 manifest exceeds 8192 bytes"
        );
        let mut source = json!({"manifest":raw,"lua":"","rules":""});
        files.insert("plugin.json".into(), manifest);
        let lua = m["engine"] == "lua";
        for (key, name) in [
            ("ui", "ui.xml"),
            ("lua", "business.lua"),
            ("rules", "rules.yaml"),
        ] {
            if key == "lua" && !lua || key == "rules" && lua && !rules {
                continue;
            }
            let bytes = get(name, limit(name).unwrap())?;
            let content = text(&bytes)?;
            ensure!(
                !(key == "rules" && lua && !content.trim().is_empty()),
                "Lua package contains YAML rules"
            );
            source[key] = content.into();
            files.insert(name.into(), bytes);
        }
        let mut total: u64 = files.values().map(|v| v.len() as u64).sum();
        if m["sdkVersion"] == 3 {
            let assets = array(&m, "assets")?;
            ensure!((1..=64).contains(&assets.len()), "Invalid asset count");
            let mut paths = BTreeSet::new();
            let mut ids = BTreeSet::new();
            for a in assets {
                let n = hash_meta(a, media_limit(a)?)?;
                total += n;
                ensure!(
                    n > 0
                        && total <= MODERN
                        && ids.insert(field(a, "id")?)
                        && (a.get("url").is_some() ^ a.get("path").is_some()),
                    "Invalid asset or package budget"
                );
                if let Some(key) = a["path"].as_str() {
                    safe(key)?;
                    ensure!(
                        key.starts_with("assets/") && paths.insert(key.to_lowercase()),
                        "Invalid asset path"
                    );
                    let bytes = get(key, n)?;
                    verified(a, &bytes)?;
                    media(a, &bytes)?;
                    files.insert(key.into(), bytes);
                } else {
                    crate::catalog::url(field(a, "url")?)?;
                }
            }
        }
        let pack = Self {
            manifest: m,
            files,
            source,
        };
        ensure!(total <= pack.budget(), "Package exceeds budget");
        Ok(pack)
    }
    pub fn open(p: &Path) -> Result<Self> {
        if p.is_dir() {
            return Self::load(
                |name, n| file(&inside(p, name)?, n),
                p.join("rules.yaml").try_exists()?,
            );
        }
        let handle = fs::File::open(p)?;
        let len = handle.metadata()?.len();
        ensure!(len <= MODERN, "ZIP too large");
        let mut archive = ZipArchive::new(handle)?;
        ensure!(archive.len() <= 68, "Too many ZIP entries");
        let mut names = BTreeSet::new();
        let mut actual = BTreeSet::new();
        for i in 0..archive.len() {
            let e = archive.by_index(i)?;
            let name = e.name();
            safe(name)?;
            let kind = e.unix_mode().unwrap_or(0) & 0o170000;
            ensure!(
                !e.is_dir() && (kind == 0 || kind == 0o100000) && names.insert(name.to_lowercase()),
                "Unexpected ZIP entry {name}"
            );
            actual.insert(name.to_string());
        }
        let pack = Self::load(
            |name, n| {
                let e = archive.by_name(name)?;
                let size = e.size();
                ensure!(size <= n, "Oversized {name}");
                let data = read(e, n)?;
                ensure!(data.len() as u64 == size, "Invalid ZIP length");
                Ok(data)
            },
            actual.contains("rules.yaml"),
        )?;
        ensure!(
            len <= pack.budget() && actual.iter().eq(pack.files.keys()),
            "Unexpected ZIP contents"
        );
        Ok(pack)
    }
    pub fn check_output(&self, source: &Path, output: &Path) -> Result<()> {
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        if !output.try_exists()? {
            return Ok(());
        }
        let target = output.canonicalize()?;
        let root = source.canonicalize()?;
        ensure!(target != root, "Output would overwrite the input package");
        if let Ok(path) = target.strip_prefix(&root) {
            let protected = path.starts_with("fixtures")
                || path.starts_with("assets")
                || self.files.keys().any(|name| path == Path::new(name));
            ensure!(
                !protected,
                "Output would overwrite a project input: {}",
                path.display()
            );
        }
        Ok(())
    }

    pub fn zip(&self) -> Result<Vec<u8>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in &self.files {
            let method = if name.starts_with("assets/") {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let opts = FileOptions::default()
                .last_modified_time(zip::DateTime::default())
                .compression_method(method)
                .unix_permissions(0o644);
            writer.start_file(name, opts)?;
            writer.write_all(data)?;
        }
        let bytes = writer.finish()?.into_inner();
        ensure!(bytes.len() as u64 <= self.budget(), "ZIP exceeds limit");
        Ok(bytes)
    }
}
pub fn init(p: &Path, id: &str, engine: &str, sdk: u8) -> Result<Value> {
    static TEMPLATES: include_dir::Dir<'_> =
        include_dir::include_dir!("$CARGO_MANIFEST_DIR/templates");
    ensure!(
        crate::catalog::valid_id(id) && id != "rolithax.paper",
        "Invalid namespaced id"
    );
    ensure!(
        !p.exists() || p.read_dir()?.next().is_none(),
        "init requires an empty directory"
    );
    let prefix = if sdk == 3 {
        format!("sdk3/{engine}")
    } else {
        engine.into()
    };
    let dir = TEMPLATES
        .get_dir(&prefix)
        .ok_or_else(|| anyhow!("Unknown template"))?;
    fn copy(dir: &include_dir::Dir, base: &Path, p: &Path) -> Result<()> {
        for f in dir.files() {
            let out = p.join(f.path().strip_prefix(base)?);
            atomic(&out, f.contents())?;
        }
        for sub in dir.dirs() {
            copy(sub, base, p)?;
        }
        Ok(())
    }
    copy(dir, Path::new(&prefix), p)?;
    let out = p.join("plugin.json");
    let mut m = crate::parse(&file(&out, 16384)?)?;
    m["id"] = id.into();
    let mut data = serde_json::to_vec_pretty(&m)?;
    data.push(b'\n');
    atomic(&out, &data)?;
    Ok(json!({"directory":p,"engine":engine,"id":id,"sdkVersion":sdk}))
}
