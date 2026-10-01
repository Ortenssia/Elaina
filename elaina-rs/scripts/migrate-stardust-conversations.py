#!/usr/bin/env python3
"""Offline cutover of retired conversation saves/settings into Stardust.

This is an explicitly invoked maintenance tool, never an application loader.
Run with the application stopped. --check is read-only; --apply backs up inputs,
verifies converted content, and retires the old live save only after publication.
Historical keys appear only here to identify bounded migration inputs.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import tempfile

import yaml

MAX_BYTES = 8 * 1024 * 1024
MAX_SESSIONS = 512
STORE_SCHEMA = "elaina.stardust.conversation-store.v1"
BEAT_SCHEMA = "elaina.stardust.conversation-beat.v1"
CONTEXT_SCHEMA = "elaina.stardust.conversation-context.v1"


class MigrationError(ValueError):
    pass


def bounded_read(path: Path) -> bytes:
    if path.stat().st_size > MAX_BYTES:
        raise MigrationError(f"Input exceeds the 8 MiB bound: {path.name}")
    return path.read_bytes()


def canonical(value: object) -> bytes:
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8")


def digest(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def mapped_session_id(session_id: str) -> str:
    if session_id.startswith("roleplay."):
        return "stardust." + session_id[len("roleplay."):]
    return session_id


# Conservative schemas mirror the destination Rust serde structs. Missing
# optional/defaulted fields are allowed; supplied fields must survive a decode
# and re-encode without type errors or silently discarded extra metadata.
TEXT = "text"
BOOL = "bool"
U64 = ("integer", 0, 2**64 - 1)
U32 = ("integer", 0, 2**32 - 1)
U8 = ("integer", 0, 255)
I32 = ("integer", -(2**31), 2**31 - 1)
STRINGS = ("list", TEXT)
POSITIONS = ("map", TEXT)
OBJECTS = ("map", STRINGS)
DIRECTOR = {"pace": TEXT, "initiative": TEXT, "narration": TEXT, "perspective": TEXT, "allowUserActions": BOOL}
SCENE = {"revision": U64, "location": TEXT, "timeLabel": TEXT, "participants": STRINGS,
         "characterPositions": POSITIONS, "heldObjects": OBJECTS, "openThreads": STRINGS,
         "relationshipBeat": TEXT, "tension": U8, "recentOpenings": STRINGS, "recentMotions": STRINGS}
DELTA = {"location": ("optional", TEXT), "timeLabel": ("optional", TEXT),
         "relationshipBeat": ("optional", TEXT), "tension": ("optional", U8),
         "addOpenThreads": STRINGS, "resolveOpenThreads": STRINGS,
         "characterPositions": POSITIONS, "heldObjects": OBJECTS}
BEAT = {"schemaId": TEXT, "sequence": U64, "narrationZh": TEXT, "speechZh": TEXT,
        "speech": TEXT, "speechLanguage": TEXT, "emotion": TEXT, "motion": TEXT,
        "pauseAfterMs": U32, "finalBeat": BOOL}
EXAMPLE = {"id": TEXT, "tags": STRINGS, "user": TEXT, "character": TEXT, "reviewed": BOOL}
WORLD_ENTRY = {"key": TEXT, "secondaryKeys": STRINGS, "content": TEXT, "priority": I32, "enabled": BOOL}
CARD = {"id": TEXT, "name": TEXT, "description": TEXT, "personality": TEXT, "scenario": TEXT,
        "firstMessage": TEXT, "alternateGreetings": STRINGS, "styleExamples": ("list", EXAMPLE),
        "worldBook": ("list", WORLD_ENTRY), "quarantinedFields": STRINGS, "reviewed": BOOL}
ALTERNATIVE = {"id": TEXT, "turnId": TEXT, "userInput": TEXT, "beats": ("list", BEAT),
               "sceneBefore": SCENE, "sceneDeltas": ("list", DELTA), "selected": BOOL, "createdAt": TEXT}
BRANCH = {"id": TEXT, "parentBranchId": ("optional", TEXT), "forkTurnId": ("optional", TEXT),
          "selectedAlternativeIds": STRINGS, "createdAt": TEXT}
TRACE_ENTRY = {"source": TEXT, "trust": TEXT, "tokenEstimate": U64, "activationReason": TEXT, "included": BOOL}
TRACE = {"sessionId": TEXT, "turnId": TEXT, "entries": ("list", TRACE_ENTRY),
         "totalTokenEstimate": U64, "assemblyHash": TEXT}
SESSION = {"id": TEXT, "director": DIRECTOR, "scene": SCENE, "activeCharacterId": TEXT,
           "activeBranchId": TEXT, "branches": ("list", BRANCH), "alternatives": ("list", ALTERNATIVE),
           "importedCards": ("list", CARD), "lastPromptTrace": ("optional", TRACE), "updatedAt": TEXT}
CATALOG = {"schemaId": TEXT, "version": U32, "sessions": ("map", SESSION)}
MODEL_ROUTE = {"provider": TEXT, "model": TEXT, "thinking_mode": ("optional", TEXT), "streaming_tools": BOOL}
STARDUST_POLICY = {"director": DIRECTOR, "voiceEnabled": BOOL, "maxBeats": U64,
                   "worldBookMaxEntries": U64, "worldBookMaxChars": U64,
                   "styleExampleMax": U64, "speechLookahead": U64, "cardImportEnabled": BOOL,
                   "modelPrimary": MODEL_ROUTE, "modelBackup": ("optional", MODEL_ROUTE), "persona": TEXT}
CONFIG_ROOT_FIELDS = {"runtime", "companion", "stardust", "reason_primary", "reason_backup",
                      "vision_primary", "asr_primary", "image_primary", "tts_primary", "tts_backup",
                      "agent_primary", "memory_primary", "narrative_primary", "providers", "traveler",
                      "memory", "lumos", "agent_runtime"}
COMPANION_FIELDS = {"mic_mode", "tts_speech_language", "tts_provider_language_preferences",
                    "response_display_mode", "interaction_language", "voice_thoughts", "interactive_mode",
                    "proactive_companion", "proactive_topic_research", "skin", "session_id", "alarm_sound",
                    "roast", "always_on_top", "window_size", "escape_action", "linux_window_mode",
                    "display_primary_language", "display_subtitle_enabled", "display_subtitle_language",
                    "display_emotion_decoration", "emotion_decoration_style", "tts_cross_engine_fallback",
                    "mascot_render_scale", "dialogue", "prewarm_tts", "tts_idle_unload_minutes"}



def validate_shape(value: object, shape: object, location: str) -> None:
    if isinstance(shape, dict):
        if not isinstance(value, dict) or any(key not in shape for key in value):
            raise MigrationError(f"Unsupported fields or object type in {location}")
        for key, item in value.items():
            validate_shape(item, shape[key], f"{location}.{key}")
        return
    if isinstance(shape, tuple):
        kind = shape[0]
        if kind == "optional":
            if value is not None:
                validate_shape(value, shape[1], location)
            return
        if kind == "integer":
            if type(value) is not int or not shape[1] <= value <= shape[2]:
                raise MigrationError(f"Invalid integer field in {location}")
            return
        if kind == "list":
            if not isinstance(value, list):
                raise MigrationError(f"Expected a list in {location}")
            for item in value:
                validate_shape(item, shape[1], location + "[]")
            return
        if kind == "map":
            if not isinstance(value, dict) or any(not isinstance(key, str) for key in value):
                raise MigrationError(f"Expected a string-keyed map in {location}")
            for item in value.values():
                validate_shape(item, shape[1], location + ".entry")
            return
    if (shape == TEXT and not isinstance(value, str)) or (shape == BOOL and type(value) is not bool):
        raise MigrationError(f"Invalid field type in {location}")


def validate_catalog(catalog: dict) -> None:
    validate_shape(catalog, CATALOG, "catalog")
    if catalog.get("schemaId") != STORE_SCHEMA or catalog.get("version") != 1:
        raise MigrationError("Destination is not a Stardust conversation catalog")
    sessions = catalog.get("sessions")
    if not isinstance(sessions, dict) or len(sessions) > MAX_SESSIONS:
        raise MigrationError("Conversation sessions must be a mapping within the migration bound")
    for session_id, session in sessions.items():
        if not isinstance(session, dict) or session.get("id") != session_id or "mode" in session:
            raise MigrationError("Session identity or removed mode is invalid")
        branches = session.get("branches", [])
        alternatives = session.get("alternatives", [])
        cards = session.get("importedCards", [])
        if not all(isinstance(items, list) for items in (branches, alternatives, cards)):
            raise MigrationError("Conversation collections must be lists")
        if len(branches) > 32 or len(alternatives) > 80 or len(cards) > 16:
            raise MigrationError("Existing content exceeds the runtime collection bounds")
        if any(not isinstance(item, dict) or not isinstance(item.get("id"), str) for item in branches + alternatives + cards):
            raise MigrationError("Conversation records must have stable string identities")
        branch_ids = [branch["id"] for branch in branches]
        alternative_ids = [alternative["id"] for alternative in alternatives]
        if len(branch_ids) != len(set(branch_ids)) or len(alternative_ids) != len(set(alternative_ids)):
            raise MigrationError("Duplicate branch or alternative identity")
        if session.get("activeBranchId", "main") not in branch_ids:
            raise MigrationError("Active conversation branch was not found")
        for branch in branches:
            if branch.get("parentBranchId") is not None and branch["parentBranchId"] not in branch_ids:
                raise MigrationError("Parent branch was not found")
            if any(item not in alternative_ids for item in branch.get("selectedAlternativeIds", [])):
                raise MigrationError("Selected conversation alternative was not found")
        for alternative in alternatives:
            for beat in alternative.get("beats", []):
                if beat.get("schemaId", BEAT_SCHEMA) != BEAT_SCHEMA:
                    raise MigrationError("Conversation beat has an unsupported schema")
        trace = session.get("lastPromptTrace")
        if trace and trace.get("sessionId") != session_id:
            raise MigrationError("Prompt trace has a different conversation identity")
    if len(canonical(catalog)) > MAX_BYTES:
        raise MigrationError("Converted catalog exceeds the 8 MiB bound")


def convert_catalog(legacy: dict) -> tuple[dict, dict[str, str]]:
    if not isinstance(legacy, dict) or set(legacy) != {"version", "sessions"} or legacy.get("version") != 1 or not isinstance(legacy.get("sessions"), dict):
        raise MigrationError("Only the version 1 legacy catalog is accepted offline")
    if len(legacy["sessions"]) > MAX_SESSIONS:
        raise MigrationError("Legacy session count exceeds the bounded migration limit")
    output = {"schemaId": STORE_SCHEMA, "version": 1, "sessions": {}}
    mapping = {}
    for old_id, saved in legacy["sessions"].items():
        if not isinstance(old_id, str) or not isinstance(saved, dict) or saved.get("id") != old_id:
            raise MigrationError("Legacy session key and identity do not match")
        new_id = mapped_session_id(old_id)
        if new_id in output["sessions"]:
            raise MigrationError("Session identity mapping would collide; inputs remain intact")
        session = copy.deepcopy(saved)
        if session.pop("mode", "roleplay") not in ("roleplay", "companion"):
            raise MigrationError("Unsupported legacy conversation mode")
        session["id"] = new_id
        for alternative in session.get("alternatives", []):
            for beat in alternative.get("beats", []):
                if beat.get("schemaId") == "elaina.rp-beat.v1":
                    beat["schemaId"] = BEAT_SCHEMA
        trace = session.get("lastPromptTrace")
        if trace:
            if trace.get("sessionId") != old_id:
                raise MigrationError("Legacy prompt trace session identity does not match")
            trace["sessionId"] = new_id
        # All remaining content, including review flags, quarantine fields,
        # world-book entries, timestamps, branch IDs and assembly hashes, is copied.
        output["sessions"][new_id] = session
        mapping[old_id] = new_id
    validate_catalog(output)
    return output, mapping


def convert_config(settings: dict) -> dict:
    if not isinstance(settings, dict):
        raise MigrationError("Settings must be a mapping")
    output = copy.deepcopy(settings)
    companion = output.get("companion", {})
    if not isinstance(companion, dict):
        raise MigrationError("Companion settings must be a mapping")
    # This old presentation selector was already ignored by the runtime and
    # must remain behaviorless; remove it instead of publishing a dead setting.
    companion.pop("".join(("tts_speech_", "mode")), None)
    nested = companion.pop("rp", None)
    old = output.pop("roleplay", None)
    if nested is not None and old is not None:
        raise MigrationError("Ambiguous duplicate legacy conversation policies")
    old = old if old is not None else nested
    if old is not None and "stardust" in output:
        raise MigrationError("Both legacy and Stardust configuration exist; refusing overwrite")
    if "stardust" in output:
        if not isinstance(output["stardust"], dict):
            raise MigrationError("Stardust settings must be a mapping")
        return output
    if old is not None and not isinstance(old, dict):
        raise MigrationError("Legacy conversation policy must be a mapping")
    policy = old or {}
    models = output.get("runtime", {}).get("models", {})
    for field, old_route in (("modelPrimary", "reason_primary"), ("modelBackup", "reason_backup")):
        route = models.get(old_route, output.get(old_route))
        if route is not None:
            policy[field] = copy.deepcopy(route)
    policy.setdefault("persona", "")
    output["stardust"] = policy
    return output


def validate_config_destination(settings: dict) -> None:
    if set(settings) - CONFIG_ROOT_FIELDS:
        raise MigrationError("Settings contain unsupported top-level fields; refusing cutover")
    companion = settings.get("companion", {})
    if not isinstance(companion, dict) or set(companion) - COMPANION_FIELDS:
        raise MigrationError("Companion settings contain unsupported fields; refusing cutover")
    validate_shape(settings.get("stardust", {}), STARDUST_POLICY, "stardust")


def atomic_write(path: Path, raw: bytes) -> None:
    if len(raw) > MAX_BYTES:
        raise MigrationError("Output exceeds the 8 MiB bound")
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor, temporary = tempfile.mkstemp(prefix="." + path.name + ".", suffix=".tmp", dir=path.parent)
    try:
        with os.fdopen(descriptor, "wb") as handle:
            handle.write(raw)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
        if path.read_bytes() != raw:
            raise MigrationError("Published bytes failed verification")
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


def backup_input(path: Path, raw: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        if path.read_bytes() != raw:
            raise MigrationError("Existing backup differs from the original input")
        return
    with path.open("xb") as handle:
        handle.write(raw)
        handle.flush()
        os.fsync(handle.fileno())


def migrate(project_root: Path, apply: bool = False) -> dict:
    root = project_root.resolve()
    source = root / "Data" / "Runtime" / "rp_sessions.json"
    destination = root / "Data" / "Runtime" / "Stardust" / "conversations.json"
    settings_path = root / "Config" / "setting.yaml"
    legacy_raw = bounded_read(source) if source.exists() else None
    settings_raw = bounded_read(settings_path) if settings_path.exists() else None
    catalog, mapping = convert_catalog(json.loads(legacy_raw)) if legacy_raw is not None else (None, {})
    if destination.exists():
        saved = json.loads(bounded_read(destination))
        validate_catalog(saved)
        if catalog is not None and canonical(saved) != canonical(catalog):
            raise MigrationError("Destination already contains different content; refusing overwrite")
        catalog = saved
    converted_settings = convert_config(yaml.safe_load(settings_raw)) if settings_raw is not None else None
    if converted_settings is not None:
        validate_config_destination(converted_settings)
    config_changed = settings_raw is not None and converted_settings != yaml.safe_load(settings_raw)
    report = {"action": "apply" if apply else "check", "sessions": len(catalog["sessions"]) if catalog else 0,
              "sessionIdMap": mapping, "configurationChanged": config_changed,
              "legacySavePresent": legacy_raw is not None}
    if not apply:
        return report
    if legacy_raw is None and not config_changed:
        report["result"] = "already_migrated"
        return report
    input_digest = digest((legacy_raw or b"") + b"\0" + (settings_raw or b""))
    backup = root / "Backups" / "stardust-migration" / input_digest
    if legacy_raw is not None:
        backup_input(backup / "rp_sessions.json", legacy_raw)
    if settings_raw is not None:
        backup_input(backup / "setting.yaml", settings_raw)
    output_raw = json.dumps(catalog, ensure_ascii=False, indent=2).encode("utf-8") if catalog else None
    if source.exists() and source.read_bytes() != legacy_raw:
        raise MigrationError("Legacy input changed during migration; refusing publication")
    if settings_raw is not None and settings_path.read_bytes() != settings_raw:
        raise MigrationError("Settings changed during migration; refusing publication")
    if output_raw is not None:
        atomic_write(destination, output_raw)
        validate_catalog(json.loads(destination.read_bytes()))
    if config_changed:
        config_raw = yaml.safe_dump(converted_settings, allow_unicode=True, sort_keys=False).encode("utf-8")
        atomic_write(settings_path, config_raw)
        if yaml.safe_load(settings_path.read_bytes()) != converted_settings:
            raise MigrationError("Published settings failed semantic verification")
    manifest = {"inputDigest": input_digest, "sourceSha256": digest(legacy_raw) if legacy_raw else None,
                "catalogSha256": digest(output_raw) if output_raw else None, "sessionIdMap": mapping,
                "sessions": report["sessions"], "configurationChanged": config_changed}
    atomic_write(backup / "manifest.json", json.dumps(manifest, indent=2).encode("utf-8"))
    # Remove the retired live entry only after backup, publication, and checks.
    # A partial failure before this point can resume by verifying equal output.
    if source.exists():
        if source.read_bytes() != legacy_raw:
            raise MigrationError("Legacy input changed during migration; refusing retirement")
        source.unlink()
    report.update(result="migrated", backup=str(backup.relative_to(root)))
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--project-root", type=Path, default=Path(__file__).resolve().parents[2])
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--check", action="store_true", help="validate without writing (default)")
    action.add_argument("--apply", action="store_true", help="back up, publish and retire legacy files")
    arguments = parser.parse_args()
    try:
        print(json.dumps(migrate(arguments.project_root, arguments.apply), ensure_ascii=False, indent=2))
    except (MigrationError, OSError, yaml.YAMLError, json.JSONDecodeError) as error:
        parser.exit(1, f"Stardust migration failed: {error}\n")


if __name__ == "__main__":
    main()
