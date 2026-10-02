//! Independent, bounded coding catalog. Atomic disk publication precedes cache changes.
use crate::interface::stardust_code::*;

use crate::{AppError, Result};

use serde::{Deserialize, Serialize};

use std::{
    collections::{BTreeMap, HashSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

const MAX_CATALOG: usize = 32 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeSessionRecord {
    pub session: CodeSession,
    pub history: Vec<CodeHistoryEntry>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Catalog {
    schema_id: String,
    version: u32,
    pub plugins: BTreeMap<String, CodePlugin>,
    pub workspaces: BTreeMap<String, CodeWorkspace>,
    pub sessions: BTreeMap<String, CodeSessionRecord>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            schema_id: "elaina.stardust.code.v1".into(),
            version: 1,
            plugins: BTreeMap::new(),
            workspaces: BTreeMap::new(),
            sessions: BTreeMap::new(),
        }
    }
}

pub struct JsonStardustCodeStore {
    root: PathBuf,
    catalog: Mutex<Catalog>,
}

impl JsonStardustCodeStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(&root)?;
        let m = std::fs::symlink_metadata(&root)?;
        if !m.is_dir() || m.file_type().is_symlink() {
            return Err(invalid("Invalid Code catalog directory"));
        }

        let path = root.join("state.json");
        let mut catalog: Catalog = match std::fs::symlink_metadata(&path) {
            Ok(_) => serde_json::from_slice(&read_bounded(&path)?)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Catalog::default(),
            Err(e) => return Err(e.into()),
        };
        validate(&catalog)?;
        recover_publications(&root)?;

        let mut changed = false;

        for p in catalog.plugins.values_mut().filter(|p| {
            matches!(
                p.installation_status,
                CodeInstallationStatus::Installing | CodeInstallationStatus::Removing
            )
        }) {
            p.installation_status = CodeInstallationStatus::Failed;
            p.enabled = false;
            p.error = Some("Installation was interrupted. Probe or reinstall explicitly.".into());
            bump_plugin(p)?;
            changed = true;
        }

        for w in catalog
            .workspaces
            .values_mut()
            .filter(|w| w.status == CodeWorkspaceStatus::Preparing)
        {
            w.status = CodeWorkspaceStatus::Failed;
            w.error = Some(
                "Workspace preparation was interrupted; no source checkout was used as fallback."
                    .into(),
            );
            w.revision = next(w.revision)?;
            w.updated_at = now();
            changed = true;
        }

        for r in catalog
            .sessions
            .values_mut()
            .filter(|r| r.session.status.active())
        {
            interrupt_session(
                &mut r.session,
                "Coding process stopped. Resume explicitly; unfinished prompts are never replayed.",
            );
            bump_session(&mut r.session)?;
            changed = true;
        }

        let store = Self {
            root,
            catalog: Mutex::new(catalog),
        };
        if changed {
            let guard = store.catalog.lock().map_err(poisoned)?;
            store.flush(&guard)?;
        }
        Ok(store)
    }

    pub(crate) fn snapshot(&self) -> Result<Catalog> {
        Ok(self.catalog.lock().map_err(poisoned)?.clone())
    }

    pub(crate) fn transaction<T>(
        &self,
        change: impl FnOnce(&mut Catalog) -> Result<T>,
    ) -> Result<T> {
        let mut guard = self.catalog.lock().map_err(poisoned)?;
        let mut copy = guard.clone();
        let out = change(&mut copy)?;
        self.flush(&copy)?;
        *guard = copy;
        Ok(out)
    }

    pub fn read_plugin(&self, id: &str) -> Result<CodePlugin> {
        self.snapshot()?
            .plugins
            .get(id)
            .cloned()
            .ok_or_else(|| missing("plugin", id))
    }

    pub fn read_workspace(&self, id: &str) -> Result<CodeWorkspace> {
        self.snapshot()?
            .workspaces
            .get(id)
            .cloned()
            .ok_or_else(|| missing("workspace", id))
    }

    pub fn read_session(&self, id: &str) -> Result<CodeSession> {
        Ok(self.read_record(id)?.session)
    }

    pub fn read_record(&self, id: &str) -> Result<CodeSessionRecord> {
        self.snapshot()?
            .sessions
            .get(id)
            .cloned()
            .ok_or_else(|| missing("session", id))
    }

    pub fn list_plugins(&self) -> Result<Vec<CodePlugin>> {
        let mut v: Vec<_> = self.snapshot()?.plugins.into_values().collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(v)
    }

    pub fn list_workspaces(&self) -> Result<Vec<CodeWorkspace>> {
        let mut v: Vec<_> = self.snapshot()?.workspaces.into_values().collect();
        v.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(v)
    }

    pub fn list_sessions(&self) -> Result<Vec<CodeSession>> {
        let mut v: Vec<_> = self
            .snapshot()?
            .sessions
            .into_values()
            .map(|r| r.session)
            .collect();
        v.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(v)
    }

    pub fn path(&self) -> PathBuf {
        self.root.join("state.json")
    }

    fn flush(&self, catalog: &Catalog) -> Result<()> {
        validate(catalog)?;
        let bytes = serde_json::to_vec(catalog)?;
        if bytes.len() > MAX_CATALOG {
            return Err(invalid("Code catalog quota exhausted"));
        }
        atomic_write(&self.path(), &bytes)
    }
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub(crate) fn next(v: u64) -> Result<u64> {
    v.checked_add(1)
        .ok_or_else(|| invalid("Code revision exhausted"))
}

