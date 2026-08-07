//! V7 Agent Runtime — filesystem search capability (`capability.search_files`).
//!
//! Read-only, project-root-scoped file search. It never writes or executes a
//! process, but it can disclose project text and is therefore grant-gated like
//! `read_file`.
//!
//! Two modes:
//! - `content` (default): regex match inside file contents, with an optional
//!   `file_glob` filename filter and optional surrounding context lines.
//! - `files`: glob match against file names.
//!
//! Portability: pure Rust (std + the already-present `regex` crate). No shell,
//! no `rg`, no new dependency. Heavy/generated directories (`.git`, `target`,
//! `node_modules`, `.elaina`, `dist`) are never descended into.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use futures::future::BoxFuture;
use regex::Regex;
use serde_json::{json, Value};

use crate::infra::loader::paths::get_project_root;
use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::{AppError, Result};

/// Directories never descended into during a search.
const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules", ".elaina", "dist"];

/// Hard ceiling on files inspected per request, independent of the match
/// limit, so a search over a large tree cannot run away.
const MAX_FILES_SCANNED: usize = 20_000;

/// Absolute clamps for request parameters.
const LIMIT_MIN: usize = 1;
const LIMIT_MAX: usize = 200;
const CONTEXT_MAX: usize = 5;

fn skipped_dir_name(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    SKIP_DIRS
        .iter()
        .any(|skipped| name.eq_ignore_ascii_case(skipped))
}

fn contains_skipped_component(path: &Path) -> bool {
    path.components().any(|component| match component {
        Component::Normal(name) => skipped_dir_name(name),
        _ => false,
    })
}

fn contains_git_component(path: &Path) -> bool {
    path.components().any(|component| match component {
        Component::Normal(name) => name.to_string_lossy().eq_ignore_ascii_case(".git"),
        _ => false,
    })
}

fn ensure_canonical_containment(root: &Path, candidate: &Path, operation: &str) -> Result<()> {
    if !candidate.starts_with(root) {
        return Err(AppError::Api(format!(
            "{operation} path must stay within the project root"
        )));
    }
    let relative = candidate.strip_prefix(root).unwrap_or(candidate);
    if contains_git_component(relative) {
        return Err(AppError::Api(format!(
            "{operation} path must not resolve inside the .git directory"
        )));
    }
    Ok(())
}

/// A single search match. In `files` mode, `line` is 0 and `content` is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMatch {
    pub path: String,
    pub line: usize,
    pub content: String,
    pub context_before: Vec<String>,
    pub context_after: Vec<String>,
}

/// The outcome of a search request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    /// Total matches found across every scanned file (may exceed `matches.len()`).
    pub total_count: usize,
    /// Matches returned to the caller, capped at the request `limit`.
    pub matches: Vec<FileMatch>,
    /// True when more matches existed than were returned, or the scan ceiling
    /// was reached before the tree was exhausted.
    pub truncated: bool,
}

/// What kind of search to perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchTarget {
    Content,
    Files,
}

impl SearchTarget {
    fn parse(raw: &str) -> Self {
        match raw {
            "files" => SearchTarget::Files,
            _ => SearchTarget::Content,
        }
    }
}

/// Resolve a requested search path against the project root, refusing anything
/// that could escape it. Relative paths join onto the root; absolute paths must
/// already be inside the root; `..` components are rejected outright.
fn resolve_scoped(root: &Path, requested: &str) -> Result<PathBuf> {
    let candidate = Path::new(requested);
    if candidate
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(AppError::Api(
            "search path must not contain '..' components".into(),
        ));
    }
    if contains_skipped_component(candidate) {
        return Err(AppError::Api(
            "search path targets an excluded project directory".into(),
        ));
    }

    let canonical_root = fs::canonicalize(root)?;
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        // Append only meaningful components so `.` and redundant separators do
        // not leak into displayed paths.
        let mut resolved = canonical_root.clone();
        for component in candidate.components() {
            if let Component::Normal(segment) = component {
                resolved.push(segment);
            }
        }
        resolved
    };
    let canonical_candidate = fs::canonicalize(&resolved).map_err(|error| {
        AppError::Api(format!("search path is unavailable or invalid: {error}"))
    })?;
    ensure_canonical_containment(&canonical_root, &canonical_candidate, "search")?;
    let relative = canonical_candidate
        .strip_prefix(&canonical_root)
        .unwrap_or(&canonical_candidate);
    if contains_skipped_component(relative) {
        return Err(AppError::Api(
            "search path resolves inside an excluded project directory".into(),
        ));
    }
    Ok(canonical_candidate)
}

