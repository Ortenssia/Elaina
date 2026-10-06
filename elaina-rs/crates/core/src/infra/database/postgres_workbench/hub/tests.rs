use super::*;
use crate::domain::stardust::hub::{
    HubInboxOption, HubInboxRequest, HubNativeRequestId, HubRunResult, HubToolOutcome, HubWorktree,
    MAX_TOOL_EVENT_BYTES,
};

fn draft() -> HubTaskDraft {
    HubTaskDraft {
        title: "修复登录".into(),
        goal: "Fix the login bug".into(),
        repository: "/repo".into(),
        base_ref: "main".into(),
        acceptance: vec!["cargo test".into()],
    }
}

fn conflict_code(result: Result<impl std::fmt::Debug>) -> String {
    match result {
        Err(AppError::Conflict { code, .. }) => code,
        other => panic!("expected a conflict, got {other:?}"),
    }
}

/// Moves a queued run into a running turn of process `generation`.
fn start(repo: &PostgresWorkbenchRepository, run_id: &str, generation: &str, turn: &str) -> HubRun {
    repo.update_hub_run(run_id, None, |run| {
        run.status = HubRunStatus::Starting;
        Ok(())
    })
    .unwrap();
    repo.update_hub_run(run_id, None, |run| {
        run.status = HubRunStatus::Running;
        run.worktree = Some(HubWorktree {
            path: "/worktrees/run".into(),
            branch: "hub/run".into(),
            base_commit: "abc123".into(),
        });
        run.native_session_id = Some("native-1".into());
        run.process_generation = Some(generation.into());
        run.current_turn_id = Some(turn.into());
        Ok(())
    })
    .unwrap()
}

fn settle(repo: &PostgresWorkbenchRepository, run_id: &str) -> HubRun {
    repo.update_hub_run(run_id, None, |run| {
        run.status = HubRunStatus::Settled;
        run.result = Some(HubRunResult {
            summary: "Fixed".into(),
            diff: None,
            acceptance: vec![],
        });
        Ok(())
    })
    .unwrap()
}

