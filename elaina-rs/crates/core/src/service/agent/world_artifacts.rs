use chrono::{DateTime, Utc};
use std::path::{Component, Path, PathBuf};

const ARTIFACTS_DIR: &str = "Artifacts";
const MAX_ARTIFACT_BYTES: u64 = 512 * 1024;
const ALLOWED_KINDS: [&str; 6] = [
    "note",
    "web_clip",
    "drawing",
    "observation",
    "draft",
    "diary",
];

#[derive(Debug, Clone)]
struct WorldArtifactEntry {
    kind: String,
    title: String,
    relative_path: String,
    modified: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
struct WorldArtifactSearchHit {
    entry: WorldArtifactEntry,
    snippet: String,
}

#[derive(Debug, Clone, Copy)]
enum ArtifactFormat {
    Markdown,
    Html,
}

impl ArtifactFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
        }
    }
}

pub fn write_world_artifact(
    kind: &str,
    title: &str,
    content: &str,
    source_url: Option<&str>,
) -> String {
    match write_world_artifact_in_world(
        &crate::infra::loader::paths::get_elaina_world_dir(),
        kind,
        title,
        content,
        source_url,
        None,
    ) {
        Ok(path) => format!(
            "Saved Elaina World artifact to {}. World stores action artifacts; Memora remains the memory home.",
            path
        ),
        Err(error) => format!("Error saving Elaina World artifact: {}", error),
    }
}

pub fn write_world_artifact_record(
    kind: &str,
    title: &str,
    content: &str,
    source_url: Option<&str>,
    custom_filestem: Option<&str>,
) -> Result<String, String> {
    write_world_artifact_in_world(
        &crate::infra::loader::paths::get_elaina_world_dir(),
        kind,
        title,
        content,
        source_url,
        custom_filestem,
    )
}

pub fn write_world_html_artifact_record(
    kind: &str,
    title: &str,
    content: &str,
    custom_filestem: Option<&str>,
) -> Result<String, String> {
    write_world_artifact_in_world_with_format(
        &crate::infra::loader::paths::get_elaina_world_dir(),
        kind,
        title,
        content,
        None,
        custom_filestem,
        ArtifactFormat::Html,
    )
}

pub fn list_world_artifacts(kind: Option<&str>, limit: usize) -> String {
    match list_world_artifacts_in_world(
        &crate::infra::loader::paths::get_elaina_world_dir(),
        kind,
        limit,
    ) {
        Ok(entries) => {
            if entries.is_empty() {
                return "No Elaina World artifacts found under Characters/Elaina/World/Artifacts."
                    .to_string();
            }

            let mut lines = vec!["Elaina World Artifacts (newest first):".to_string()];
            for (index, entry) in entries.iter().enumerate() {
                let modified = entry
                    .modified
                    .map(|time| time.to_rfc3339())
                    .unwrap_or_else(|| "unknown".to_string());
                lines.push(format!(
                    "{}: [{}] {}\n   path: {}\n   modified: {}",
                    index, entry.kind, entry.title, entry.relative_path, modified
                ));
            }
            lines.join("\n")
        }
        Err(error) => format!("Error listing Elaina World artifacts: {}", error),
    }
}

pub fn search_world_artifacts(query: &str, kind: Option<&str>, limit: usize) -> String {
    match search_world_artifacts_in_world(
        &crate::infra::loader::paths::get_elaina_world_dir(),
        query,
        kind,
        limit,
    ) {
        Ok(hits) => {
            if hits.is_empty() {
                return "No matching Elaina World artifacts found.".to_string();
            }

            let mut lines = vec!["Elaina World Artifact Search Results:".to_string()];
            for (index, hit) in hits.iter().enumerate() {
                let modified = hit
                    .entry
                    .modified
                    .map(|time| time.to_rfc3339())
                    .unwrap_or_else(|| "unknown".to_string());
                lines.push(format!(
                    "{}: [{}] {}\n   path: {}\n   modified: {}\n   match: {}",
                    index,
                    hit.entry.kind,
                    hit.entry.title,
                    hit.entry.relative_path,
                    modified,
                    hit.snippet
                ));
            }
            lines.join("\n")
        }
        Err(error) => format!("Error searching Elaina World artifacts: {}", error),
    }
}

pub fn build_world_artifact_context(
    payload: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    build_world_artifact_context_in_world(
        &crate::infra::loader::paths::get_elaina_world_dir(),
        payload,
    )
}