/// Convert a filename glob (`*`, `?`) into an anchored regex that does not cross
/// path separators.
fn glob_to_regex(glob: &str) -> String {
    let mut out = String::with_capacity(glob.len() + 8);
    out.push('^');
    for ch in glob.chars() {
        match ch {
            '*' => out.push_str("[^/\\\\]*"),
            '?' => out.push('.'),
            '.' | '+' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out.push('$');
    out
}

/// Display a path relative to the project root using forward slashes.
fn display_path(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.to_string_lossy().replace('\\', "/")
}

/// Recursively collect files under `dir`, in a stable order, skipping heavy
/// directories and stopping once `MAX_FILES_SCANNED` files are gathered.
fn collect_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<PathBuf>,
    visited_dirs: &mut HashSet<PathBuf>,
) {
    if out.len() >= MAX_FILES_SCANNED {
        return;
    }
    if !visited_dirs.insert(dir.to_path_buf()) {
        return;
    }
    let read = match fs::read_dir(dir) {
        Ok(read) => read,
        Err(_) => return,
    };
    let mut entries: Vec<_> = read.filter_map(|entry| entry.ok()).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if out.len() >= MAX_FILES_SCANNED {
            return;
        }
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        let canonical_path = match fs::canonicalize(&path) {
            Ok(path) => path,
            Err(_) => continue,
        };
        if ensure_canonical_containment(root, &canonical_path, "search").is_err() {
            continue;
        }
        if file_type.is_dir() {
            let skip = canonical_path
                .file_name()
                .map(skipped_dir_name)
                .unwrap_or(false);
            if !skip {
                collect_files(root, &canonical_path, out, visited_dirs);
            }
        } else if file_type.is_file() {
            out.push(canonical_path);
        }
    }
}

/// Run a scoped file search under `root`. This is the pure entry point behind
/// `capability.search_files`; the capability wrapper supplies the project root
/// and only marshals JSON.
pub fn run_search(
    root: &Path,
    pattern: &str,
    target: SearchTarget,
    requested_path: &str,
    file_glob: Option<&str>,
    limit: usize,
    context: usize,
) -> Result<SearchResult> {
    let limit = limit.clamp(LIMIT_MIN, LIMIT_MAX);
    let context = context.min(CONTEXT_MAX);
    let canonical_root = fs::canonicalize(root)?;
    let base = resolve_scoped(&canonical_root, requested_path)?;

    let mut files = Vec::new();
    let mut visited_dirs = HashSet::new();
    collect_files(&canonical_root, &base, &mut files, &mut visited_dirs);
    let scan_ceiling_hit = files.len() >= MAX_FILES_SCANNED;

    let mut result = SearchResult {
        total_count: 0,
        matches: Vec::new(),
        truncated: false,
    };

    match target {
        SearchTarget::Files => {
            let regex = Regex::new(&glob_to_regex(pattern))
                .map_err(|err| AppError::Api(format!("invalid file glob: {err}")))?;
            for path in &files {
                let name = match path.file_name().and_then(|name| name.to_str()) {
                    Some(name) => name,
                    None => continue,
                };
                if regex.is_match(name) {
                    result.total_count += 1;
                    if result.matches.len() < limit {
                        result.matches.push(FileMatch {
                            path: display_path(&canonical_root, path),
                            line: 0,
                            content: String::new(),
                            context_before: Vec::new(),
                            context_after: Vec::new(),
                        });
                    }
                }
            }
        }
        SearchTarget::Content => {
            let regex = Regex::new(pattern)
                .map_err(|err| AppError::Api(format!("invalid search regex: {err}")))?;
            let name_filter = match file_glob {
                Some(glob) if !glob.is_empty() => Some(
                    Regex::new(&glob_to_regex(glob))
                        .map_err(|err| AppError::Api(format!("invalid file_glob: {err}")))?,
                ),
                _ => None,
            };
            for path in &files {
                if let Some(filter) = &name_filter {
                    let name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("");
                    if !filter.is_match(name) {
                        continue;
                    }
                }
                let text = match fs::read_to_string(path) {
                    Ok(text) => text,
                    Err(_) => continue, // binary or unreadable — skip
                };
                let lines: Vec<&str> = text.lines().collect();
                for (index, line) in lines.iter().enumerate() {
                    if regex.is_match(line) {
                        result.total_count += 1;
                        if result.matches.len() < limit {
                            let before_start = index.saturating_sub(context);
                            let context_before = lines[before_start..index]
                                .iter()
                                .map(|value| value.to_string())
                                .collect();
                            let after_end = (index + 1 + context).min(lines.len());
                            let context_after = lines[index + 1..after_end]
                                .iter()
                                .map(|value| value.to_string())
                                .collect();
                            result.matches.push(FileMatch {
                                path: display_path(&canonical_root, path),
                                line: index + 1,
                                content: line.to_string(),
                                context_before,
                                context_after,
                            });
                        }
                    }
                }
            }
        }
    }

    result.truncated = scan_ceiling_hit || result.total_count > result.matches.len();
    Ok(result)
}