pub(crate) fn bump_plugin(p: &mut CodePlugin) -> Result<()> {
    p.revision = next(p.revision)?;
    p.updated_at = now();
    Ok(())
}

pub(crate) fn bump_session(s: &mut CodeSession) -> Result<()> {
    s.seq = next(s.seq)?;
    s.revision = next(s.revision)?;
    s.updated_at = now();
    Ok(())
}

pub(crate) fn bump_turn(t: &mut CodeTurn) -> Result<()> {
    t.seq = next(t.seq)?;
    t.revision = next(t.revision)?;
    t.updated_at = now();
    Ok(())
}

pub(crate) fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(crate) fn label(s: &str, max: usize) -> bool {
    !s.is_empty() && s == s.trim() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

pub(crate) fn validate_route(r: &CodeModelRoute) -> Result<()> {
    if !label(&r.provider, 128) || !label(&r.model, 512) {
        return Err(invalid("Invalid Code provider/model route"));
    }
    Ok(())
}

pub(crate) fn validate_reasoning(r: &Option<String>) -> Result<()> {
    if r.as_ref().is_some_and(|r| !label(r, 128)) {
        return Err(invalid("Invalid Code reasoning option"));
    }
    Ok(())
}

pub(crate) fn validate_prompt(s: &str) -> Result<()> {
    if s.trim().is_empty() || s.chars().count() > MAX_CODE_PROMPT_CHARS || s.contains('\0') {
        return Err(invalid(
            "Code prompt must contain 1–12000 characters without NUL",
        ));
    }
    Ok(())
}

fn env_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.bytes()
            .enumerate()
            .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit())
}

pub(crate) fn validate_config(c: &CodePluginConfig) -> Result<()> {
    if let Some(r) = &c.default_route {
        validate_route(r)?;
    }
    validate_reasoning(&c.default_reasoning)?;
    let mut keys = HashSet::new();
    if !(1..=7200).contains(&c.turn_timeout_seconds)
        || c.inherited_environment_keys.len() > 16
        || c.inherited_environment_keys.iter().any(|k| {
            !env_key(k)
                || !keys.insert(k.to_ascii_uppercase())
                || matches!(
                    k.to_ascii_uppercase().as_str(),
                    "PATH"
                        | "HOME"
                        | "USERPROFILE"
                        | "NODE_OPTIONS"
                        | "NODE_PATH"
                        | "PI_CODING_AGENT_DIR"
                        | "DSH_HOME"
                        | "STARDUST_HARNESS_KEY"
                        | "STARDUST_HARNESS_ENDPOINT"
                )
        })
    {
        return Err(invalid("Invalid Code timeout or environment inheritance"));
    }
    Ok(())
}