pub fn read_world_artifact(path: &str) -> String {
    match read_world_artifact_in_world(&crate::infra::loader::paths::get_elaina_world_dir(), path) {
        Ok(content) => content,
        Err(error) => format!("Error reading Elaina World artifact: {}", error),
    }
}

fn build_world_artifact_context_in_world(
    world_dir: &Path,
    payload: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let limit = payload
        .get("limit")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(10) as usize;
    let kind = payload.get("kind").and_then(serde_json::Value::as_str);
    let query = payload.get("query").and_then(serde_json::Value::as_str);
    let paths = artifact_paths_from_payload(payload);

    let artifacts = if !paths.is_empty() {
        paths
            .iter()
            .take(limit.clamp(1, 100))
            .map(|path| {
                let content = read_world_artifact_in_world(world_dir, path)?;
                Ok(serde_json::json!({
                    "path": path,
                    "kind": kind_from_artifact_path(path),
                    "title": title_from_artifact(&content),
                    "content": content,
                }))
            })
            .collect::<Result<Vec<_>, String>>()?
    } else if let Some(query) = query.filter(|query| !query.trim().is_empty()) {
        search_world_artifacts_in_world(world_dir, query, kind, limit)?
            .into_iter()
            .map(|hit| {
                serde_json::json!({
                    "path": hit.entry.relative_path,
                    "kind": hit.entry.kind,
                    "title": hit.entry.title,
                    "snippet": hit.snippet,
                    "modified": hit.entry.modified.map(|time| time.to_rfc3339()),
                })
            })
            .collect()
    } else {
        list_world_artifacts_in_world(world_dir, kind, limit)?
            .into_iter()
            .map(|entry| {
                serde_json::json!({
                    "path": entry.relative_path,
                    "kind": entry.kind,
                    "title": entry.title,
                    "modified": entry.modified.map(|time| time.to_rfc3339()),
                })
            })
            .collect()
    };

    Ok(serde_json::json!({
        "version": "elaina.world.artifact-context.v1",
        "storage_root": "Characters/Elaina/World/Artifacts",
        "query": query,
        "kind": kind,
        "limit": limit.clamp(1, 100),
        "artifacts": artifacts,
        "memory_boundary": "Memora remains the memory home; World artifact context reads only action-created files.",
    }))
}

fn write_world_artifact_in_world(
    world_dir: &Path,
    kind: &str,
    title: &str,
    content: &str,
    source_url: Option<&str>,
    custom_filestem: Option<&str>,
) -> Result<String, String> {
    write_world_artifact_in_world_with_format(
        world_dir,
        kind,
        title,
        content,
        source_url,
        custom_filestem,
        ArtifactFormat::Markdown,
    )
}

fn write_world_artifact_in_world_with_format(
    world_dir: &Path,
    kind: &str,
    title: &str,
    content: &str,
    source_url: Option<&str>,
    custom_filestem: Option<&str>,
    format: ArtifactFormat,
) -> Result<String, String> {
    let kind = normalize_kind(kind)?;
    let title = title.trim();
    if title.is_empty() {
        return Err("title cannot be empty".to_string());
    }

    let content = content.trim();
    if content.is_empty() {
        return Err("content cannot be empty".to_string());
    }

    let source_url = source_url
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(validate_source_url)
        .transpose()?;

    let artifacts_root = world_dir.join(ARTIFACTS_DIR);
    let kind_dir = artifacts_root.join(&kind);
    std::fs::create_dir_all(&kind_dir)
        .map_err(|error| format!("failed to create artifact directory: {}", error))?;

    let now = Utc::now();
    let file_stem = if let Some(stem) = custom_filestem.filter(|s| !s.is_empty()) {
        stem.to_string()
    } else {
        format!(
            "{}_{}",
            now.format("%Y%m%d_%H%M%S"),
            sanitize_title_for_file(title)
        )
    };
    let path = unique_artifact_path(&kind_dir, &file_stem, format.extension());
    let body = match format {
        ArtifactFormat::Markdown => {
            render_artifact_markdown(&kind, title, content, source_url.as_deref(), now)
        }
        ArtifactFormat::Html => render_artifact_html(&kind, title, content, now)?,
    };
    std::fs::write(&path, body)
        .map_err(|error| format!("failed to write artifact file: {}", error))?;

    relative_artifact_path(world_dir, &path)
}