fn match_to_json(item: &FileMatch) -> Value {
    json!({
        "path": item.path,
        "line": item.line,
        "content": item.content,
        "context_before": item.context_before,
        "context_after": item.context_after,
    })
}

// ── capability.search_files ──────────────────────────────────────────────

/// Governed wrapper exposing [`run_search`] as `capability.search_files`.
pub struct FileSearchCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl FileSearchCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.search_files",
                ObjectType::Capability,
                "Search Files Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.search_files".into(),
                kind: CapabilityKind::Custom("agent_fs".into()),
                name: "Search Files".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["pattern"],
                    "properties": {
                        "pattern": {
                            "type": "string",
                            "description": "Regex pattern for content search, or glob pattern for file search."
                        },
                        "target": {
                            "type": "string",
                            "enum": ["content", "files"],
                            "description": "'content' searches inside file contents, 'files' searches for file names.",
                            "default": "content"
                        },
                        "path": {
                            "type": "string",
                            "description": "Directory to search in, relative to the project root. Default: project root.",
                            "default": "."
                        },
                        "file_glob": {
                            "type": "string",
                            "description": "Filter files by filename glob in content mode (e.g. '*.rs')."
                        },
                        "limit": {
                            "type": "integer",
                            "description": "Maximum results to return (default 50, clamped 1..200).",
                            "default": 50
                        },
                        "context": {
                            "type": "integer",
                            "description": "Context lines before and after each content match (default 0, max 5).",
                            "default": 0
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "required": ["total_count", "matches", "truncated"],
                    "properties": {
                        "total_count": { "type": "integer" },
                        "matches": { "type": "array" },
                        "truncated": { "type": "boolean" }
                    }
                }),
                description: "Grant-gated regex/glob search over project files, scoped to the canonical project root. Never writes or executes; skips .git, target, node_modules, .elaina, and dist.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "dangerous",
                    "owner_layer": "service",
                    "owner_path": "service/agent/file_ops",
                    "ui_category": "system",
                    "agent_usable": true,
                    "requires_grant": true,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for FileSearchCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for FileSearchCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for FileSearchCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let pattern = input
                .payload
                .get("pattern")
                .and_then(Value::as_str)
                .unwrap_or("");
            if pattern.is_empty() {
                return Err(AppError::Api("search_files requires a 'pattern'".into()));
            }
            let target = SearchTarget::parse(
                input
                    .payload
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or("content"),
            );
            let requested_path = input
                .payload
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or(".");
            let file_glob = input.payload.get("file_glob").and_then(Value::as_str);
            let limit = input
                .payload
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(50) as usize;
            let context = input
                .payload
                .get("context")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;

            let root = get_project_root();
            let result = run_search(
                &root,
                pattern,
                target,
                requested_path,
                file_glob,
                limit,
                context,
            )?;
            let matches: Vec<Value> = result.matches.iter().map(match_to_json).collect();
            Ok(CapabilityOutput {
                payload: json!({
                    "total_count": result.total_count,
                    "matches": matches,
                    "truncated": result.truncated,
                }),
                artifacts: vec![],
            })
        })
    }
}