pub(crate) fn validate_custom(c: &CodeCustomLaunch) -> Result<()> {
    if !Path::new(&c.executable).is_absolute()
        || c.executable.len() > 4096
        || c.executable.chars().any(char::is_control)
        || c.args.len() > 32
        || c.args.iter().any(|s| s.len() > 4096 || s.contains('\0'))
        || c.args.iter().map(String::len).sum::<usize>() > 16 * 1024
        || c.credential_environment_key
            .as_ref()
            .is_some_and(|s| !safe_launch_env(s))
        || c.endpoint_environment_key
            .as_ref()
            .is_some_and(|s| !safe_launch_env(s))
        || c.model_option_value
            .as_ref()
            .is_some_and(|s| !label(s, 2048))
    {
        return Err(invalid(
            "Invalid custom ACP executable, arguments or environment references",
        ));
    }
    if c.credential_environment_key.is_some()
        && c.credential_environment_key == c.endpoint_environment_key
    {
        return Err(invalid(
            "Credential and endpoint environment references must differ",
        ));
    }
    Ok(())
}
fn safe_launch_env(s: &str) -> bool {
    env_key(s)
        // Git trust/configuration is an owned, exact-worktree process scope.
        // Windows environment names are case-insensitive; custom key aliases
        // must not replace that scope through either connection reference.
        && !s.to_ascii_uppercase().starts_with("GIT_")
        && !matches!(
            s.to_ascii_uppercase().as_str(),
            "PATH"
                | "HOME"
                | "USERPROFILE"
                | "NODE_OPTIONS"
                | "NODE_PATH"
                | "PI_CODING_AGENT_DIR"
                | "DSH_HOME"
                | "COMSPEC"
                | "SYSTEMROOT"
        )
}

pub(crate) fn validate_options(options: &[CodeConfigOption]) -> Result<()> {
    let mut ids = HashSet::new();
    if options.len() > 16 {
        return Err(invalid("Too many native config options"));
    }
    for o in options {
        let mut values = HashSet::new();
        if !label(&o.id, 128)
            || !ids.insert(&o.id)
            || !label(&o.name, 256)
            || o.current_value.len() > 2048
            || o.options.len() > 256
            || o.options.iter().any(|v| {
                !label(&v.value, 2048)
                    || !values.insert(&v.value)
                    || !label(&v.name, 256)
                    || v.group.as_ref().is_some_and(|s| s.len() > 256)
            })
        {
            return Err(invalid("Invalid advertised native config options"));
        }
    }
    Ok(())
}

pub(crate) fn seal_turn(t: &mut CodeTurn) {
    let used: usize = t
        .tool_records
        .iter()
        .filter(|r| !matches!(r.status, CodeToolStatus::Proposed | CodeToolStatus::Running))
        .map(|r| r.output.len())
        .sum();
    let mut left = MAX_CODE_TOOL_AGGREGATE_BYTES.saturating_sub(used);
    for r in &mut t.tool_records {
        let text = match r.status {
            CodeToolStatus::Proposed => {
                r.status = CodeToolStatus::NotExecuted;
                Some("Not dispatched before the turn stopped.")
            }
            CodeToolStatus::Running => {
                r.status = CodeToolStatus::UnknownOutcome;
                Some(
                    "Native operation ended without a durable receipt; inspect the worktree before retrying.",
                )
            }
            _ => None,
        };
        if let Some(text) = text {
            r.output = clip(text, left.min(MAX_CODE_TOOL_OUTPUT_BYTES));
            left = left.saturating_sub(r.output.len());
        }
    }
    for p in &mut t.permissions {
        if p.status == CodePermissionStatus::Pending {
            p.status = CodePermissionStatus::Cancelled;
            p.revision = p.revision.saturating_add(1);
        }
    }
}