#[test]
fn tasks_and_runs_follow_the_state_machine() {
    let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
    let task = repo.create_hub_task("task_1", &draft()).unwrap();
    assert_eq!(task.revision, 1);
    assert_eq!(
        conflict_code(repo.create_hub_task("task_1", &draft())),
        "WORKBENCH_HUB_TASK_EXISTS"
    );
    assert!(repo.create_hub_task("bad id", &draft()).is_err());
    assert_eq!(
        repo.hub_task("task_1").unwrap().status,
        HubTaskStatus::Queued
    );

    let run = repo.create_hub_run("task_1", "run_1", "pi", None).unwrap();
    assert_eq!(
        (run.attempt, run.status, run.seq),
        (1, HubRunStatus::Queued, 0)
    );
    assert_eq!(
        conflict_code(repo.create_hub_run("task_1", "run_x", "pi", None)),
        "WORKBENCH_HUB_RUN_ACTIVE"
    );
    assert_eq!(
        conflict_code(repo.update_hub_run("run_1", None, |run| {
            run.status = HubRunStatus::Settled;
            Ok(())
        })),
        "WORKBENCH_HUB_RUN_STATE"
    );
    assert_eq!(
        conflict_code(repo.update_hub_run("run_1", Some(9), |_| Ok(()))),
        "WORKBENCH_HUB_RUN_STALE"
    );
    assert!(
        repo.update_hub_run("run_1", None, |run| {
            run.status = HubRunStatus::Failed;
            Ok(())
        })
        .is_err(),
        "a failed run needs its error"
    );
    assert!(
        repo.update_hub_run("run_1", None, |run| {
            run.attempt = 5;
            Ok(())
        })
        .is_err(),
        "identity stays"
    );

    let running = start(&repo, "run_1", "gen_1", "turn_1");
    assert_eq!(running.revision, 3);
    assert_eq!(
        repo.hub_task("task_1").unwrap().status,
        HubTaskStatus::Running
    );
    settle(&repo, "run_1");
    let overview = repo.hub_task("task_1").unwrap();
    assert_eq!(overview.status, HubTaskStatus::Review);
    assert_eq!(
        overview.latest_run.unwrap().result.unwrap().summary,
        "Fixed"
    );

    // A follow-up turn runs the settled run again.
    repo.update_hub_run("run_1", None, |run| {
        run.status = HubRunStatus::Running;
        run.current_turn_id = Some("turn_2".into());
        Ok(())
    })
    .unwrap();
    settle(&repo, "run_1");

    // A second attempt resumes the first one's native session.
    let second = repo
        .create_hub_run("task_1", "run_2", "pi", Some("run_1"))
        .unwrap();
    assert_eq!(
        (second.attempt, second.resume_of.as_deref()),
        (2, Some("run_1"))
    );
    assert_eq!(
        conflict_code(repo.update_hub_run("run_1", None, |run| {
            run.status = HubRunStatus::Running;
            Ok(())
        })),
        "WORKBENCH_HUB_RUN_STATE",
        "only the latest run continues"
    );
    let cancelled = repo
        .update_hub_run("run_2", Some(1), |run| {
            run.status = HubRunStatus::Cancelled;
            Ok(())
        })
        .unwrap();
    assert!(cancelled.ended_at.is_some());
    assert_eq!(
        repo.hub_task("task_1").unwrap().status,
        HubTaskStatus::Stopped
    );
    assert_eq!(
        conflict_code(repo.update_hub_run("run_2", None, |_| Ok(()))),
        "WORKBENCH_HUB_RUN_STATE",
        "ended runs never change"
    );
    assert_eq!(
        repo.hub_runs("task_1")
            .unwrap()
            .iter()
            .map(|run| run.id.as_str())
            .collect::<Vec<_>>(),
        ["run_1", "run_2"]
    );

    // Done names the settled run that was merged.
    let revision = repo.hub_task("task_1").unwrap().task.revision;
    assert_eq!(
        conflict_code(repo.close_hub_task(
            "task_1",
            revision,
            HubTaskClosure::Done,
            Some(HubMerge {
                run_id: "run_2".into(),
                commit: "def456".into(),
                merged_at: "now".into(),
            }),
        )),
        "WORKBENCH_HUB_MERGE_RUN"
    );
    assert_eq!(
        conflict_code(repo.delete_hub_task("task_1", revision)),
        "WORKBENCH_HUB_TASK_OPEN"
    );
    let done = repo
        .close_hub_task(
            "task_1",
            revision,
            HubTaskClosure::Done,
            Some(HubMerge {
                run_id: "run_1".into(),
                commit: "def456".into(),
                merged_at: "now".into(),
            }),
        )
        .unwrap();
    assert_eq!(done.status, HubTaskStatus::Done);
    assert_eq!(done.task.merged.unwrap().run_id, "run_1");
    assert_eq!(
        conflict_code(repo.create_hub_run("task_1", "run_3", "pi", None)),
        "WORKBENCH_HUB_TASK_CLOSED"
    );
    assert_eq!(
        conflict_code(repo.update_hub_run("run_1", None, |run| {
            run.status = HubRunStatus::Running;
            Ok(())
        })),
        "WORKBENCH_HUB_RUN_STATE",
        "a closed task's runs stay settled"
    );

    repo.create_hub_task("task_2", &draft()).unwrap();
    let listed = repo.hub_tasks().unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].task.id, "task_2", "most recently active first");
    assert_eq!(listed[1].latest_run.as_ref().unwrap().id, "run_2");

    repo.append_hub_run_events(
        "run_1",
        vec![(None, HubRunEventKind::Prompt { text: "go".into() })],
    )
    .unwrap();
    repo.delete_hub_task("task_1", revision + 1).unwrap();
    assert!(matches!(
        repo.hub_task("task_1"),
        Err(AppError::NotFound(_))
    ));
    assert!(matches!(repo.hub_run("run_1"), Err(AppError::NotFound(_))));
    assert!(repo.hub_run_events("run_1", 0, 10).unwrap().is_empty());
}