fn list_world_artifacts_in_world(
    world_dir: &Path,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<WorldArtifactEntry>, String> {
    let artifacts_root = world_dir.join(ARTIFACTS_DIR);
    if !artifacts_root.exists() {
        return Ok(Vec::new());
    }

    let kinds = match kind {
        Some(kind) if !kind.trim().is_empty() => vec![normalize_kind(kind)?],
        _ => ALLOWED_KINDS.iter().map(|kind| kind.to_string()).collect(),
    };

    let mut entries = Vec::new();
    for kind in kinds {
        let kind_dir = artifacts_root.join(&kind);
        if !kind_dir.exists() {
            continue;
        }
        let read_dir = std::fs::read_dir(&kind_dir)
            .map_err(|error| format!("failed to read {}: {}", kind_dir.display(), error))?;
        for entry in read_dir.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if !is_supported_artifact_file(&path) {
                continue;
            }

            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            let modified = metadata.modified().ok().map(DateTime::<Utc>::from);
            let title = read_artifact_title(&path).unwrap_or_else(|| {
                path.file_stem()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| "untitled".to_string())
            });
            let relative_path = relative_artifact_path(world_dir, &path)?;
            entries.push(WorldArtifactEntry {
                kind: kind.clone(),
                title,
                relative_path,
                modified,
            });
        }
    }

    entries.sort_by(|left, right| right.modified.cmp(&left.modified));
    entries.truncate(limit.clamp(1, 100));
    Ok(entries)
}

fn search_world_artifacts_in_world(
    world_dir: &Path,
    query: &str,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<WorldArtifactSearchHit>, String> {
    let query_terms = normalize_search_terms(query);
    if query_terms.is_empty() {
        return Err("query cannot be empty".to_string());
    }

    let entries = list_world_artifacts_in_world(world_dir, kind, 100)?;
    let artifacts_root = world_dir.join(ARTIFACTS_DIR);
    let artifacts_root = if artifacts_root.exists() {
        artifacts_root
            .canonicalize()
            .map_err(|error| format!("failed to resolve artifact root: {}", error))?
    } else {
        return Ok(Vec::new());
    };

    let mut hits = Vec::new();
    for entry in entries {
        let path = artifacts_root.join(strip_artifacts_prefix(&entry.relative_path));
        let resolved = match path.canonicalize() {
            Ok(path) if path.starts_with(&artifacts_root) => path,
            _ => continue,
        };
        let metadata = match std::fs::metadata(&resolved) {
            Ok(metadata) if metadata.len() <= MAX_ARTIFACT_BYTES => metadata,
            _ => continue,
        };
        if !metadata.is_file() {
            continue;
        }
        let content = match std::fs::read_to_string(&resolved) {
            Ok(content) => content,
            Err(_) => continue,
        };
        let haystack = content.to_ascii_lowercase();
        if query_terms.iter().all(|term| haystack.contains(term)) {
            hits.push(WorldArtifactSearchHit {
                entry,
                snippet: build_search_snippet(&content, &query_terms),
            });
        }
    }

    hits.truncate(limit.clamp(1, 100));
    Ok(hits)
}

fn read_world_artifact_in_world(world_dir: &Path, path: &str) -> Result<String, String> {
    let artifacts_root = world_dir.join(ARTIFACTS_DIR);
    let artifacts_root = artifacts_root
        .canonicalize()
        .map_err(|_| "Characters/Elaina/World/Artifacts does not exist yet".to_string())?;

    let raw_path = PathBuf::from(path.trim());
    if raw_path.as_os_str().is_empty() {
        return Err("path cannot be empty".to_string());
    }

    let candidate = if raw_path.is_absolute() {
        raw_path
    } else if first_component_is(&raw_path, ARTIFACTS_DIR) {
        world_dir.join(raw_path)
    } else {
        artifacts_root.join(raw_path)
    };

    let resolved = candidate
        .canonicalize()
        .map_err(|error| format!("artifact path is invalid or missing: {}", error))?;
    if !resolved.starts_with(&artifacts_root) {
        return Err("artifact path escapes Characters/Elaina/World/Artifacts".to_string());
    }
    if !resolved.is_file() {
        return Err("artifact path is not a file".to_string());
    }

    let metadata = std::fs::metadata(&resolved)
        .map_err(|error| format!("failed to inspect artifact file: {}", error))?;
    if metadata.len() > MAX_ARTIFACT_BYTES {
        return Err(format!(
            "artifact is too large to read through the agent tool ({} bytes)",
            metadata.len()
        ));
    }

    std::fs::read_to_string(&resolved)
        .map_err(|error| format!("failed to read artifact file: {}", error))
}

fn normalize_search_terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|term| term.trim().to_ascii_lowercase())
        .filter(|term| !term.is_empty())
        .take(8)
        .collect()
}

