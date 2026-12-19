use crate::{engine::Engine, package::*, parse};
use anyhow::{bail, ensure, Context, Result};
use regex::Regex;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    net::ToSocketAddrs,
    ops::Range,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};
use url::Url;

pub fn valid_id(id: &str) -> bool {
    id.len() <= 96
        && id.contains('.')
        && id.split('.').all(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.as_bytes()[0].is_ascii_lowercase()
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}
pub fn valid_version(version: &str) -> bool {
    static VERSION: OnceLock<Regex> = OnceLock::new();
    VERSION
        .get_or_init(|| {
            Regex::new(r"^(?:0|[1-9][0-9]{0,8})(?:\.(?:0|[1-9][0-9]{0,8})){2}$").unwrap()
        })
        .is_match(version)
}
pub fn url(s: &str) -> Result<Url> {
    ensure!(
        s.len() <= 2048
            && !s
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || c == '\\'),
        "Invalid URL"
    );
    let u = Url::parse(s)?;
    ensure!(
        u.scheme() == "https"
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none(),
        "Expected HTTPS URL without credentials or fragment"
    );
    Ok(u)
}
fn detail(v: &Value, plugin: bool) -> Result<()> {
    for key in ["name", "description", "homepage"]
        .into_iter()
        .chain(plugin.then_some("license"))
    {
        let s = field(v, key)?;
        ensure!(!s.trim().is_empty() && s.len() <= 512, "Invalid {key}");
    }
    url(field(v, "homepage")?)?;
    let authors = array(v, "authors")?;
    ensure!(
        (1..=16).contains(&authors.len())
            && authors.iter().all(|a| a
                .as_str()
                .is_some_and(|s| !s.trim().is_empty() && s.len() <= 128)),
        "Invalid authors"
    );
    let icon = &v["icon"];
    ensure!(
        field(icon, "mediaType")?.starts_with("image/") && hash_meta(icon, media_limit(icon)?)? > 0,
        "Invalid catalog icon"
    );
    ensure!(
        icon.get("url").is_some() ^ icon.get("path").is_some(),
        "Invalid icon source"
    );
    if icon.get("url").is_some() {
        url(field(icon, "url")?)?;
    } else {
        safe(field(icon, "path")?)?;
    }
    Ok(())
}
fn readme_path(v: &Value) -> Result<()> {
    if let Some(value) = v.get("readme") {
        let path = value.as_str().context("Expected string readme")?;
        safe(path)?;
    }
    Ok(())
}
struct Catalog {
    value: Value,
    span: Range<usize>,
    fence: &'static str,
}

fn catalogs(s: &str, prefer_current: bool) -> Result<Vec<Catalog>> {
    static FENCE: OnceLock<Regex> = OnceLock::new();
    let re = FENCE.get_or_init(|| {
        Regex::new(r"(?ms)^```rolithax-schema-repository(-v2)?[ \t]*\r?\n(.*?)^```[ \t]*\r?$")
            .unwrap()
    });
    let mut found = [None, None];
    for c in re.captures_iter(s) {
        let i = usize::from(c.get(1).is_some());
        ensure!(found[i].is_none(), "Duplicate repository fence");
        found[i] = Some((c.get(2).unwrap(), c.get(0).unwrap().range()));
    }
    ensure!(found.iter().any(Option::is_some), "Missing catalog fence");
    if prefer_current && found[1].is_some() {
        found[0] = None;
    }
    found
        .into_iter()
        .enumerate()
        .filter_map(|(index, block)| {
            block.map(|(body, span)| read_catalog(body.as_str(), span, index == 1))
        })
        .collect()
}

