use chrono::{DateTime, Utc};
use std::path::{Component, Path, PathBuf};

const ARTIFACTS_DIR: &str = "Artifacts";
const MAX_ARTIFACT_BYTES: u64 = 512 * 1024;
const ALLOWED_KINDS: [&str; 5] = ["note", "web_clip", "drawing", "observation", "draft"];

#[derive(Debug, Clone)]
struct WorldArtifactEntry {
    kind: String,
    title: String,
    relative_path: String,
    modified: Option<DateTime<Utc>>,
}

pub fn write_world_artifact(
    kind: &str,
    title: &str,
    content: &str,
    source_url: Option<&str>,
) -> String {
    match write_world_artifact_in_world(
        &crate::loader::paths::get_elaina_world_dir(),
        kind,
        title,
        content,
        source_url,
    ) {
        Ok(path) => format!(
            "Saved Elaina World artifact to {}. World stores action artifacts; Memora remains the memory home.",
            path
        ),
        Err(error) => format!("Error saving Elaina World artifact: {}", error),
    }
}

pub fn list_world_artifacts(kind: Option<&str>, limit: usize) -> String {
    match list_world_artifacts_in_world(&crate::loader::paths::get_elaina_world_dir(), kind, limit)
    {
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

pub fn read_world_artifact(path: &str) -> String {
    match read_world_artifact_in_world(&crate::loader::paths::get_elaina_world_dir(), path) {
        Ok(content) => content,
        Err(error) => format!("Error reading Elaina World artifact: {}", error),
    }
}

fn write_world_artifact_in_world(
    world_dir: &Path,
    kind: &str,
    title: &str,
    content: &str,
    source_url: Option<&str>,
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
    let file_stem = format!(
        "{}_{}",
        now.format("%Y%m%d_%H%M%S"),
        sanitize_title_for_file(title)
    );
    let path = unique_artifact_path(&kind_dir, &file_stem);
    let body = render_artifact_markdown(&kind, title, content, source_url.as_deref(), now);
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
            if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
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

fn unique_artifact_path(kind_dir: &Path, file_stem: &str) -> PathBuf {
    let mut path = kind_dir.join(format!("{}.md", file_stem));
    let mut counter = 1;
    while path.exists() {
        path = kind_dir.join(format!("{}_{}.md", file_stem, counter));
        counter += 1;
    }
    path
}

fn read_artifact_title(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    content
        .lines()
        .find_map(|line| line.strip_prefix("# ").map(str::trim))
        .filter(|title| !title.is_empty())
        .map(str::to_string)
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
        )
        .expect("write artifact");

        assert!(relative_path.starts_with("Artifacts/web_clip/"));
        let content = read_world_artifact_in_world(&world_dir, &relative_path).expect("read");
        assert!(content.contains("# Example Page"));
        assert!(content.contains("Kind: web_clip"));
        assert!(content.contains("Source: https://example.com/page"));
    }

    #[test]
    fn rejects_unknown_or_path_like_kind() {
        let world_dir = test_world_dir("kind");
        let error = write_world_artifact_in_world(&world_dir, "../note", "Title", "Body", None)
            .expect_err("reject traversal-like kind");
        assert!(error.contains("kind must be one of"));
    }

    #[test]
    fn list_artifacts_formats_relative_paths() {
        let world_dir = test_world_dir("list");
        write_world_artifact_in_world(&world_dir, "note", "First Note", "Body", None)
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
        write_world_artifact_in_world(&world_dir, "note", "Safe", "Body", None)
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
        let first = write_world_artifact_in_world(&world_dir, "draft", "Same", "First", None)
            .expect("first write");
        let second = write_world_artifact_in_world(&world_dir, "draft", "Same", "Second", None)
            .expect("second write");

        assert_ne!(first, second);
        assert!(read_world_artifact_in_world(&world_dir, &first)
            .expect("read first")
            .contains("First"));
        assert!(read_world_artifact_in_world(&world_dir, &second)
            .expect("read second")
            .contains("Second"));
    }
}