fn build_search_snippet(content: &str, terms: &[String]) -> String {
    let lower = content.to_ascii_lowercase();
    let first_index = terms
        .iter()
        .filter_map(|term| lower.find(term))
        .min()
        .unwrap_or(0);
    let start = lower
        .get(..first_index)
        .map(|prefix| prefix.chars().count())
        .unwrap_or(0)
        .saturating_sub(40);
    let snippet = content
        .chars()
        .skip(start)
        .take(220)
        .collect::<String>()
        .replace(['\r', '\n'], " ");
    snippet.trim().to_string()
}

fn strip_artifacts_prefix(relative_path: &str) -> PathBuf {
    let path = PathBuf::from(relative_path);
    if first_component_is(&path, ARTIFACTS_DIR) {
        path.components().skip(1).collect()
    } else {
        path
    }
}

fn artifact_paths_from_payload(payload: &serde_json::Value) -> Vec<String> {
    let mut paths = Vec::new();
    for key in ["paths", "world_artifact_paths"] {
        if let Some(items) = payload.get(key).and_then(serde_json::Value::as_array) {
            for path in items.iter().filter_map(serde_json::Value::as_str) {
                push_artifact_path(&mut paths, path);
            }
        }
    }
    if let Some(items) = payload
        .get("artifacts")
        .or_else(|| payload.get("world_artifacts"))
        .and_then(serde_json::Value::as_array)
    {
        for item in items {
            match item {
                serde_json::Value::String(path) => push_artifact_path(&mut paths, path),
                serde_json::Value::Object(map) => {
                    if let Some(path) = map.get("path").and_then(serde_json::Value::as_str) {
                        push_artifact_path(&mut paths, path);
                    }
                }
                _ => {}
            }
        }
    }
    paths
}

fn push_artifact_path(paths: &mut Vec<String>, path: &str) {
    let path = path.trim();
    if !path.is_empty() && !paths.iter().any(|existing| existing == path) {
        paths.push(path.to_string());
    }
}

fn kind_from_artifact_path(path: &str) -> Option<String> {
    let path = PathBuf::from(path);
    let mut components = path.components();
    match components.next() {
        Some(Component::Normal(first))
            if first
                .to_str()
                .is_some_and(|value| value.eq_ignore_ascii_case(ARTIFACTS_DIR)) =>
        {
            components.next().and_then(|component| match component {
                Component::Normal(value) => value.to_str().map(ToString::to_string),
                _ => None,
            })
        }
        Some(Component::Normal(first)) => first.to_str().map(ToString::to_string),
        _ => None,
    }
}

fn title_from_artifact(content: &str) -> Option<String> {
    let markdown_title = content
        .lines()
        .find_map(|line| line.strip_prefix("# ").map(str::trim))
        .filter(|title| !title.is_empty())
        .map(ToString::to_string);
    markdown_title.or_else(|| {
        let start = content.find("<title>")? + "<title>".len();
        let end = content[start..].find("</title>")? + start;
        let title = content[start..end].trim();
        (!title.is_empty()).then(|| title.to_string())
    })
}

fn normalize_kind(kind: &str) -> Result<String, String> {
    let normalized = kind.trim().to_ascii_lowercase().replace('-', "_");
    if ALLOWED_KINDS.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(format!("kind must be one of: {}", ALLOWED_KINDS.join(", ")))
    }
}

fn validate_source_url(url: &str) -> Result<String, String> {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        Ok(url.to_string())
    } else {
        Err("source_url must be http or https when provided".to_string())
    }
}

fn sanitize_title_for_file(title: &str) -> String {
    let mut slug = String::new();
    let mut last_was_dash = false;
    for character in title.chars() {
        let next = if character.is_ascii_alphanumeric() {
            last_was_dash = false;
            Some(character.to_ascii_lowercase())
        } else if character == '_' || character == '-' || character.is_whitespace() {
            if last_was_dash {
                None
            } else {
                last_was_dash = true;
                Some('-')
            }
        } else {
            None
        };

        if let Some(character) = next {
            slug.push(character);
        }
        if slug.len() >= 48 {
            break;
        }
    }

    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "artifact".to_string()
    } else {
        slug.to_string()
    }
}