// ── Write path scoping ────────────────────────────────────────────────────

/// Maximum bytes `write_file` will accept in one call (1 MiB).
const MAX_WRITE_BYTES: usize = 1_048_576;
/// Maximum length of a `patch_file` `old_string`/`new_string`.
const MAX_PATCH_STRING: usize = 5_000;

struct PreparedWritableTarget {
    canonical_root: PathBuf,
    target: PathBuf,
}

fn nearest_existing_ancestor(path: &Path) -> Result<PathBuf> {
    let mut candidate = path.to_path_buf();
    loop {
        match fs::symlink_metadata(&candidate) {
            Ok(_) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if !candidate.pop() {
                    return Err(AppError::Api("write path has no existing ancestor".into()));
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
}

/// Prepare a writable target by resolving its nearest existing ancestor. This
/// accepts new files while still detecting symlink/junction escapes before any
/// directory is created.
fn prepare_writable_target(root: &Path, requested: &str) -> Result<PreparedWritableTarget> {
    let raw = Path::new(requested);
    if raw
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(AppError::Api(
            "write path must not contain '..' components".into(),
        ));
    }
    if contains_git_component(raw) {
        return Err(AppError::Api(
            "cannot write inside the .git directory".into(),
        ));
    }

    let canonical_root = fs::canonicalize(root)?;
    let lexical_target = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        let mut resolved = canonical_root.clone();
        for component in raw.components() {
            if let Component::Normal(segment) = component {
                resolved.push(segment);
            }
        }
        resolved
    };
    let existing_ancestor = nearest_existing_ancestor(&lexical_target)?;
    let canonical_ancestor = fs::canonicalize(&existing_ancestor).map_err(|error| {
        AppError::Api(format!(
            "write path ancestor is unavailable or invalid: {error}"
        ))
    })?;
    ensure_canonical_containment(&canonical_root, &canonical_ancestor, "write")?;

    let suffix = lexical_target
        .strip_prefix(&existing_ancestor)
        .map_err(|_| AppError::Api("failed to resolve write path components".into()))?;
    let target = if suffix.as_os_str().is_empty() {
        canonical_ancestor
    } else {
        canonical_ancestor.join(suffix)
    };
    Ok(PreparedWritableTarget {
        canonical_root,
        target,
    })
}

/// Revalidate a prepared target after optional parent creation and return a
/// canonical path. Existing symlinks are resolved; new files are anchored to a
/// canonical parent rather than the original alias path.
fn finalize_writable_target(prepared: &PreparedWritableTarget) -> Result<PathBuf> {
    match fs::symlink_metadata(&prepared.target) {
        Ok(_) => {
            let canonical_target = fs::canonicalize(&prepared.target).map_err(|error| {
                AppError::Api(format!("write target is unavailable or invalid: {error}"))
            })?;
            ensure_canonical_containment(&prepared.canonical_root, &canonical_target, "write")?;
            Ok(canonical_target)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let parent = prepared
                .target
                .parent()
                .ok_or_else(|| AppError::Api("write target has no parent directory".into()))?;
            let file_name = prepared
                .target
                .file_name()
                .ok_or_else(|| AppError::Api("write target has no file name".into()))?;
            let canonical_parent = fs::canonicalize(parent).map_err(|error| {
                AppError::Api(format!("write parent is unavailable or invalid: {error}"))
            })?;
            ensure_canonical_containment(&prepared.canonical_root, &canonical_parent, "write")?;
            Ok(canonical_parent.join(file_name))
        }
        Err(error) => Err(error.into()),
    }
}

/// Write `content` to a project-scoped path, optionally creating parent
/// directories. Returns the resolved absolute path.
pub fn write_file(
    root: &Path,
    requested: &str,
    content: &str,
    create_dirs: bool,
) -> Result<PathBuf> {
    if content.len() > MAX_WRITE_BYTES {
        return Err(AppError::Api(format!(
            "content exceeds {MAX_WRITE_BYTES} bytes"
        )));
    }
    let prepared = prepare_writable_target(root, requested)?;
    if create_dirs {
        if let Some(parent) = prepared.target.parent() {
            fs::create_dir_all(parent)?;
        }
    }
    let path = finalize_writable_target(&prepared)?;
    fs::write(&path, content)?;
    Ok(path)
}

/// Replace `old` with `new` in a project-scoped file. When `replace_all` is
/// false the match must be unique. Returns `(replacements, compact_diff)`.
pub fn patch_file(
    root: &Path,
    requested: &str,
    old: &str,
    new: &str,
    replace_all: bool,
) -> Result<(usize, String)> {
    if old.is_empty() {
        return Err(AppError::Api("old_string must not be empty".into()));
    }
    let prepared = prepare_writable_target(root, requested)?;
    let path = finalize_writable_target(&prepared)?;
    let content = fs::read_to_string(&path)?;
    let count = content.matches(old).count();
    if count == 0 {
        return Err(AppError::Api("old_string was not found in the file".into()));
    }
    if !replace_all && count > 1 {
        return Err(AppError::Api(format!(
            "old_string is not unique ({count} occurrences); add surrounding context or set replace_all"
        )));
    }
    let (updated, replacements) = if replace_all {
        (content.replace(old, new), count)
    } else {
        (content.replacen(old, new, 1), 1)
    };
    let path = finalize_writable_target(&prepared)?;
    fs::write(&path, &updated)?;
    let diff = format!(
        "- {}\n+ {}",
        old.replace('\n', "\\n"),
        new.replace('\n', "\\n")
    );
    Ok((replacements, diff))
}

// ── capability.write_file ─────────────────────────────────────────────────

/// Governed wrapper exposing [`write_file`] as `capability.write_file`.
/// Dangerous and grant-gated: it is not in the default agent profile.
pub struct FileWriteCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl FileWriteCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.write_file",
                ObjectType::Capability,
                "Write File Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.write_file".into(),
                kind: CapabilityKind::Custom("agent_fs".into()),
                name: "Write File".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["path", "content"],
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "File path relative to the project root (or absolute within it)."
                        },
                        "content": {
                            "type": "string",
                            "description": "File content; overwrites any existing file entirely (max 1 MiB)."
                        },
                        "create_dirs": {
                            "type": "boolean",
                            "description": "Create parent directories if missing (default true).",
                            "default": true
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "required": ["bytes_written", "path"],
                    "properties": {
                        "bytes_written": { "type": "integer" },
                        "path": { "type": "string" }
                    }
                }),
                description: "Writes a file within the project root (never inside .git). Dangerous, grant-gated, and not enabled in the default agent profile.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "dangerous",
                    "owner_layer": "service",
                    "owner_path": "service/agent/file_ops",
                    "ui_category": "system",
                    "agent_usable": false,
                    "requires_grant": true,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for FileWriteCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for FileWriteCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for FileWriteCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let requested = match input.payload.get("path").and_then(Value::as_str) {
                Some(value) if !value.is_empty() => value,
                _ => return Err(AppError::Api("write_file requires a 'path'".into())),
            };
            let content = match input.payload.get("content").and_then(Value::as_str) {
                Some(value) => value,
                None => return Err(AppError::Api("write_file requires 'content'".into())),
            };
            let create_dirs = input
                .payload
                .get("create_dirs")
                .and_then(Value::as_bool)
                .unwrap_or(true);

            let root = get_project_root();
            let path = write_file(&root, requested, content, create_dirs)?;
            Ok(CapabilityOutput {
                payload: json!({
                    "bytes_written": content.as_bytes().len(),
                    "path": path.to_string_lossy(),
                }),
                artifacts: vec![],
            })
        })
    }
}

