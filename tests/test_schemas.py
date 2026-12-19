import json
from pathlib import Path
import unittest

try:
    from jsonschema import Draft202012Validator
except ImportError:  # pragma: no cover - exercised when dev deps are absent
    Draft202012Validator = None

ROOT = Path(__file__).resolve().parents[1]
PLUGIN_SCHEMA = json.loads((ROOT / "spec/plugin.schema.json").read_text(encoding="utf-8"))
REPOSITORY_SCHEMA = json.loads((ROOT / "spec/repository.schema.json").read_text(encoding="utf-8"))


def valid(validator, document):
    return not list(validator.iter_errors(document))


def sdk3_manifest(**overrides):
    manifest = {
        "id": "example.panel",
        "version": "1.0.0",
        "sdkVersion": 3,
        "server": "paper",
        "engine": "yaml",
        "name": "Panel",
        "description": "Example",
        "authors": ["Example"],
        "license": "MIT",
        "homepage": "https://example.org",
        "icon": "icon",
        "assets": [{
            "id": "icon", "mediaType": "image/png", "size": 1,
            "sha256": "0" * 64, "path": "assets/icon.png",
        }],
    }
    manifest.update(overrides)
    return manifest


def v1_catalog(**overrides):
    catalog = {
        "schemaVersion": 1, "id": "example.source", "name": "Example",
        "plugins": [{
            "id": "example.panel", "version": "1.0.0", "name": "Panel", "description": "Example",
            "engine": "yaml", "source": {
                "type": "files", "path": "panel",
                "files": [
                    {"path": name, "sha256": "0" * 64, "size": 0}
                    for name in ("plugin.json", "rules.yaml", "ui.xml")
                ],
            },
        }],
    }
    catalog.update(overrides)
    return catalog


def v2_catalog(sdk_version=3, source=None, **overrides):
    icon = {"path": "icon.png", "mediaType": "image/png", "size": 1, "sha256": "0" * 64}
    manifest_meta = {
        "id": "example.panel", "version": "1.0.0", "sdkVersion": sdk_version,
        "engine": "yaml", "name": "Panel", "description": "Example",
        "license": "MIT", "homepage": "https://example.org", "authors": ["Example"], "icon": icon,
    }
    if sdk_version == 3:
        manifest_meta["assets"] = [{
            "id": "icon", "mediaType": "image/png", "size": 1,
            "sha256": "0" * 64, "path": "assets/icon.png",
        }]
    if source is None:
        files = [
            {"path": name, "sha256": "0" * 64, "size": 0}
            for name in ("plugin.json", "rules.yaml", "ui.xml")
        ]
        if sdk_version == 3:
            files.append({"path": "assets/icon.png", "sha256": "0" * 64, "size": 1})
        source = {"type": "files", "path": "panel", "files": files}
    manifest_meta["source"] = source
    catalog = {
        "schemaVersion": 2, "id": "example.source", "name": "Modern", "description": "Example",
        "homepage": "https://example.org", "authors": ["Example"], "icon": icon,
        "plugins": [manifest_meta],
    }
    catalog.update(overrides)
    return catalog


@unittest.skipUnless(Draft202012Validator, "install requirements-dev.txt to validate JSON Schemas")
class SchemaTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        Draft202012Validator.check_schema(PLUGIN_SCHEMA)
        Draft202012Validator.check_schema(REPOSITORY_SCHEMA)
        cls.plugins = Draft202012Validator(PLUGIN_SCHEMA)
        cls.repos = Draft202012Validator(REPOSITORY_SCHEMA)

    def test_all_templates_validate_plugin_schema(self):
        manifests = sorted((ROOT / "templates").rglob("plugin.json"))
        self.assertGreaterEqual(len(manifests), 4)
        for path in manifests:
            with self.subTest(path=path.relative_to(ROOT)):
                self.assertTrue(valid(self.plugins, json.loads(path.read_text(encoding="utf-8"))))

    def test_plugin_schema_matches_native_restrictions(self):
        cases = [
            ({"sdkVersion": 1}, False, {"engine": "yaml"}),
            ({"sdkVersion": 1}, True, {}),
            ({"sdkVersion": 3, "homepage": "https://example.org/" + "x" * 520}, False, {}),
            ({"sdkVersion": 3, "assets": [{
                "id": "icon", "mediaType": "image/png", "size": 9 * 1024 * 1024,
                "sha256": "0" * 64, "path": "assets/icon.png"}]}, False, {}),
            ({"sdkVersion": 3, "assets": [{
                "id": "icon", "mediaType": "video/mp4", "size": 9 * 1024 * 1024,
                "sha256": "0" * 64, "path": "assets/icon.png"}]}, True, {}),
            ({"sdkVersion": 2, "name": "", "description": ""}, True, {"engine": "yaml"}),
            ({"sdkVersion": 2, "authors": ["Example"]}, False, {"engine": "yaml"}),
        ]
        for overrides, expected, extra in cases:
            if overrides.get("sdkVersion") == 1:
                manifest = {"id": "example.panel", "version": "1.0.0", "sdkVersion": 1, "server": "paper", **extra}
            else:
                manifest = sdk3_manifest(**overrides) if overrides.get("sdkVersion", 3) == 3 else {
                    "id": "example.panel", "version": "1.0.0", "server": "paper", **overrides, **extra,
                }
            with self.subTest(overrides=overrides):
                self.assertEqual(valid(self.plugins, manifest), expected)

    def test_repository_schema_v1_v2_and_negative_cases(self):
        for document in (v1_catalog(), v2_catalog(3), v2_catalog(2), v2_catalog(1)):
            with self.subTest(sdk=document["plugins"][0].get("sdkVersion")):
                self.assertTrue(valid(self.repos, document), list(self.repos.iter_errors(document))[:2])

        missing_file = v1_catalog()
        missing_file["plugins"][0]["source"]["files"].pop()
        self.assertFalse(valid(self.repos, missing_file))

        legacy_big = v2_catalog(2, source={
            "type": "package", "url": "https://example.org/p.zip", "size": 600000, "sha256": "0" * 64,
        })
        self.assertFalse(valid(self.repos, legacy_big))
        modern_big = v2_catalog(3, source={
            "type": "package", "url": "https://example.org/p.zip", "size": 1 << 20, "sha256": "0" * 64,
        })
        self.assertTrue(valid(self.repos, modern_big), list(self.repos.iter_errors(modern_big))[:2])

        bad_id = v1_catalog()
        bad_id["plugins"][0]["id"] = "a" * 64 + "." + "b" * 32
        self.assertFalse(valid(self.repos, bad_id))

        sdk1_lua = v2_catalog(1)
        sdk1_lua["plugins"][0]["engine"] = "lua"
        sdk1_lua["plugins"][0]["source"] = {
            "type": "package", "url": "https://example.org/p.zip", "size": 1, "sha256": "0" * 64,
        }
        # SDK1-only YAML and other semantic combinations are enforced by the CLI,
        # not by this structural schema (documented in spec/plugin.schema.json).
        self.assertTrue(valid(self.repos, sdk1_lua))


if __name__ == "__main__":
    unittest.main()