pub(crate) fn interrupt_session(s: &mut CodeSession, message: &str) {
    for t in s.turns.iter_mut().filter(|t| t.status.active()) {
        t.status = CodeTurnStatus::Interrupted;
        t.error = Some(clip(message, 8000));
        seal_turn(t);
        let _ = bump_turn(t);
    }
    s.status = CodeSessionStatus::Interrupted;
    s.current_turn_id = None;
    s.process_generation = None;
    s.error = Some(clip(message, 8000));
}

pub(crate) fn clip(s: &str, n: usize) -> String {
    let mut end = s.len().min(n);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

pub(crate) fn append_history(
    r: &mut CodeSessionRecord,
    turn_id: Option<String>,
    kind: &str,
    payload: serde_json::Value,
) -> Result<()> {
    let seq = r.history.last().map_or(Ok(1), |e| next(e.seq))?;
    if r.history.len() >= MAX_CODE_HISTORY_ENTRIES {
        return Err(invalid("Code journal entry quota exhausted"));
    }
    r.history.push(CodeHistoryEntry {
        seq,
        turn_id,
        kind: kind.into(),
        payload,
        timestamp: now(),
    });
    if serde_json::to_vec(&r.history)?.len() > MAX_CODE_HISTORY_BYTES {
        return Err(invalid("Code journal size quota exhausted"));
    }
    Ok(())
}

fn validate(c: &Catalog) -> Result<()> {
    if c.schema_id != "elaina.stardust.code.v1"
        || c.version != 1
        || c.plugins.len() > 16
        || c.workspaces.len() > 64
        || c.sessions.len() > 64
    {
        return Err(invalid("Invalid Code catalog schema or quotas"));
    }
    for (id, p) in &c.plugins {
        if id != &p.id
            || !valid_id(id)
            || p.revision == 0
            || !label(&p.name, 80)
            || p.error.as_ref().is_some_and(|e| e.len() > 8000)
            || p.enabled && p.installation_status != CodeInstallationStatus::Ready
        {
            return Err(invalid("Invalid Code plugin record"));
        }
        validate_config(&p.config)?;
        if let Some(probe) = &p.probe {
            if probe.protocol.len() > 128
                || probe.permission_mode.len() > 128
                || probe.capabilities.len() > 64
                || probe.capabilities.iter().any(|s| !label(s, 128))
                || probe.node_version.as_ref().is_some_and(|s| s.len() > 128)
                || probe
                    .package_version
                    .as_ref()
                    .is_some_and(|s| s.len() > 128)
                || probe.diagnostic.as_ref().is_some_and(|s| s.len() > 8000)
            {
                return Err(invalid("Invalid native probe report"));
            }
        }
        if let Some(runtime) = &p.installation {
            if [
                &runtime.node_executable,
                &runtime.npm_executable,
                &runtime.entrypoint,
                &runtime.installation_root,
            ]
            .iter()
            .any(|s| s.is_empty() || s.len() > 4096 || s.chars().any(char::is_control))
                || runtime.package_version != p.kind.version()
            {
                return Err(invalid("Invalid pinned plugin installation"));
            }
        }
        match p.kind {
            CodeHarnessKind::CustomAcp => {
                validate_custom(
                    p.custom_launch
                        .as_ref()
                        .ok_or_else(|| invalid("Custom plugin launch is missing"))?,
                )?;
                if p.installation.is_some() {
                    return Err(invalid("Custom launch cannot own an npm installation"));
                }
            }
            _ => {
                if p.id != p.kind.plugin_id() || p.custom_launch.is_some() {
                    return Err(invalid("Managed plugin identity mismatch"));
                }
                if p.installation_status == CodeInstallationStatus::Ready
                    && p.installation.is_none()
                {
                    return Err(invalid("Ready managed plugin has no installed runtime"));
                }
            }
        }
    }

    for (id, w) in &c.workspaces {
        if id != &w.id
            || !valid_id(id)
            || w.revision == 0
            || !label(&w.name, 80)
            || w.source_root.len() > 4096
            || !Path::new(&w.source_root).is_absolute()
            || w.status == CodeWorkspaceStatus::Ready && w.prepared.is_none()
        {
            return Err(invalid("Invalid Code workspace"));
        }
        if let Some(prepared) = &w.prepared {
            if prepared.source_root != w.source_root
                || [&prepared.source_root, &prepared.worktree_path]
                    .iter()
                    .any(|s| {
                        !Path::new(s).is_absolute()
                            || s.len() > 4096
                            || s.chars().any(char::is_control)
                    })
                || !label(&prepared.branch, 256)
                || !label(&prepared.base_ref, 256)
            {
                return Err(invalid("Invalid independent Git workspace result"));
            }
        }
    }

    for (id, r) in &c.sessions {
        let s = &r.session;
        validate_route(&s.route)?;
        validate_reasoning(&s.reasoning)?;
        validate_options(&s.config_options)?;
        if id != &s.id
            || !valid_id(id)
            || s.seq.checked_add(1) != Some(s.revision)
            || s.turns.len() > MAX_CODE_TURNS
            || s.title.len() > 256
            || s.error.as_ref().is_some_and(|e| e.len() > 8000)
            || r.history.len() > MAX_CODE_HISTORY_ENTRIES
            || serde_json::to_vec(&r.history)?.len() > MAX_CODE_HISTORY_BYTES
            || r.history
                .iter()
                .enumerate()
                .any(|(i, e)| e.seq != i as u64 + 1)
        {
            return Err(invalid("Invalid Code session journal"));
        }
        let mut tids = HashSet::new();
        let mut active = 0;
        for t in &s.turns {
            validate_prompt(&t.prompt)?;
            validate_route(&t.route)?;
            validate_reasoning(&t.reasoning)?;
            if !valid_id(&t.id)
                || !tids.insert(&t.id)
                || t.seq.checked_add(1) != Some(t.revision)
                || t.output.len() > MAX_CODE_OUTPUT_BYTES
                || t.tool_records.len() > MAX_CODE_TOOLS
                || t.permissions.len() > MAX_CODE_TOOLS
                || t.error.as_ref().is_some_and(|s| s.len() > 8000)
            {
                return Err(invalid("Invalid Code turn"));
            }
            if t.status.active() {
                active += 1;
            }
            let mut calls = HashSet::new();
            let mut args = 0;
            let mut output = 0;
            for (i, tr) in t.tool_records.iter().enumerate() {
                args += tr.arguments.len();
                output += tr.output.len();
                if !label(&tr.call_id, 128)
                    || !calls.insert(&tr.call_id)
                    || !label(&tr.tool, 128)
                    || tr.sequence != i as u64 + 1
                    || tr.arguments.len() > MAX_CODE_ARGUMENT_BYTES
                    || !serde_json::from_str::<serde_json::Value>(&tr.arguments)
                        .is_ok_and(|v| v.is_object() || v.is_null())
                    || tr.output.len() > MAX_CODE_TOOL_OUTPUT_BYTES
                    || !t.status.active()
                        && matches!(
                            tr.status,
                            CodeToolStatus::Proposed | CodeToolStatus::Running
                        )
                {
                    return Err(invalid("Invalid Code native tool record"));
                }
            }
            if args > 256 * 1024 || output > MAX_CODE_TOOL_AGGREGATE_BYTES {
                return Err(invalid("Code native tool aggregate quota exceeded"));
            }
            let mut tickets = HashSet::new();
            for p in &t.permissions {
                let mut opts = HashSet::new();
                if !valid_id(&p.id)
                    || !tickets.insert(&p.id)
                    || p.session_id != s.id
                    || p.turn_id != t.id
                    || p.revision == 0
                    || !label(&p.process_generation, 128)
                    || !label(&p.call_id, 128)
                    || p.description.len() > 8000
                    || p.options.is_empty()
                    || p.options.len() > 16
                    || p.options.iter().any(|o| {
                        !label(&o.id, 128)
                            || !opts.insert(&o.id)
                            || !label(&o.name, 256)
                            || !label(&o.kind, 128)
                    })
                    || p.selected_option
                        .as_ref()
                        .is_some_and(|id| !p.options.iter().any(|o| &o.id == id))
                    || !t.status.active() && p.status == CodePermissionStatus::Pending
                {
                    return Err(invalid("Invalid Code permission ticket"));
                }
                match &p.request_id {
                    CodeNativeRequestId::String(s) if !label(s, 128) => {
                        return Err(invalid("Invalid native request ID"));
                    }
                    CodeNativeRequestId::Integer(i) if i.unsigned_abs() > 9_007_199_254_740_991 => {
                        return Err(invalid("Unsafe native request number"));
                    }
                    _ => {}
                }
            }
        }
        if active > 1
            || s.current_turn_id
                .as_ref()
                .is_some_and(|id| !s.turns.iter().any(|t| &t.id == id && t.status.active()))
        {
            return Err(invalid("Invalid Code current turn"));
        }
    }

    Ok(())
}

pub(crate) fn invalid(m: &str) -> AppError {
    AppError::Config(m.into())
}

pub(crate) fn conflict(m: &str) -> AppError {
    AppError::Conflict {
        code: "STARDUST_CODE_STALE".into(),
        message: m.into(),
        details: serde_json::Value::Null,
    }
}

pub(crate) fn missing(k: &str, id: &str) -> AppError {
    AppError::NotFound(format!("Code {k} '{id}' not found"))
}

pub(crate) fn poisoned<T>(_: std::sync::PoisonError<T>) -> AppError {
    AppError::Other("Code store lock poisoned".into())
}

fn read_bounded(path: &Path) -> Result<Vec<u8>> {
    let m = std::fs::symlink_metadata(path)?;
    if !m.is_file() || m.file_type().is_symlink() || m.len() > MAX_CATALOG as u64 {
        return Err(invalid("Invalid Code catalog file"));
    }
    let mut b = vec![];
    std::fs::File::open(path)?
        .take((MAX_CATALOG + 1) as u64)
        .read_to_end(&mut b)?;
    if b.len() > MAX_CATALOG {
        return Err(invalid("Code catalog exceeds quota"));
    }
    Ok(b)
}

fn recover_publications(root: &Path) -> Result<()> {
    let mut paths = vec![];
    for e in std::fs::read_dir(root)? {
        let e = e?;
        let name = e.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|s| s.strip_prefix("state.code-save_"))
            .and_then(|s| s.strip_suffix(".tmp"))
        else {
            continue;
        };
        let Some((ms, n)) = id.split_once('_') else {
            continue;
        };
        if !ms.parse::<i64>().is_ok_and(|i| i.to_string() == ms)
            || !n.parse::<u64>().is_ok_and(|i| i > 0 && i.to_string() == n)
        {
            continue;
        }
        let m = std::fs::symlink_metadata(e.path())?;
        if !m.is_file() || m.file_type().is_symlink() || m.len() > MAX_CATALOG as u64 {
            return Err(invalid("Invalid abandoned Code publication"));
        }
        paths.push(e.path());
        if paths.len() > 256 {
            return Err(invalid("Too many abandoned Code publications"));
        }
    }
    for p in paths {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Ok(m) = std::fs::symlink_metadata(path) {
        if !m.is_file() || m.file_type().is_symlink() {
            return Err(invalid("Code catalog target is not regular"));
        }
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        crate::interface::new_protocol_id("code-save")
    ));
    let result = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        replace_file(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result.map_err(AppError::from)
}

#[cfg(not(target_os = "windows"))]
fn replace_file(a: &Path, b: &Path) -> std::io::Result<()> {
    std::fs::rename(a, b)
}

#[cfg(target_os = "windows")]
fn replace_file(a: &Path, b: &Path) -> std::io::Result<()> {
    if !b.exists() {
        return std::fs::rename(a, b);
    }
    use std::{ffi::c_void, os::windows::ffi::OsStrExt};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn ReplaceFileW(
            target: *const u16,
            temp: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *mut c_void,
            reserved: *mut c_void,
        ) -> i32;
    }
    let a: Vec<_> = a
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let b: Vec<_> = b
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    if unsafe {
        ReplaceFileW(
            b.as_ptr(),
            a.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