fn render_artifact_markdown(
    kind: &str,
    title: &str,
    content: &str,
    source_url: Option<&str>,
    created_at: DateTime<Utc>,
) -> String {
    let mut body = format!(
        "# {}\n\nKind: {}\nCreated: {}\n",
        title,
        kind,
        created_at.to_rfc3339()
    );
    if let Some(source_url) = source_url {
        body.push_str(&format!("Source: {}\n", source_url));
    }
    body.push('\n');
    body.push_str(content);
    body.push('\n');
    body
}

fn render_artifact_html(
    kind: &str,
    title: &str,
    content: &str,
    created_at: DateTime<Utc>,
) -> Result<String, String> {
    let head_end = content
        .find("<head>")
        .map(|index| index + "<head>".len())
        .ok_or_else(|| "HTML artifact must contain a <head> element".to_string())?;
    let metadata = format!(
        "\n<meta name=\"elaina-artifact-kind\" content=\"{}\">\n<meta name=\"elaina-artifact-title\" content=\"{}\">\n<meta name=\"elaina-artifact-created-at\" content=\"{}\">",
        escape_html_attribute(kind),
        escape_html_attribute(title),
        created_at.to_rfc3339(),
    );
    let mut body = content.to_string();
    body.insert_str(head_end, &metadata);
    body.push('\n');
    Ok(body)
}

fn escape_html_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn unique_artifact_path(kind_dir: &Path, file_stem: &str, extension: &str) -> PathBuf {
    let mut path = kind_dir.join(format!("{}.{}", file_stem, extension));
    let mut counter = 1;
    while path.exists() {
        path = kind_dir.join(format!("{}_{}.{}", file_stem, counter, extension));
        counter += 1;
    }
    path
}

fn is_supported_artifact_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("md" | "html")
    )
}

fn read_artifact_title(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    title_from_artifact(&content)
}

fn relative_artifact_path(world_dir: &Path, path: &Path) -> Result<String, String> {
    path.strip_prefix(world_dir)
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        .map_err(|_| "artifact path is outside Elaina World".to_string())
}