#[test]
fn transcripts_coalesce_text_and_stop_at_their_limit() {
    let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
    repo.create_hub_task("task_1", &draft()).unwrap();
    repo.create_hub_run("task_1", "run_1", "pi", None).unwrap();
    let turn = Some("turn_1".to_owned());
    let text = |text: &str| HubRunEventKind::Text { text: text.into() };
    let written = repo
        .append_hub_run_events(
            "run_1",
            vec![
                (
                    turn.clone(),
                    HubRunEventKind::Prompt {
                        text: "Fix it".into(),
                    },
                ),
                (turn.clone(), text("Hel")),
                (turn.clone(), text("lo")),
            ],
        )
        .unwrap();
    assert_eq!(written.len(), 2);
    assert_eq!(written[1].event, text("Hello"));
    let more = repo
        .append_hub_run_events("run_1", vec![(turn.clone(), text("!"))])
        .unwrap();
    assert_eq!((more[0].seq, more[0].event.clone()), (2, text("Hello!")));
    repo.append_hub_run_events(
        "run_1",
        vec![
            (
                turn.clone(),
                HubRunEventKind::ToolStart {
                    call_id: "c1".into(),
                    tool: "edit".into(),
                    input: "x".repeat(MAX_TOOL_EVENT_BYTES + 10),
                },
            ),
            (turn.clone(), text("after the tool")),
            (Some("turn_2".into()), text("next turn")),
        ],
    )
    .unwrap();
    let events = repo.hub_run_events("run_1", 0, 100).unwrap();
    assert_eq!(
        events.iter().map(|event| event.seq).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5]
    );
    let HubRunEventKind::ToolStart { input, .. } = &events[2].event else {
        panic!("tool start expected")
    };
    assert_eq!(input.len(), MAX_TOOL_EVENT_BYTES);
    assert_eq!(events[3].event, text("after the tool"));
    assert_eq!(repo.hub_run_events("run_1", 3, 1).unwrap()[0].seq, 4);
    assert!(repo
        .append_hub_run_events("run_1", vec![(Some("bad turn".into()), text("x"))])
        .is_err());

    // Fill the transcript: one marker, later text dropped, terminal events kept.
    let chunk = "y".repeat(MAX_TEXT_EVENT_BYTES);
    let batch = (0..70)
        .map(|i| (Some(format!("fill_{i}")), text(&chunk)))
        .collect();
    repo.append_hub_run_events("run_1", batch).unwrap();
    repo.append_hub_run_events(
        "run_1",
        vec![
            (turn.clone(), text("dropped")),
            (
                turn.clone(),
                HubRunEventKind::Settled {
                    stop_reason: Some("end_turn".into()),
                },
            ),
        ],
    )
    .unwrap();
    let run = repo.hub_run("run_1").unwrap();
    assert!(run.truncated);
    let mut all = Vec::new();
    let mut after = 0;
    loop {
        let page = repo
            .hub_run_events("run_1", after, MAX_RUN_EVENT_PAGE)
            .unwrap();
        let Some(last) = page.last() else { break };
        after = last.seq;
        all.extend(page);
    }
    assert_eq!(all.last().unwrap().seq, run.seq);
    assert_eq!(
        all.iter()
            .filter(|event| event.event == HubRunEventKind::Truncated)
            .count(),
        1
    );
    assert!(!all.iter().any(|event| event.event == text("dropped")));
    assert!(matches!(
        all.last().unwrap().event,
        HubRunEventKind::Settled { .. }
    ));
    let stored: u64 = all
        .iter()
        .map(|event| serde_json::to_string(&event.event).unwrap().len() as u64)
        .sum();
    assert!(stored <= run.log_bytes && run.log_bytes < MAX_RUN_LOG_BYTES + 4096);
}