// ── capability.patch_file ─────────────────────────────────────────────────

/// Governed wrapper exposing [`patch_file`] as `capability.patch_file`.
/// Dangerous and grant-gated: it is not in the default agent profile.
pub struct FilePatchCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
}

impl FilePatchCapability {
    pub fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.patch_file",
                ObjectType::Capability,
                "Patch File Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.patch_file".into(),
                kind: CapabilityKind::Custom("agent_fs".into()),
                name: "Patch File".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["path", "old_string", "new_string"],
                    "properties": {
                        "path": {
                            "type": "string",
                            "description": "File path (same scoping rules as write_file)."
                        },
                        "old_string": {
                            "type": "string",
                            "description": "Exact text to find; must be unique unless replace_all is true (max 5000 chars)."
                        },
                        "new_string": {
                            "type": "string",
                            "description": "Replacement text; empty string deletes the match (max 5000 chars)."
                        },
                        "replace_all": {
                            "type": "boolean",
                            "description": "Replace all occurrences instead of requiring a unique match (default false).",
                            "default": false
                        }
                    },
                    "additionalProperties": false
                }),
                output_schema: json!({
                    "type": "object",
                    "required": ["success", "diff", "replacements"],
                    "properties": {
                        "success": { "type": "boolean" },
                        "diff": { "type": "string" },
                        "replacements": { "type": "integer" }
                    }
                }),
                description: "Exact-match find-and-replace within a project file (never inside .git). Dangerous, grant-gated, and not enabled in the default agent profile. Fuzzy matching is a later step.".into(),
                extra: json!({
                    "source": "system.agent",
                    "sensitivity": "dangerous",
                    "owner_layer": "service",
                    "owner_path": "service/agent/file_ops",
                    "ui_category": "system",
                    "agent_usable": false,
                    "requires_grant": true,
                    "execution_model": "sync",
                }),
            },
        }
    }
}