fn first_component_is(path: &Path, expected: &str) -> bool {
    path.components()
        .next()
        .is_some_and(|component| match component {
            Component::Normal(value) => value
                .to_str()
                .is_some_and(|value| value.eq_ignore_ascii_case(expected)),
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_world_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "elaina_world_artifacts_{}_{}",
            label,
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&path).expect("create test world dir");
        path
    }

    #[test]
    fn writes_artifact_under_world_artifacts() {
        let world_dir = test_world_dir("write");
        let relative_path = write_world_artifact_in_world(
            &world_dir,
            "web-clip",
            "Example Page",
            "Captured passage.",
            Some("https://example.com/page"),
            None,
        )
        .expect("write artifact");

        assert!(relative_path.starts_with("Artifacts/web_clip/"));
        let content = read_world_artifact_in_world(&world_dir, &relative_path).expect("read");
        assert!(content.contains("# Example Page"));
        assert!(content.contains("Kind: web_clip"));
        assert!(content.contains("Source: https://example.com/page"));
    }

    #[test]
    fn writes_and_lists_valid_html_artifact() {
        let world_dir = test_world_dir("html");
        let relative_path = write_world_artifact_in_world_with_format(
            &world_dir,
            "diary",
            "Elaina's Diary",
            "<!DOCTYPE html><html><head><title>Diary Day 1</title></head><body>Story</body></html>",
            None,
            Some("魔女の日記Day1"),
            ArtifactFormat::Html,
        )
        .expect("write HTML artifact");

        assert!(relative_path.ends_with("魔女の日記Day1.html"));
        let content = read_world_artifact_in_world(&world_dir, &relative_path).expect("read");
        assert!(content.starts_with("<!DOCTYPE html>"));
        assert!(content.contains("elaina-artifact-created-at"));
        assert!(!content.starts_with("# "));

        let entries = list_world_artifacts_in_world(&world_dir, Some("diary"), 20).expect("list");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Diary Day 1");
    }

    #[test]
    fn rejects_unknown_or_path_like_kind() {
        let world_dir = test_world_dir("kind");
        let error =
            write_world_artifact_in_world(&world_dir, "../note", "Title", "Body", None, None)
                .expect_err("reject traversal-like kind");
        assert!(error.contains("kind must be one of"));
    }

    #[test]
    fn list_artifacts_formats_relative_paths() {
        let world_dir = test_world_dir("list");
        write_world_artifact_in_world(&world_dir, "note", "First Note", "Body", None, None)
            .expect("write note");
        let entries = list_world_artifacts_in_world(&world_dir, Some("note"), 20).expect("list");

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, "note");
        assert_eq!(entries[0].title, "First Note");
        assert!(entries[0].relative_path.starts_with("Artifacts/note/"));
    }

    #[test]
    fn read_artifact_rejects_path_escape() {
        let world_dir = test_world_dir("escape");
        write_world_artifact_in_world(&world_dir, "note", "Safe", "Body", None, None)
            .expect("write note");
        let outside = world_dir.join("outside_elaina_artifact.md");
        std::fs::write(&outside, "outside").expect("write outside");

        let error = read_world_artifact_in_world(&world_dir, "../outside_elaina_artifact.md")
            .expect_err("read must reject escaping the World artifact root");
        assert!(error.contains("escapes"));
    }

    #[test]
    fn repeated_writes_do_not_overwrite_existing_artifact() {
        let world_dir = test_world_dir("collision");
        let first = write_world_artifact_in_world(&world_dir, "draft", "Same", "First", None, None)
            .expect("first write");
        let second =
            write_world_artifact_in_world(&world_dir, "draft", "Same", "Second", None, None)
                .expect("second write");

        assert_ne!(first, second);
        assert!(read_world_artifact_in_world(&world_dir, &first)
            .expect("read first")
            .contains("First"));
        assert!(read_world_artifact_in_world(&world_dir, &second)
            .expect("read second")
            .contains("Second"));
    }

    #[test]
    fn search_artifacts_matches_all_query_terms() {
        let world_dir = test_world_dir("search");
        write_world_artifact_in_world(
            &world_dir,
            "observation",
            "Rendered Page",
            "The browser captured a moonlit interface with a clear violet action panel.",
            None,
            None,
        )
        .expect("write matching artifact");
        write_world_artifact_in_world(
            &world_dir,
            "observation",
            "Other Page",
            "The browser captured a plain settings panel.",
            None,
            None,
        )
        .expect("write nonmatching artifact");

        let hits = search_world_artifacts_in_world(&world_dir, "moonlit violet", None, 10)
            .expect("search artifacts");

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entry.title, "Rendered Page");
        assert!(hits[0].snippet.contains("moonlit interface"));
    }

    #[test]
    fn search_artifacts_respects_kind_filter() {
        let world_dir = test_world_dir("kind-search");
        write_world_artifact_in_world(&world_dir, "note", "Note", "shared keyword", None, None)
            .expect("write note");
        write_world_artifact_in_world(&world_dir, "draft", "Draft", "shared keyword", None, None)
            .expect("write draft");

        let hits = search_world_artifacts_in_world(&world_dir, "shared", Some("draft"), 10)
            .expect("search artifacts");

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entry.kind, "draft");
    }

    #[test]
    fn artifact_context_reads_explicit_paths() {
        let world_dir = test_world_dir("context-paths");
        let path = write_world_artifact_in_world(
            &world_dir,
            "web_clip",
            "Context Page",
            "Saved page body",
            Some("https://example.com"),
            None,
        )
        .expect("write artifact");

        let context = build_world_artifact_context_in_world(
            &world_dir,
            &serde_json::json!({ "artifacts": [{ "path": path }] }),
        )
        .expect("build context");

        assert_eq!(context["version"], "elaina.world.artifact-context.v1");
        assert_eq!(context["artifacts"][0]["title"], "Context Page");
        assert!(context["artifacts"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Saved page body"));
    }

    #[test]
    fn artifact_context_searches_query_without_reading_memora() {
        let world_dir = test_world_dir("context-search");
        write_world_artifact_in_world(
            &world_dir,
            "note",
            "Searchable Note",
            "An action-created World note about citrine weather.",
            None,
            None,
        )
        .expect("write artifact");

        let context = build_world_artifact_context_in_world(
            &world_dir,
            &serde_json::json!({ "query": "citrine", "kind": "note" }),
        )
        .expect("build context");

        assert_eq!(context["artifacts"][0]["kind"], "note");
        assert!(context["memory_boundary"]
            .as_str()
            .unwrap()
            .contains("Memora"));
    }
}
