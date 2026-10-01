"""Executable acceptance for the explicit offline Stardust cutover tool."""
import copy
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import yaml

spec = importlib.util.spec_from_file_location("stardust_migration", Path(__file__).with_name("migrate-stardust-conversations.py"))
migration = importlib.util.module_from_spec(spec)
spec.loader.exec_module(migration)


def fixture():
    return {"version": 1, "sessions": {"roleplay.default": {
        "id": "roleplay.default", "mode": "roleplay", "director": {"allowUserActions": False},
        "scene": {"revision": 4, "location": "旧图书馆", "heldObjects": {"elaina": ["钥匙"]}},
        "activeCharacterId": "card.stable", "activeBranchId": "branch.stable",
        "branches": [
            {"id": "main", "parentBranchId": None, "forkTurnId": None, "selectedAlternativeIds": ["alt.first"], "createdAt": "yesterday"},
            {"id": "branch.stable", "parentBranchId": "main", "forkTurnId": "turn.first", "selectedAlternativeIds": ["alt.second"], "createdAt": "today"}],
        "alternatives": [
            {"id": "alt.first", "turnId": "turn.first", "userInput": "继续", "beats": [{"schemaId": "elaina.rp-beat.v1", "speechZh": "原文"}], "sceneBefore": {"revision": 3}, "sceneDeltas": [{"location": "旧图书馆"}], "selected": False, "createdAt": "yesterday"},
            {"id": "alt.second", "turnId": "turn.first", "userInput": "另一分支", "beats": [{"schemaId": "elaina.rp-beat.v1", "speechZh": "分支文本"}], "sceneBefore": {"revision": 3}, "sceneDeltas": [{"location": "花园"}], "selected": True, "createdAt": "today"}],
        "importedCards": [{"id": "card.stable", "name": "魔女", "reviewed": True,
            "quarantinedFields": ["system_prompt"], "styleExamples": [{"id": "example.stable", "reviewed": True, "user": "问题", "character": "回答"}],
            "worldBook": [{"key": "图书馆", "content": "未经执行的设定文本", "priority": 80, "enabled": True}]}],
        "lastPromptTrace": {"sessionId": "roleplay.default", "turnId": "turn.first", "assemblyHash": "historical-hash", "entries": [{"source": "card.stable", "trust": "reviewed-untrusted", "included": True}]},
        "updatedAt": "2026-09-30T00:00:00Z"}}}


class StardustMigrationTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)
        self.source = self.root / "Data/Runtime/rp_sessions.json"
        self.target = self.root / "Data/Runtime/Stardust/conversations.json"
        self.settings = self.root / "Config/setting.yaml"
        self.source.parent.mkdir(parents=True)
        self.settings.parent.mkdir(parents=True)
        self.source.write_text(json.dumps(fixture(), ensure_ascii=False), encoding="utf-8")
        self.settings.write_text(yaml.safe_dump({
            "runtime": {"models": {"reason_primary": {"provider": "before", "model": "captured"}, "reason_backup": {"provider": "backup", "model": "captured-backup"}}, "providers": {"before": {"api_key": "${SECRET_ENV}"}}},
            "companion": {"session_id": "default"}, "roleplay": {"maxBeats": 8, "voiceEnabled": False}, "lumos": {"proactive_enabled": True}}, sort_keys=False), encoding="utf-8")

    def tearDown(self):
        self.temporary.cleanup()

    def test_preserves_content_branches_review_and_trace_across_restart(self):
        original = json.loads(self.source.read_text())
        original_settings = self.settings.read_bytes()
        report = migration.migrate(self.root, apply=True)
        self.assertFalse(self.source.exists())
        expected, mapping = migration.convert_catalog(original)
        restored = json.loads(self.target.read_text())
        self.assertEqual(restored, expected)
        self.assertEqual(mapping, {"roleplay.default": "stardust.default"})
        session = restored["sessions"]["stardust.default"]
        self.assertEqual(session["lastPromptTrace"]["assemblyHash"], "historical-hash")
        self.assertTrue(session["importedCards"][0]["reviewed"])
        self.assertEqual(session["branches"][1]["selectedAlternativeIds"], ["alt.second"])
        settings = yaml.safe_load(self.settings.read_bytes())
        self.assertNotIn("roleplay", settings)
        self.assertEqual(settings["stardust"]["modelPrimary"]["model"], "captured")
        self.assertEqual(settings["runtime"]["providers"]["before"]["api_key"], "${SECRET_ENV}")
        backup = self.root / report["backup"]
        self.assertEqual((backup / "setting.yaml").read_bytes(), original_settings)
        self.assertEqual(json.loads((backup / "rp_sessions.json").read_text()), original)
        before = self.target.read_bytes()
        again = migration.migrate(self.root, apply=True)
        self.assertEqual(again["result"], "already_migrated")
        self.assertEqual(self.target.read_bytes(), before)

    def test_partial_config_write_failure_is_resumable_without_data_loss(self):
        writer = migration.atomic_write
        original = self.source.read_bytes()
        def fail_settings(path, raw):
            if path == self.settings:
                raise OSError("simulated settings replacement failure")
            return writer(path, raw)
        with patch.object(migration, "atomic_write", side_effect=fail_settings):
            with self.assertRaises(OSError):
                migration.migrate(self.root, apply=True)
        self.assertEqual(self.source.read_bytes(), original)
        self.assertTrue(self.target.exists())
        migration.migrate(self.root, apply=True)
        self.assertFalse(self.source.exists())
        self.assertEqual(len(json.loads(self.target.read_text())["sessions"]), 1)

    def test_conflicting_destination_and_mapped_ids_preserve_originals(self):
        converted, _ = migration.convert_catalog(fixture())
        converted["sessions"]["stardust.default"]["scene"]["location"] = "new content"
        self.target.parent.mkdir(parents=True)
        self.target.write_text(json.dumps(converted))
        source_before = self.source.read_bytes()
        target_before = self.target.read_bytes()
        with self.assertRaises(migration.MigrationError):
            migration.migrate(self.root, apply=True)
        self.assertEqual(self.source.read_bytes(), source_before)
        self.assertEqual(self.target.read_bytes(), target_before)
        collision = fixture()
        collision["sessions"]["stardust.default"] = copy.deepcopy(collision["sessions"]["roleplay.default"])
        collision["sessions"]["stardust.default"]["id"] = "stardust.default"
        with self.assertRaises(migration.MigrationError):
            migration.convert_catalog(collision)

    def test_check_is_read_only_and_invalid_branch_or_oversize_refuses(self):
        before = self.source.read_bytes(), self.settings.read_bytes()
        report = migration.migrate(self.root)
        self.assertEqual(report["sessions"], 1)
        self.assertFalse(self.target.exists())
        self.assertEqual((self.source.read_bytes(), self.settings.read_bytes()), before)
        invalid = fixture()
        invalid["sessions"]["roleplay.default"]["branches"][1]["selectedAlternativeIds"] = ["missing"]
        with self.assertRaises(migration.MigrationError):
            migration.convert_catalog(invalid)
        self.source.write_bytes(b" " * (migration.MAX_BYTES + 1))
        with self.assertRaises(migration.MigrationError):
            migration.migrate(self.root, apply=True)
        self.assertFalse(self.target.exists())

    def test_unknown_fields_invalid_types_and_unreviewed_flags_preserve_originals(self):
        cases = []
        unknown = fixture()
        unknown["sessions"]["roleplay.default"]["extraMetadata"] = {"content": "must not disappear"}
        cases.append(unknown)
        invalid_flag = fixture()
        invalid_flag["sessions"]["roleplay.default"]["importedCards"][0]["reviewed"] = "yes"
        cases.append(invalid_flag)
        invalid_world = fixture()
        invalid_world["sessions"]["roleplay.default"]["importedCards"][0]["worldBook"][0]["priority"] = 2**40
        cases.append(invalid_world)
        invalid_beat = fixture()
        invalid_beat["sessions"]["roleplay.default"]["alternatives"][0]["beats"][0]["finalBeat"] = 1
        cases.append(invalid_beat)
        unknown_nested = fixture()
        unknown_nested["sessions"]["roleplay.default"]["scene"]["secretUnknownField"] = "retain original"
        cases.append(unknown_nested)
        settings_before = self.settings.read_bytes()
        for catalog in cases:
            with self.subTest(catalog=catalog):
                original = json.dumps(catalog, ensure_ascii=False).encode("utf-8")
                self.source.write_bytes(original)
                with self.assertRaises(migration.MigrationError):
                    migration.migrate(self.root, apply=True)
                self.assertEqual(self.source.read_bytes(), original)
                self.assertEqual(self.settings.read_bytes(), settings_before)
                self.assertFalse(self.target.exists())
        unreviewed = fixture()
        unreviewed["sessions"]["roleplay.default"]["importedCards"][0]["reviewed"] = False
        converted, _ = migration.convert_catalog(unreviewed)
        self.assertFalse(converted["sessions"]["stardust.default"]["importedCards"][0]["reviewed"])

    def test_mistyped_or_unknown_platform_config_preserves_both_inputs(self):
        original_catalog = self.source.read_bytes()
        for field, value in (("voiceEnabled", "yes"), ("maxBeats", -1), ("retiredMode", "roleplay")):
            settings = yaml.safe_load(self.settings.read_bytes())
            settings["roleplay"] = {field: value}
            self.settings.write_text(yaml.safe_dump(settings), encoding="utf-8")
            original_settings = self.settings.read_bytes()
            with self.assertRaises(migration.MigrationError):
                migration.migrate(self.root, apply=True)
            self.assertEqual(self.source.read_bytes(), original_catalog)
            self.assertEqual(self.settings.read_bytes(), original_settings)
            self.assertFalse(self.target.exists())

    def test_documented_ignored_presentation_mode_is_removed_during_cutover(self):
        settings = yaml.safe_load(self.settings.read_bytes())
        obsolete_key = "".join(("tts_speech_", "mode"))
        settings["companion"][obsolete_key] = "zh_only"
        settings["companion"]["tts_speech_language"] = "ja"
        self.settings.write_text(yaml.safe_dump(settings), encoding="utf-8")
        migration.migrate(self.root, apply=True)
        converted = yaml.safe_load(self.settings.read_bytes())
        self.assertNotIn(obsolete_key, converted["companion"])
        self.assertEqual(converted["companion"]["tts_speech_language"], "ja")

    def test_offline_nested_policy_migration_and_ambiguous_settings_rejection(self):
        converted = migration.convert_config({"companion": {"rp": {"maxBeats": 3}}, "reason_primary": {"provider": "p", "model": "m"}})
        self.assertNotIn("rp", converted["companion"])
        self.assertEqual(converted["stardust"]["maxBeats"], 3)
        self.assertEqual(converted["stardust"]["modelPrimary"]["model"], "m")
        with self.assertRaises(migration.MigrationError):
            migration.convert_config({"roleplay": {}, "stardust": {}})
        with self.assertRaises(migration.MigrationError):
            migration.convert_config({"roleplay": {}, "companion": {"rp": {}}})


if __name__ == "__main__":
    unittest.main()
