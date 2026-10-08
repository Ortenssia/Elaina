//! Explicit recovery entry point, before bootstrap can seed Workbench catalogs.
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use elaina_core::infra::database::postgres::PostgresDatabase;
use elaina_core::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use elaina_core::infra::loader::{env::load_dotenv, paths::get_project_root};
use elaina_core::service::stardust::backup::restore_backup;

const RESTORE: &str = "--restore-workbench";
const CONFIRM: &str = "--confirm-restore";
const USAGE: &str = "Use --restore-workbench <absolute archive path> --confirm-restore, without other launch arguments.";

#[derive(Debug, PartialEq, Eq)]
pub struct RestoreRequest {
    archive: PathBuf,
}

/// Parse without loading configuration, checking the filesystem or opening a
/// database. Ordinary application arguments remain owned by the normal launcher.
pub fn parse(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<Option<RestoreRequest>, String> {
    let arguments: Vec<_> = arguments.into_iter().collect();
    let restore_requested = arguments.iter().any(|argument| {
        argument == RESTORE
            || argument == CONFIRM
            || argument
                .to_string_lossy()
                .starts_with("--restore-workbench=")
            || argument.to_string_lossy().starts_with("--confirm-restore=")
    });
    if !restore_requested {
        return Ok(None);
    }

    let mut archive = None;
    let mut confirmed = false;
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        if argument == RESTORE {
            if archive.is_some() {
                return Err(format!("{RESTORE} was supplied more than once. {USAGE}"));
            }
            let path = PathBuf::from(arguments.next().ok_or_else(|| USAGE.to_string())?);
            if !path.is_absolute() {
                return Err(format!(
                    "The backup archive must be an absolute path. {USAGE}"
                ));
            }
            // The service's shared API takes UTF-8 paths; never silently replace
            // bytes and restore a different archive on platforms allowing them.
            if path.to_str().is_none() {
                return Err("The backup archive path must be valid UTF-8.".into());
            }
            archive = Some(path);
        } else if argument == CONFIRM {
            if confirmed {
                return Err(format!("{CONFIRM} was supplied more than once. {USAGE}"));
            }
            confirmed = true;
        } else {
            return Err(format!(
                "Restore cannot be combined with other launch arguments. {USAGE}"
            ));
        }
    }
    if !confirmed {
        return Err(format!("Explicit confirmation is required. {USAGE}"));
    }
    let archive = archive.ok_or_else(|| format!("No backup archive was supplied. {USAGE}"))?;
    Ok(Some(RestoreRequest { archive }))
}

/// Open only the configured database and blob store. In particular, do not run
/// bootstrap, seed defaults, or remove data to make the Workbench look empty.
pub fn run(request: RestoreRequest) -> i32 {
    let result = (|| -> elaina_core::Result<String> {
        if !request.archive.is_file() {
            return Err(elaina_core::AppError::Config(
                "The backup archive does not exist or is not a file.".into(),
            ));
        }
        let root = get_project_root();
        load_dotenv(&root.join(".env"));
        let database = Arc::new(PostgresDatabase::from_env()?);
        let repository = PostgresWorkbenchRepository::open(database, &root)?;
        let archive = request.archive.to_str().ok_or_else(|| {
            elaina_core::AppError::Config("The backup archive path must be valid UTF-8.".into())
        })?;
        let report = restore_backup(&repository, archive)?;
        Ok(serde_json::to_string_pretty(&report)?)
    })();
    match result {
        Ok(report) => {
            println!("{report}");
            0
        }
        Err(error) => {
            eprintln!("Workbench restore failed: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive() -> OsString {
        std::env::temp_dir()
            .join("Workbench 恢复 archive.zip")
            .into_os_string()
    }

    #[test]
    fn ordinary_launch_and_smoke_arguments_are_not_recovery_requests() {
        for arguments in [vec![], vec!["--verbose"], vec!["--reliability-smoke"]] {
            assert_eq!(
                parse(arguments.into_iter().map(OsString::from)).unwrap(),
                None
            );
        }
    }

    #[test]
    fn confirmed_absolute_archive_accepts_either_option_order() {
        for arguments in [
            vec![RESTORE.into(), archive(), CONFIRM.into()],
            vec![CONFIRM.into(), RESTORE.into(), archive()],
        ] {
            assert_eq!(
                parse(arguments).unwrap(),
                Some(RestoreRequest {
                    archive: PathBuf::from(archive())
                })
            );
        }
    }

    #[test]
    fn incomplete_requests_do_not_fall_through_to_the_application() {
        for arguments in [
            vec![RESTORE.into()],
            vec![RESTORE.into(), CONFIRM.into()],
            vec![RESTORE.into(), archive()],
            vec![CONFIRM.into()],
            vec![CONFIRM.into(), RESTORE.into()],
        ] {
            assert!(parse(arguments).is_err());
        }
    }

    #[test]
    fn ambiguous_or_conflicting_requests_are_rejected() {
        for extra in [
            vec![RESTORE.into(), archive()],
            vec![CONFIRM.into()],
            vec!["--reliability-smoke".into()],
            vec!["--mcp-fixture-server".into()],
            vec!["--low-memory-sleep".into()],
            vec!["--verbose".into()],
            vec![archive()],
        ] {
            let mut arguments = vec![RESTORE.into(), archive(), CONFIRM.into()];
            arguments.extend(extra);
            assert!(parse(arguments).is_err());
        }
    }

    #[test]
    fn relative_and_empty_archive_paths_are_rejected() {
        for path in ["", "backup.zip", "../backup.zip"] {
            assert!(parse([RESTORE.into(), path.into(), CONFIRM.into()]).is_err());
        }
    }

    #[test]
    fn unsupported_equals_syntax_cannot_start_the_application() {
        for argument in ["--restore-workbench=backup.zip", "--confirm-restore=true"] {
            assert!(parse([argument.into()]).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_archive_paths_are_not_lossily_converted() {
        use std::os::unix::ffi::OsStringExt;
        let path = OsString::from_vec(b"/tmp/backup-\xff.zip".to_vec());
        assert!(parse([RESTORE.into(), path, CONFIRM.into()]).is_err());
    }
}