fn item(id: &str, request: i64, generation: &str, turn: &str) -> HubInboxDraft {
    HubInboxDraft {
        id: id.into(),
        run_id: "run_1".into(),
        turn_id: turn.into(),
        process_generation: generation.into(),
        request_id: HubNativeRequestId::Integer(request),
        kind: HubInboxKind::Permission,
        request: HubInboxRequest {
            title: "Edit src/lib.rs".into(),
            detail: "+ fn fixed() {}".into(),
            options: vec![
                HubInboxOption {
                    id: "allow".into(),
                    name: "Allow".into(),
                    kind: "allow_once".into(),
                },
                HubInboxOption {
                    id: "reject".into(),
                    name: "Reject".into(),
                    kind: "reject_once".into(),
                },
            ],
            allow_text: false,
        },
    }
}

fn allow() -> HubInboxAnswer {
    HubInboxAnswer {
        option_id: Some("allow".into()),
        text: None,
    }
}

#[test]
fn answers_bind_to_the_exact_request() {
    let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
    repo.create_hub_task("task_1", &draft()).unwrap();
    repo.create_hub_run("task_1", "run_1", "pi", None).unwrap();
    assert_eq!(
        conflict_code(repo.open_hub_inbox_item(&item("i0", 0, "gen_1", "turn_1"))),
        "WORKBENCH_HUB_STALE_REQUEST",
        "a queued run asks nothing"
    );
    start(&repo, "run_1", "gen_1", "turn_1");
    for (stale, why) in [
        (item("i0", 0, "gen_0", "turn_1"), "another process"),
        (item("i0", 0, "gen_1", "turn_0"), "another turn"),
    ] {
        assert_eq!(
            conflict_code(repo.open_hub_inbox_item(&stale)),
            "WORKBENCH_HUB_STALE_REQUEST",
            "{why}"
        );
    }

    let (first, run, events) = repo
        .open_hub_inbox_item(&item("i1", 1, "gen_1", "turn_1"))
        .unwrap();
    assert_eq!(
        (first.status, first.task_id.as_str()),
        (HubInboxStatus::Pending, "task_1")
    );
    assert_eq!(run.status, HubRunStatus::Waiting);
    assert_eq!(
        events[0].event,
        HubRunEventKind::Inbox {
            item_id: "i1".into(),
            item_kind: HubInboxKind::Permission
        }
    );
    assert_eq!(
        repo.hub_task("task_1").unwrap().status,
        HubTaskStatus::NeedsInput
    );
    assert_eq!(
        conflict_code(repo.open_hub_inbox_item(&item("i9", 1, "gen_1", "turn_1"))),
        "WORKBENCH_HUB_INBOX_EXISTS",
        "a request id is recorded once per process"
    );
    repo.open_hub_inbox_item(&item("i2", 2, "gen_1", "turn_1"))
        .unwrap();
    assert_eq!(repo.pending_hub_inbox().unwrap().len(), 2);

    for (revision, generation, answer, why) in [
        (2, "gen_1", allow(), "stale revision"),
        (1, "gen_0", allow(), "another process"),
        (
            1,
            "gen_1",
            HubInboxAnswer {
                option_id: Some("maybe".into()),
                text: None,
            },
            "an option it did not offer",
        ),
        (
            1,
            "gen_1",
            HubInboxAnswer {
                option_id: None,
                text: Some("sure".into()),
            },
            "text it does not accept",
        ),
    ] {
        assert_eq!(
            conflict_code(repo.answer_hub_inbox_item("i1", revision, generation, &answer)),
            "WORKBENCH_HUB_STALE_ANSWER",
            "{why}"
        );
    }
    let (answered, run) = repo
        .answer_hub_inbox_item("i1", 1, "gen_1", &allow())
        .unwrap();
    assert_eq!(
        (answered.status, answered.revision),
        (HubInboxStatus::Answered, 2)
    );
    assert_eq!(answered.answer.unwrap(), allow());
    assert_eq!(run.status, HubRunStatus::Waiting, "i2 is still pending");
    assert_eq!(
        conflict_code(repo.answer_hub_inbox_item("i1", 2, "gen_1", &allow())),
        "WORKBENCH_HUB_STALE_ANSWER",
        "answered once"
    );
    let (_, run) = repo
        .answer_hub_inbox_item("i2", 1, "gen_1", &allow())
        .unwrap();
    assert_eq!(run.status, HubRunStatus::Running);
    let undelivered = repo.mark_hub_inbox_undelivered("i2").unwrap();
    assert_eq!(undelivered.status, HubInboxStatus::DeliveryFailed);
    assert!(repo.mark_hub_inbox_undelivered("i2").is_err());

    // Leaving `waiting` expires what is still pending.
    repo.open_hub_inbox_item(&item("i3", 3, "gen_1", "turn_1"))
        .unwrap();
    repo.update_hub_run("run_1", None, |run| {
        run.status = HubRunStatus::Cancelled;
        Ok(())
    })
    .unwrap();
    assert_eq!(
        conflict_code(repo.answer_hub_inbox_item("i3", 1, "gen_1", &allow())),
        "WORKBENCH_HUB_STALE_ANSWER"
    );
    let items = repo.hub_run_inbox("run_1").unwrap();
    assert_eq!(
        items.iter().map(|item| item.status).collect::<Vec<_>>(),
        [
            HubInboxStatus::Answered,
            HubInboxStatus::DeliveryFailed,
            HubInboxStatus::Expired
        ]
    );
    assert!(items[2].settled_at.is_some());
    assert!(repo.pending_hub_inbox().unwrap().is_empty());
}