impl Default for FilePatchCapability {
    fn default() -> Self {
        Self::new()
    }
}

impl AppObject for FilePatchCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for FilePatchCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let requested = match input.payload.get("path").and_then(Value::as_str) {
                Some(value) if !value.is_empty() => value,
                _ => return Err(AppError::Api("patch_file requires a 'path'".into())),
            };
            let old = match input.payload.get("old_string").and_then(Value::as_str) {
                Some(value) if !value.is_empty() => value,
                _ => return Err(AppError::Api("patch_file requires 'old_string'".into())),
            };
            let new = match input.payload.get("new_string").and_then(Value::as_str) {
                Some(value) => value,
                None => return Err(AppError::Api("patch_file requires 'new_string'".into())),
            };
            if old.chars().count() > MAX_PATCH_STRING || new.chars().count() > MAX_PATCH_STRING {
                return Err(AppError::Api(format!(
                    "old_string/new_string exceed {MAX_PATCH_STRING} characters"
                )));
            }
            let replace_all = input
                .payload
                .get("replace_all")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let root = get_project_root();
            let (replacements, diff) = patch_file(&root, requested, old, new, replace_all)?;
            Ok(CapabilityOutput {
                payload: json!({
                    "success": true,
                    "diff": diff,
                    "replacements": replacements,
                }),
                artifacts: vec![],
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempTree {
        root: PathBuf,
    }

    impl TempTree {
        fn new() -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("elaina_fs_search_{nanos}_{unique}"));
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn write(&self, rel: &str, body: &str) {
            let path = self.root.join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(path, body).unwrap();
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[cfg(unix)]
    fn try_link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    #[cfg(windows)]
    fn try_link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
        std::os::windows::fs::symlink_dir(target, link)
    }

    #[test]
    fn glob_to_regex_matches_extension() {
        let re = Regex::new(&glob_to_regex("*.rs")).unwrap();
        assert!(re.is_match("main.rs"));
        assert!(!re.is_match("main.py"));
        assert!(!re.is_match("sub/main.rs")); // does not cross separators
    }

    #[test]
    fn resolve_scoped_rejects_parent_traversal() {
        let tree = TempTree::new();
        fs::create_dir_all(tree.root.join("sub/dir")).unwrap();
        assert!(resolve_scoped(&tree.root, "../secret").is_err());
        assert!(resolve_scoped(&tree.root, "sub/../../secret").is_err());
        assert!(resolve_scoped(&tree.root, "sub/dir").is_ok());
    }

    #[test]
    fn resolve_scoped_rejects_absolute_escape() {
        let project = TempTree::new();
        let outside = TempTree::new();
        assert!(resolve_scoped(&project.root, outside.root.to_str().unwrap()).is_err());
    }

    #[test]
    fn excluded_directories_are_case_insensitive_and_not_searchable() {
        let tree = TempTree::new();
        tree.write(".GIT/secret.txt", "do-not-return-this");

        assert!(run_search(
            &tree.root,
            "do-not-return-this",
            SearchTarget::Content,
            ".GIT",
            None,
            50,
            0,
        )
        .is_err());
        let root_result = run_search(
            &tree.root,
            "do-not-return-this",
            SearchTarget::Content,
            ".",
            None,
            50,
            0,
        )
        .unwrap();
        assert_eq!(root_result.total_count, 0);
    }

    #[test]
    fn external_directory_link_cannot_be_searched_or_written_through() {
        let project = TempTree::new();
        let outside = TempTree::new();
        outside.write("secret.txt", "outside-secret");
        let link = project.root.join("linked");
        if try_link_dir(&outside.root, &link).is_err() {
            return;
        }

        assert!(run_search(
            &project.root,
            "outside-secret",
            SearchTarget::Content,
            "linked",
            None,
            50,
            0,
        )
        .is_err());
        let recursive = run_search(
            &project.root,
            "outside-secret",
            SearchTarget::Content,
            ".",
            None,
            50,
            0,
        )
        .unwrap();
        assert_eq!(recursive.total_count, 0);
        assert!(write_file(&project.root, "linked/created.txt", "escape", true).is_err());
        assert!(!outside.root.join("created.txt").exists());
        assert!(patch_file(
            &project.root,
            "linked/secret.txt",
            "outside",
            "changed",
            false,
        )
        .is_err());
        assert_eq!(
            fs::read_to_string(outside.root.join("secret.txt")).unwrap(),
            "outside-secret"
        );
    }

    #[cfg(windows)]
    #[test]
    fn external_windows_junction_cannot_be_searched_or_written_through() {
        use std::process::{Command, Stdio};

        let project = TempTree::new();
        let outside = TempTree::new();
        outside.write("secret.txt", "junction-secret");
        let junction = project.root.join("junction");
        let status = Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&junction)
            .arg(&outside.root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("create Windows junction");
        assert!(status.success(), "mklink /J must create the test junction");

        assert!(run_search(
            &project.root,
            "junction-secret",
            SearchTarget::Content,
            "junction",
            None,
            50,
            0,
        )
        .is_err());
        assert!(write_file(&project.root, "junction/created.txt", "escape", true).is_err());
        assert!(!outside.root.join("created.txt").exists());

        fs::remove_dir(&junction).expect("remove Windows junction");
    }

    #[test]
    fn content_search_finds_matches_with_context() {
        let tree = TempTree::new();
        tree.write("a.txt", "alpha\nbravo TARGET here\ncharlie\n");
        let result = run_search(
            &tree.root,
            "TARGET",
            SearchTarget::Content,
            ".",
            None,
            50,
            1,
        )
        .unwrap();
        assert_eq!(result.total_count, 1);
        assert_eq!(result.matches.len(), 1);
        let m = &result.matches[0];
        assert_eq!(m.line, 2);
        assert!(m.content.contains("TARGET"));
        assert_eq!(m.context_before, vec!["alpha".to_string()]);
        assert_eq!(m.context_after, vec!["charlie".to_string()]);
        assert!(!result.truncated);
    }

    #[test]
    fn content_search_respects_file_glob() {
        let tree = TempTree::new();
        tree.write("keep.rs", "needle\n");
        tree.write("skip.md", "needle\n");
        let result = run_search(
            &tree.root,
            "needle",
            SearchTarget::Content,
            ".",
            Some("*.rs"),
            50,
            0,
        )
        .unwrap();
        assert_eq!(result.total_count, 1);
        assert_eq!(result.matches[0].path, "keep.rs".to_string());
    }

    #[test]
    fn content_search_limit_marks_truncated() {
        let tree = TempTree::new();
        tree.write("many.txt", "hit\nhit\nhit\nhit\n");
        let result = run_search(&tree.root, "hit", SearchTarget::Content, ".", None, 2, 0).unwrap();
        assert_eq!(result.total_count, 4);
        assert_eq!(result.matches.len(), 2);
        assert!(result.truncated);
    }

    #[test]
    fn files_search_matches_names() {
        let tree = TempTree::new();
        tree.write("src/lib.rs", "");
        tree.write("src/main.rs", "");
        tree.write("readme.md", "");
        let result = run_search(&tree.root, "*.rs", SearchTarget::Files, ".", None, 50, 0).unwrap();
        assert_eq!(result.total_count, 2);
        let mut names: Vec<String> = result.matches.iter().map(|m| m.path.clone()).collect();
        names.sort();
        assert_eq!(
            names,
            vec!["src/lib.rs".to_string(), "src/main.rs".to_string()]
        );
    }

    #[test]
    fn invalid_regex_is_reported() {
        let tree = TempTree::new();
        tree.write("a.txt", "x\n");
        let err = run_search(
            &tree.root,
            "(unclosed",
            SearchTarget::Content,
            ".",
            None,
            50,
            0,
        );
        assert!(err.is_err());
    }

    #[test]
    fn write_file_creates_and_writes() {
        let tree = TempTree::new();
        let path = write_file(&tree.root, "sub/out.txt", "hello", true).unwrap();
        assert!(path.starts_with(fs::canonicalize(&tree.root).unwrap()));
        assert_eq!(
            fs::read_to_string(tree.root.join("sub/out.txt")).unwrap(),
            "hello"
        );
    }

    #[test]
    fn write_file_rejects_git_and_parent_escape() {
        let tree = TempTree::new();
        assert!(write_file(&tree.root, ".git/config", "x", true).is_err());
        assert!(write_file(&tree.root, ".GIT/config", "x", true).is_err());
        assert!(write_file(&tree.root, ".Git/config", "x", true).is_err());
        assert!(write_file(&tree.root, "../evil.txt", "x", true).is_err());
    }

    #[test]
    fn search_descriptor_requires_grant_for_project_text_disclosure() {
        let capability = FileSearchCapability::new();
        assert_eq!(capability.descriptor.extra["sensitivity"], "dangerous");
        assert_eq!(capability.descriptor.extra["requires_grant"], true);
        assert_eq!(capability.descriptor.extra["agent_usable"], true);
    }

    #[test]
    fn patch_file_unique_replace() {
        let tree = TempTree::new();
        tree.write("f.txt", "alpha ONE bravo\n");
        let (n, _diff) = patch_file(&tree.root, "f.txt", "ONE", "TWO", false).unwrap();
        assert_eq!(n, 1);
        assert_eq!(
            fs::read_to_string(tree.root.join("f.txt")).unwrap(),
            "alpha TWO bravo\n"
        );
    }

    #[test]
    fn patch_file_non_unique_requires_replace_all() {
        let tree = TempTree::new();
        tree.write("f.txt", "x x x\n");
        assert!(patch_file(&tree.root, "f.txt", "x", "y", false).is_err());
        let (n, _diff) = patch_file(&tree.root, "f.txt", "x", "y", true).unwrap();
        assert_eq!(n, 3);
        assert_eq!(
            fs::read_to_string(tree.root.join("f.txt")).unwrap(),
            "y y y\n"
        );
    }

    #[test]
    fn patch_file_missing_old_string_errors() {
        let tree = TempTree::new();
        tree.write("f.txt", "content\n");
        assert!(patch_file(&tree.root, "f.txt", "absent", "x", false).is_err());
    }
}