fn read_catalog(body: &str, span: Range<usize>, modern: bool) -> Result<Catalog> {
    let v = parse(body.as_bytes())?;
    readme_path(&v)?;
    let release_name = field(&v, "name")?;
    ensure!(
        v["schemaVersion"] == if modern { 2 } else { 1 }
            && valid_id(field(&v, "id")?)
            && !release_name.trim().is_empty()
            && release_name.len() <= 512,
        "Invalid catalog identity"
    );
    if modern {
        detail(&v, false)?;
    }
    let items = array(&v, "plugins")?;
    ensure!(items.len() <= 256, "Too many plugins");
    let mut ids = BTreeSet::new();
    for p in items {
        readme_path(p)?;
        let id = field(p, "id")?;
        ensure!(
            ids.insert(id) && valid_id(id),
            "Duplicate or invalid plugin id"
        );
        let ver = field(p, "version")?;
        ensure!(valid_version(ver), "Invalid version");
        let name = field(p, "name")?;
        let description = field(p, "description")?;
        ensure!(
            !name.trim().is_empty()
                && name.len() <= 512
                && !description.trim().is_empty()
                && description.len() <= 512,
            "Invalid plugin metadata"
        );
        let sdk = if modern {
            detail(p, true)?;
            p["sdkVersion"].as_u64().context("Missing sdkVersion")?
        } else {
            2
        };
        ensure!((1..=3).contains(&sdk), "Unknown sdkVersion");
        let budget = if sdk == 3 { MODERN } else { LEGACY };
        let engine = field(p, "engine")?;
        ensure!(
            !(sdk == 1 && engine != "yaml"),
            "SDK 1 supports the YAML engine only"
        );
        let src = &p["source"];
        match (field(src, "type")?, engine) {
            ("files", "yaml") => {
                safe(field(src, "path")?)?;
                let files = array(src, "files")?;
                ensure!(files.len() <= 67, "Too many files");
                let mut names = BTreeSet::new();
                let mut total = 0;
                for entry in files {
                    let path = field(entry, "path")?;
                    safe(path)?;
                    ensure!(
                        names.insert(path.to_lowercase())
                            && (matches!(path, "plugin.json" | "ui.xml" | "rules.yaml")
                                || (sdk == 3 && path.starts_with("assets/"))),
                        "Invalid catalog path"
                    );
                    total += hash_meta(entry, limit(path).unwrap_or(64 << 20))?;
                }
                ensure!(
                    total <= budget
                        && ["plugin.json", "ui.xml", "rules.yaml"]
                            .iter()
                            .all(|&s| names.contains(s)),
                    "Invalid catalog files"
                );
            }
            ("package", "yaml" | "lua") => {
                url(field(src, "url")?)?;
                hash_meta(src, budget)?;
                ensure!(
                    src["size"].as_u64().is_some_and(|n| n > 0),
                    "Invalid package size"
                );
            }
            _ => bail!("Unsupported source/engine combination"),
        }
    }
    Ok(Catalog {
        value: v,
        span,
        fence: if modern {
            "rolithax-schema-repository-v2"
        } else {
            "rolithax-schema-repository"
        },
    })
}