#[test]
fn recovery_interrupts_active_runs_without_replay() {
    let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
    for task in ["task_1", "task_2", "task_3"] {
        repo.create_hub_task(task, &draft()).unwrap();
    }
    repo.create_hub_run("task_1", "run_1", "pi", None).unwrap();
    start(&repo, "run_1", "gen_1", "turn_1");
    repo.open_hub_inbox_item(&item("i1", 1, "gen_1", "turn_1"))
        .unwrap();
    repo.create_hub_run("task_2", "run_2", "pi", None).unwrap();
    repo.create_hub_run("task_3", "run_3", "pi", None).unwrap();
    start(&repo, "run_3", "gen_3", "turn_1");
    settle(&repo, "run_3");
    repo.append_hub_run_events(
        "run_3",
        vec![(
            None,
            HubRunEventKind::ToolEnd {
                call_id: "c".into(),
                outcome: HubToolOutcome::Unknown,
                output: String::new(),
            },
        )],
    )
    .unwrap();

    let recovery = repo.recover_hub("应用重启，运行已中断").unwrap();
    assert_eq!(
        recovery,
        HubRecovery {
            interrupted_runs: 2,
            expired_items: 1
        }
    );
    for id in ["run_1", "run_2"] {
        let run = repo.hub_run(id).unwrap();
        assert_eq!(run.status, HubRunStatus::Interrupted);
        assert_eq!(run.error.as_deref(), Some("应用重启，运行已中断"));
        assert!(run.process_generation.is_none() && run.ended_at.is_some());
    }
    assert_eq!(
        repo.hub_run("run_1").unwrap().native_session_id.as_deref(),
        Some("native-1")
    );
    let settled = repo.hub_run("run_3").unwrap();
    assert_eq!(settled.status, HubRunStatus::Settled);
    assert!(settled.process_generation.is_none());
    assert_eq!(settled.seq, 1);
    assert_eq!(
        repo.hub_task("task_1").unwrap().status,
        HubTaskStatus::Stopped
    );
    assert_eq!(
        repo.hub_task("task_3").unwrap().status,
        HubTaskStatus::Review
    );
    assert!(repo.pending_hub_inbox().unwrap().is_empty());
    assert_eq!(
        repo.recover_hub("again").unwrap(),
        HubRecovery {
            interrupted_runs: 0,
            expired_items: 0
        }
    );
    // The interrupted run's session can be resumed by a new attempt.
    let resumed = repo
        .create_hub_run("task_1", "run_4", "pi", Some("run_1"))
        .unwrap();
    assert_eq!(resumed.attempt, 2);
}
