use super::*;

struct Fixture {
    root: PathBuf,
    area: GitArea,
    source: PathBuf,
    identity: GitIdentity,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A repository on `main` with one committed file, and an isolated area.
async fn fixture() -> Fixture {
    let root = std::env::temp_dir().join(crate::interface::new_protocol_id("hub_git"));
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let area = GitArea {
        control: root.join("control"),
        worktrees: root.join("worktrees"),
        user_config: false,
    };
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    git(
        &area,
        &source,
        &["init", "--quiet", "--initial-branch=main"],
    )
    .await
    .unwrap();
    std::fs::write(source.join("tracked.txt"), "base\n").unwrap();
    std::fs::write(source.join(".gitignore"), "ignored.log\n").unwrap();
    let fixture = Fixture {
        identity: GitIdentity {
            name: "Hub Fixture".into(),
            email: "fixture@example.invalid".into(),
        },
        root,
        area,
        source,
    };
    commit(&fixture, &fixture.source, "base").await;
    fixture
}

async fn commit(fixture: &Fixture, directory: &Path, message: &str) {
    git(&fixture.area, directory, &["add", "-A"]).await.unwrap();
    git(
        &fixture.area,
        directory,
        &[
            "-c",
            "user.name=Hub Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            message,
        ],
    )
    .await
    .unwrap();
}

async fn prepared(fixture: &Fixture, id: &str, base: &str) -> Prepared {
    prepare(
        &fixture.area,
        fixture.source.to_str().unwrap(),
        id,
        Some(base),
        &format!("stardust/hub/{id}"),
    )
    .await
    .unwrap()
}

async fn head(fixture: &Fixture, reference: &str) -> String {
    git(&fixture.area, &fixture.source, &["rev-parse", reference])
        .await
        .unwrap()
        .trim()
        .to_owned()
}

#[test]
fn display_paths_cannot_be_ids() {
    for id in ["../source", ".", "x/y", "x\\y", ""] {
        assert!(checked_id(id).is_err())
    }
    assert!(checked_id("hub_run_123").is_ok());
}

#[tokio::test]
async fn git_scope_is_exact_and_hooks_are_off() {
    let fixture = fixture().await;
    let exact = exact_git_directory(&fixture.source).unwrap();
    let command = git_command(&fixture.area, &fixture.source).unwrap();
    let args: Vec<_> = command.as_std().get_args().collect();
    assert!(args[1].to_string_lossy().starts_with("core.hooksPath="));
    assert_eq!(args[3], OsStr::new(&format!("safe.directory={exact}")));
    let env =
        scoped_git_environment(&fixture.root.join("native-control"), &fixture.source).unwrap();
    assert_eq!(env["GIT_CONFIG_VALUE_0"], exact);
    assert!(std::fs::read(&env["GIT_CONFIG_GLOBAL"]).unwrap().is_empty());
    let user = GitArea {
        user_config: true,
        ..fixture.area.clone()
    };
    let command = git_command(&user, &fixture.source).unwrap();
    assert!(!command
        .as_std()
        .get_envs()
        .any(|(key, _)| key == "GIT_CONFIG_GLOBAL"));
}

#[tokio::test]
async fn worktrees_are_owned_verified_and_removed() {
    let fixture = fixture().await;
    std::fs::write(fixture.source.join("tracked.txt"), "source draft\n").unwrap();
    let run = prepared(&fixture, "run_one", "main").await;
    assert_eq!(
        std::fs::read_to_string(run.worktree.join("tracked.txt")).unwrap(),
        "base\n"
    );
    assert_eq!(
        std::fs::read_to_string(fixture.source.join("tracked.txt")).unwrap(),
        "source draft\n",
        "the source checkout is untouched"
    );
    verify(&fixture.area, &run).await.unwrap();
    let forged = Prepared {
        worktree: run.source_root.clone(),
        ..run.clone()
    };
    assert!(verify(&fixture.area, &forged).await.is_err());
    assert!(prepare(
        &fixture.area,
        fixture.source.to_str().unwrap(),
        "run_one",
        Some("main"),
        "stardust/hub/again"
    )
    .await
    .is_err());
    remove(&fixture.area, &fixture.source, &run.worktree, &run.branch)
        .await
        .unwrap();
    assert!(!run.worktree.exists());
    assert!(git(
        &fixture.area,
        &fixture.source,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "refs/heads/stardust/hub/run_one"
        ]
    )
    .await
    .is_err());
    assert!(
        remove(&fixture.area, &fixture.source, &fixture.source, "main")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn snapshots_hold_all_work_without_touching_the_workers_index() {
    let fixture = fixture().await;
    let run = prepared(&fixture, "run_snap", "main").await;
    let empty = snapshot(
        &fixture.area,
        &run.worktree,
        &run.base_commit,
        "hub",
        &fixture.identity,
    )
    .await
    .unwrap();
    assert_eq!(
        empty,
        Snapshot {
            commit: None,
            diff: DiffStat::default()
        }
    );
    std::fs::write(run.worktree.join("tracked.txt"), "base\nchanged\n").unwrap();
    std::fs::write(run.worktree.join("new.txt"), "one\ntwo\n").unwrap();
    std::fs::write(run.worktree.join("ignored.log"), "noise\n").unwrap();
    let taken = snapshot(
        &fixture.area,
        &run.worktree,
        &run.base_commit,
        "hub",
        &fixture.identity,
    )
    .await
    .unwrap();
    assert_eq!(
        taken.diff,
        DiffStat {
            files: 2,
            insertions: 3,
            deletions: 0
        }
    );
    let commit = taken.commit.unwrap();
    let files = git(
        &fixture.area,
        &run.worktree,
        &["ls-tree", "-r", "--name-only", &commit],
    )
    .await
    .unwrap();
    assert!(files.contains("new.txt") && !files.contains("ignored.log"));
    let status = git(&fixture.area, &run.worktree, &["status", "--porcelain"])
        .await
        .unwrap();
    assert!(
        status.contains(" M tracked.txt") && status.contains("?? new.txt"),
        "{status}"
    );
    assert_eq!(
        git(&fixture.area, &run.worktree, &["rev-parse", "HEAD"])
            .await
            .unwrap()
            .trim(),
        run.base_commit,
        "the worker's branch did not move"
    );
}

#[tokio::test]
async fn merges_squash_into_a_checked_out_branch_and_keep_local_work() {
    let fixture = fixture().await;
    let run = prepared(&fixture, "run_merge", "main").await;
    std::fs::write(run.worktree.join("feature.txt"), "feature\n").unwrap();
    commit(&fixture, &run.worktree, "worker commit one").await;
    std::fs::write(run.worktree.join("feature.txt"), "feature\nmore\n").unwrap();
    let taken = snapshot(
        &fixture.area,
        &run.worktree,
        &run.base_commit,
        "hub",
        &fixture.identity,
    )
    .await
    .unwrap();
    std::fs::write(fixture.source.join("tracked.txt"), "local edit\n").unwrap();
    let tip = head(&fixture, "main").await;
    let merged = merge(
        &fixture.area,
        &fixture.source,
        "main",
        taken.commit.as_ref().unwrap(),
        "Add the feature",
        &fixture.identity,
    )
    .await
    .unwrap();
    let MergeOutcome::Merged { commit } = merged else {
        panic!("expected a merge, got {merged:?}")
    };
    assert_eq!(head(&fixture, "main").await, commit);
    assert_eq!(head(&fixture, "main^").await, tip, "one squash commit");
    assert_eq!(
        std::fs::read_to_string(fixture.source.join("feature.txt")).unwrap(),
        "feature\nmore\n"
    );
    assert_eq!(
        std::fs::read_to_string(fixture.source.join("tracked.txt")).unwrap(),
        "local edit\n",
        "unrelated local work stays"
    );
    let message = git(
        &fixture.area,
        &fixture.source,
        &["log", "-1", "--format=%s|%an"],
    )
    .await
    .unwrap();
    assert_eq!(message.trim(), "Add the feature|Hub Fixture");
    assert_eq!(
        merge(
            &fixture.area,
            &fixture.source,
            "main",
            taken.commit.as_ref().unwrap(),
            "again",
            &fixture.identity
        )
        .await
        .unwrap(),
        MergeOutcome::NothingToMerge
    );
}

#[tokio::test]
async fn merges_refuse_to_overwrite_local_changes() {
    let fixture = fixture().await;
    let run = prepared(&fixture, "run_dirty", "main").await;
    std::fs::write(run.worktree.join("tracked.txt"), "worker\n").unwrap();
    let taken = snapshot(
        &fixture.area,
        &run.worktree,
        &run.base_commit,
        "hub",
        &fixture.identity,
    )
    .await
    .unwrap();
    std::fs::write(
        fixture.source.join("tracked.txt"),
        "uncommitted user edit\n",
    )
    .unwrap();
    let tip = head(&fixture, "main").await;
    assert!(merge(
        &fixture.area,
        &fixture.source,
        "main",
        taken.commit.as_ref().unwrap(),
        "x",
        &fixture.identity
    )
    .await
    .is_err());
    assert_eq!(head(&fixture, "main").await, tip);
    assert_eq!(
        std::fs::read_to_string(fixture.source.join("tracked.txt")).unwrap(),
        "uncommitted user edit\n"
    );
}

#[tokio::test]
async fn conflicts_are_reported_and_change_nothing() {
    let fixture = fixture().await;
    let run = prepared(&fixture, "run_conflict", "main").await;
    std::fs::write(run.worktree.join("tracked.txt"), "worker version\n").unwrap();
    let taken = snapshot(
        &fixture.area,
        &run.worktree,
        &run.base_commit,
        "hub",
        &fixture.identity,
    )
    .await
    .unwrap();
    std::fs::write(fixture.source.join("tracked.txt"), "main version\n").unwrap();
    commit(&fixture, &fixture.source.clone(), "main moved").await;
    let tip = head(&fixture, "main").await;
    let outcome = merge(
        &fixture.area,
        &fixture.source,
        "main",
        taken.commit.as_ref().unwrap(),
        "x",
        &fixture.identity,
    )
    .await
    .unwrap();
    assert_eq!(
        outcome,
        MergeOutcome::Conflicts {
            files: vec!["tracked.txt".into()]
        }
    );
    assert_eq!(head(&fixture, "main").await, tip);
}

#[tokio::test]
async fn branches_not_checked_out_move_by_compare_and_swap() {
    let fixture = fixture().await;
    git(&fixture.area, &fixture.source, &["branch", "develop"])
        .await
        .unwrap();
    let run = prepared(&fixture, "run_develop", "develop").await;
    std::fs::write(run.worktree.join("develop.txt"), "d\n").unwrap();
    let taken = snapshot(
        &fixture.area,
        &run.worktree,
        &run.base_commit,
        "hub",
        &fixture.identity,
    )
    .await
    .unwrap();
    let main = head(&fixture, "main").await;
    let MergeOutcome::Merged { commit } = merge(
        &fixture.area,
        &fixture.source,
        "develop",
        taken.commit.as_ref().unwrap(),
        "Develop work",
        &fixture.identity,
    )
    .await
    .unwrap() else {
        panic!("expected a merge")
    };
    assert_eq!(head(&fixture, "develop").await, commit);
    assert_eq!(head(&fixture, "main").await, main);
    assert!(
        !fixture.source.join("develop.txt").exists(),
        "no checkout changed"
    );
    assert!(
        merge(
            &fixture.area,
            &fixture.source,
            "HEAD~1",
            &commit,
            "x",
            &fixture.identity
        )
        .await
        .is_err(),
        "only branches are merge targets"
    );
}