fn identity(item: &Value, v: &Value) -> Result<()> {
    for key in [
        "id",
        "version",
        "engine",
        "sdkVersion",
        "name",
        "description",
        "authors",
        "license",
        "homepage",
    ] {
        if item["sdkVersion"] != 3
            && matches!(
                key,
                "name" | "description" | "authors" | "license" | "homepage"
            )
        {
            continue;
        }
        if let Some(expected) = item.get(key) {
            ensure!(
                v.get(key) == Some(expected),
                "Catalog {key} differs from package"
            );
        }
    }
    if item["sdkVersion"] == 3 {
        let icon = array(v, "assets")?
            .iter()
            .find(|a| a["id"] == v["icon"])
            .context("Icon missing")?;
        for key in ["size", "mediaType", "sha256"] {
            ensure!(icon[key] == item["icon"][key], "Catalog icon mismatch");
        }
    }
    Ok(())
}
fn update_icon(root: &Path, item: &mut Value) -> Result<()> {
    let icon = &mut item["icon"];
    if let Some(path) = icon["path"].as_str() {
        let bytes = file(&inside(root, path)?, media_limit(icon)?)?;
        media(icon, &bytes)?;
        icon["sha256"] = checksum(&bytes).into();
        icon["size"] = bytes.len().into();
    }
    Ok(())
}
pub fn index(root: &Path, check: bool, e: &mut Engine) -> Result<Value> {
    let path = inside(root, "README.md")?;
    let bytes = file(&path, README)?;
    let text = text(&bytes)?;
    let mut catalogs = catalogs(text, false)?;
    for catalog in &mut catalogs {
        let before = check.then(|| catalog.value.clone());
        refresh_index(root, &mut catalog.value, e).with_context(|| catalog.fence)?;
        if let Some(before) = before {
            ensure!(
                catalog.value == before,
                "Outdated source index ({})",
                catalog.fence
            );
        }
    }
    if !check {
        let mut out = text.to_string();
        let mut replacements: Vec<_> = catalogs.iter().collect();
        replacements.sort_by_key(|c| std::cmp::Reverse(c.span.start));
        for catalog in replacements {
            let inner = serde_json::to_string_pretty(&catalog.value)?;
            let block = format!("```{}\n{inner}\n```", catalog.fence);
            out.replace_range(catalog.span.clone(), &block);
        }
        ensure!(out.len() as u64 <= README, "README exceeds limit");
        atomic(&path, out.as_bytes())?;
    }
    Ok(catalogs.pop().context("Missing catalog fence")?.value)
}

fn refresh_index(root: &Path, v: &mut Value, e: &mut Engine) -> Result<()> {
    let modern = v["schemaVersion"] == 2;
    if modern {
        update_icon(root, v)?;
    }
    for p in v["plugins"].as_array_mut().unwrap() {
        if modern {
            update_icon(root, p)?;
        }
        if p["source"]["type"] != "files" {
            continue;
        }
        let dir = inside(root, field(&p["source"], "path")?)?;
        let label = || format!("Plugin {} ({})", p["id"], dir.display());
        let package = Package::open(&dir).with_context(label)?;
        let metadata = e.inspect(&package).with_context(label)?;
        identity(p, &metadata).with_context(label)?;
        p["source"]["files"] = package
            .files
            .iter()
            .map(|(path, bytes)| json!({"path":path,"size":bytes.len(),"sha256":checksum(bytes)}))
            .collect();
    }
    Ok(())
}
struct Web(ureq::Agent);
impl Web {
    fn get(&self, mut u: Url, max: u64) -> Result<Vec<u8>> {
        for _ in 0..=5 {
            let response = self
                .0
                .get(u.as_str())
                .set("User-Agent", "Rolithax-Schema-SDK/0.1.0")
                .call()?;
            if (300..400).contains(&response.status()) {
                let next = u.join(
                    response
                        .header("Location")
                        .context("Redirect without Location")?,
                )?;
                u = url(next.as_str())?;
                continue;
            }
            ensure!(response.status() == 200, "Unexpected HTTP status");
            return read(response.into_reader(), max);
        }
        bail!("Too many redirects")
    }
    fn blob(&self, u: Url, entry: &Value) -> Result<Vec<u8>> {
        let bytes = self.get(u, entry["size"].as_u64().context("Invalid size")?)?;
        verified(entry, &bytes)?;
        Ok(bytes)
    }
    fn readme(&self, s: &str) -> Result<Url> {
        let u = url(s)?;
        ensure!(u.query().is_none(), "Unexpected query");
        let parts: Vec<_> = u
            .path()
            .trim_matches('/')
            .trim_end_matches(".git")
            .split('/')
            .collect();
        let host = u.host_str().unwrap();
        let sha = |s: &str| {
            s.len() == 40
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if host == "github.com" || host == "gitlab.com" {
            ensure!(
                parts.len() >= 2
                    && (host != "github.com" || parts.len() == 2)
                    && parts.iter().all(|p| !p.is_empty()
                        && !matches!(*p, "." | ".." | "-")
                        && p.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))),
                "Invalid repository path"
            );
            let project = parts.join("/");
            let (commit, base) = if host == "github.com" {
                let endpoint = url(&format!(
                    "https://api.github.com/repos/{project}/commits/HEAD"
                ))?;
                let commit = match self.get(endpoint, 1 << 20) {
                    Ok(b) => field(&parse(&b)?, "sha")?.to_owned(),
                    Err(err)
                        if matches!(
                            err.downcast_ref::<ureq::Error>(),
                            Some(ureq::Error::Status(403 | 429, _))
                        ) =>
                    {
                        let feed = self.get(
                            url(&format!("https://github.com/{project}/commits/HEAD.atom"))?,
                            README,
                        )?;
                        let re = Regex::new(
                            r"<id>\s*tag:github\.com,2008:Grit::Commit/([a-f0-9]{40})\s*</id>",
                        )?;
                        re.captures(text(&feed)?).context("Missing HEAD commit")?[1].to_owned()
                    }
                    Err(err) => return Err(err),
                };
                (
                    commit,
                    format!("https://raw.githubusercontent.com/{project}"),
                )
            } else {
                let endpoint = url(&format!(
                    "https://gitlab.com/api/v4/projects/{}/repository/commits?per_page=1",
                    project.replace('/', "%2F")
                ))?;
                let v = parse(&self.get(endpoint, README)?)?;
                (
                    field(&v[0], "id")?.to_owned(),
                    format!("https://gitlab.com/{project}/-/raw"),
                )
            };
            ensure!(sha(&commit), "Invalid pinned commit");
            return url(&format!("{base}/{commit}/README.md"));
        }
        ensure!(
            parts
                .last()
                .is_some_and(|f| f.eq_ignore_ascii_case("README.md")),
            "Expected repository or README.md"
        );
        if host == "raw.githubusercontent.com" {
            ensure!(
                parts.len() >= 4 && sha(parts[2]),
                "Pin GitHub raw URL to a commit"
            );
        }
        Ok(u)
    }
}
fn relative(base: &Url, path: &str) -> Result<Url> {
    safe(path)?;
    let mut u = base.clone();
    {
        let mut parts = u
            .path_segments_mut()
            .map_err(|_| anyhow::anyhow!("Invalid base URL"))?;
        parts.pop();
        for p in path.split('/') {
            parts.push(p);
        }
    }
    Ok(u)
}
pub fn fetch(
    s: &str,
    id: &str,
    out: &Path,
    cache: Option<PathBuf>,
    e: &mut Engine,
) -> Result<Value> {
    let web = Web(ureq::AgentBuilder::new()
        .try_proxy_from_env(true)
        .redirects(0)
        .timeout(Duration::from_secs(30))
        // Prefer IPv4 when a dual-stack host has an unreachable IPv6 path;
        // ureq tries resolved addresses sequentially with a shared timeout.
        .resolver(|addr: &str| {
            let mut addresses: Vec<_> = addr.to_socket_addrs()?.collect();
            addresses.sort_by_key(|address| address.is_ipv6());
            Ok(addresses)
        })
        .build());
    let readme = web.readme(s)?;
    let v = catalogs(text(&web.get(readme.clone(), README)?)?, true)?
        .pop()
        .context("Missing catalog fence")?
        .value;
    let item = array(&v, "plugins")?
        .iter()
        .find(|p| p["id"] == id)
        .context("Unknown plugin id")?;
    let src = &item["source"];
    let stage = tempfile::tempdir()?;
    let (p, data) = if src["type"] == "files" {
        let dir = field(src, "path")?;
        let entries = array(src, "files")?;
        for entry in entries {
            let name = field(entry, "path")?;
            let bytes = web.blob(relative(&readme, &format!("{dir}/{name}"))?, entry)?;
            atomic(&stage.path().join(name), &bytes)?;
        }
        let p = Package::open(stage.path())?;
        ensure!(p.files.len() == entries.len(), "Extra source files");
        let bytes = p.zip()?;
        (p, bytes)
    } else {
        let bytes = web.blob(url(field(src, "url")?)?, src)?;
        let path = stage.path().join("package.zip");
        fs::write(&path, &bytes)?;
        (Package::open(&path)?, bytes)
    };
    identity(item, &e.inspect(&p)?)?;
    let mut result = json!({"file":out,"repositoryReadme":readme.as_str(),"size":data.len(),"sha256":checksum(&data)});
    if let Some(assets) = p.manifest["assets"].as_array() {
        let cache = cache.unwrap_or_else(|| {
            let mut name = out.as_os_str().to_owned();
            name.push(".assets");
            PathBuf::from(name)
        });
        let mut staged = Vec::new();
        let mut total = data.len() as u64;
        for a in assets.iter().filter(|a| a.get("url").is_some()) {
            total += a["size"].as_u64().unwrap();
            ensure!(total <= MODERN, "ZIP plus media exceeds budget");
            let blob = web.blob(url(field(a, "url")?)?, a)?;
            media(a, &blob)?;
            let key = field(a, "sha256")?;
            let path = stage.path().join(key);
            fs::write(&path, &blob)?;
            staged.push((key, path));
        }
        for (key, path) in staged {
            atomic(&cache.join(key), &fs::read(path)?)?;
            result["assetCache"] = json!(cache);
        }
    }
    atomic(out, &data)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespaced_ids_and_versions_match_native_limits() {
        assert!(valid_id("example.panel"));
        assert!(valid_id(&format!("{}.{}", "a".repeat(64), "b".repeat(31))));
        assert!(!valid_id(&format!("{}.{}", "a".repeat(64), "b".repeat(32))));
        assert!(!valid_id("single"));
        assert!(!valid_id("Upper.panel"));
        assert!(valid_version("0.0.0"));
        assert!(valid_version("1.2.3"));
        assert!(valid_version("999999999.0.0"));
        assert!(!valid_version("0000000001.0.0"));
        assert!(!valid_version("1000000000.0.0"));
        assert!(!valid_version("1.0.0.0"));
        assert!(!valid_version("1.0"));
    }

    fn modern_package(size: u64, sdk: u64, engine: &str) -> Value {
        let sha = "0".repeat(64);
        json!({
            "schemaVersion": 2,
            "id": "example.catalog",
            "name": "Example",
            "description": "Example catalog",
            "homepage": "https://example.org",
            "authors": ["Example"],
            "icon": {"mediaType": "image/png", "size": 1, "sha256": sha, "url": "https://example.org/icon.png"},
            "plugins": [{
                "id": "example.panel",
                "version": "1.0.0",
                "sdkVersion": sdk,
                "engine": engine,
                "name": "Panel",
                "description": "Example panel",
                "license": "MIT",
                "homepage": "https://example.org",
                "authors": ["Example"],
                "icon": {"mediaType": "image/png", "size": 1, "sha256": "0".repeat(64), "url": "https://example.org/icon.png"},
                "source": {"type": "package", "url": "https://example.org/panel.zip", "size": size, "sha256": "0".repeat(64)}
            }]
        })
    }

    #[test]
    fn catalog_enforces_package_minimum_and_sdk1_yaml_only() {
        let body = modern_package(0, 2, "yaml").to_string();
        assert!(read_catalog(&body, 0..body.len(), true).is_err());
        let body = modern_package(1, 2, "yaml").to_string();
        assert!(read_catalog(&body, 0..body.len(), true).is_ok());
        let body = modern_package(1, 1, "lua").to_string();
        assert!(read_catalog(&body, 0..body.len(), true).is_err());
    }
}
