//! End-to-end integration tests for the social account agent pipeline.
//!
//! These tests exercise the full Rust-side flow without requiring
//! a GUI, QQ sandbox credentials, or network access. They use an
//! isolated PostgreSQL schema and a real AppRuntime instance.

#[cfg(test)]
mod e2e_tests {
    use crate::infra::database::postgres_activity::PostgresActivityRepository;
    use crate::infra::database::postgres_memory::PostgresMemoryRepository;
    use crate::infra::database::MemoryRepo;
    use crate::interface::command::{
        validate_mobile_settings_write_action, CommandKind, MobileCommandEnvelope,
    };
    use crate::interface::protocol::default_protocol_version;
    use crate::interface::social_account::{
        ConnectorPolicy, ConnectorRateLimits, ConnectorStatus, ConversationType, DraftStatus,
        ExternalVisibility, OutboundPolicy, SocialAccessMode, SocialApprovalKind,
        SocialAuditAction, SocialAuditEntry, SocialCommandCategory, SocialDraftAudit,
        SocialEventRisk, SocialInboundEvent, SocialMemoryPolicy, SocialOutboundDraft,
        SocialSlashCommand, DEFAULT_INBOX_MAX_EVENTS,
    };
    use crate::runtime::AppRuntime;
    use std::sync::Arc;

    const TEST_AUTH_TOKEN: &str = "test-social-token";

    /// Build a minimal AppRuntime backed by an isolated PostgreSQL schema.
    fn make_runtime() -> AppRuntime {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let activity_store = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
        let repo: Arc<dyn MemoryRepo> = repo;
        let (event_bus, _rx) = crate::interface::bus::EventBus::new(128);
        let vfs_mount = Arc::new(crate::infra::vfs::VfsMount::new());
        let config = Default::default();
        let root = std::env::temp_dir().join(format!(
            "elaina_social_account_test_{}",
            crate::interface::new_protocol_id("root")
        ));
        AppRuntime::new_with_root(config, repo, event_bus, vfs_mount, &root, activity_store)
    }

    // ── DTO round-trip tests ───────────────────────────────────────────

    #[test]
    fn social_slash_command_to_category_mapping() {
        assert_eq!(
            SocialSlashCommand::Elaina.to_command_category(),
            Some(SocialCommandCategory::Dialogue)
        );
        assert_eq!(
            SocialSlashCommand::Coding.to_command_category(),
            Some(SocialCommandCategory::CodingStart)
        );
        assert_eq!(
            SocialSlashCommand::Status.to_command_category(),
            Some(SocialCommandCategory::CodingStatus)
        );
        assert_eq!(
            SocialSlashCommand::Approve.to_command_category(),
            Some(SocialCommandCategory::CodingApprove)
        );
        assert_eq!(
            SocialSlashCommand::Cancel.to_command_category(),
            Some(SocialCommandCategory::CodingCancel)
        );
        // Informational commands have no category
        assert_eq!(SocialSlashCommand::Reject.to_command_category(), None);
        assert_eq!(SocialSlashCommand::Diff.to_command_category(), None);
        assert_eq!(SocialSlashCommand::Help.to_command_category(), None);
    }

    // ── Mobile command validation tests ─────────────────────────────────

    // ── End-to-end pipeline tests ──────────────────────────────────────

    #[test]
    fn full_pipeline_connector_policy_save_and_read() {
        let runtime = make_runtime();

        // Save connector policy
        let policy = ConnectorPolicy {
            connector_id: "qq_bot_elaina_lab".into(),
            platform: "qq".into(),
            enabled: true,
            access_mode: SocialAccessMode::ObserveOnly,
            allowed_senders: vec!["user_test".into()],
            allowed_conversations: vec!["group_test".into()],
            allowed_commands: vec![
                SocialCommandCategory::Dialogue,
                SocialCommandCategory::CodingStart,
                SocialCommandCategory::CodingStatus,
                SocialCommandCategory::CodingApprove,
                SocialCommandCategory::CodingCancel,
            ],
            outbound_policy: OutboundPolicy::DraftExternalMessages,
            memory_policy: SocialMemoryPolicy::NoLongTermMemoryWithoutOptIn,
            rate_limits: ConnectorRateLimits::default(),
        };

        runtime.repo.save_social_connector_policy(&policy).unwrap();

        // Read back
        let loaded = runtime
            .repo
            .get_social_connector_policy("qq_bot_elaina_lab")
            .unwrap()
            .expect("Policy should exist");
        assert_eq!(loaded.connector_id, "qq_bot_elaina_lab");
        assert_eq!(loaded.platform, "qq");
        assert!(loaded.enabled);
        assert_eq!(loaded.allowed_senders, vec!["user_test"]);
        assert_eq!(
            loaded.memory_policy,
            SocialMemoryPolicy::NoLongTermMemoryWithoutOptIn
        );

        // List connector ids
        let ids = runtime.repo.list_social_connector_ids().unwrap();
        assert!(ids.contains(&"qq_bot_elaina_lab".to_string()));
    }

    #[test]
    fn full_pipeline_draft_lifecycle() {
        let runtime = make_runtime();

        // Setup minimal policy
        let policy = ConnectorPolicy {
            connector_id: "qq_bot_elaina_lab".into(),
            platform: "qq".into(),
            enabled: true,
            access_mode: SocialAccessMode::ObserveOnly,
            allowed_senders: vec![],
            allowed_conversations: vec![],
            allowed_commands: vec![SocialCommandCategory::Dialogue],
            outbound_policy: OutboundPolicy::DraftExternalMessages,
            memory_policy: SocialMemoryPolicy::NoLongTermMemoryWithoutOptIn,
            rate_limits: ConnectorRateLimits::default(),
        };
        runtime.repo.save_social_connector_policy(&policy).unwrap();

        // Create a draft
        let draft = SocialOutboundDraft {
            draft_id: "social_draft_test_001".into(),
            platform: "qq".into(),
            connector_id: "qq_bot_elaina_lab".into(),
            conversation_id: "group_test".into(),
            reply_to_event_id: Some("qq_evt_test_001".into()),
            text: "已创建 coding plan，等待审批。".into(),
            visibility: ExternalVisibility::Group,
            requires_approval: true,
            approval_kind: Some(SocialApprovalKind::SocialSendMessage),
            expires_at: None,
            audit: SocialDraftAudit {
                reason: "External group reply".into(),
                policy: "ask_before_external_send".into(),
            },
            status: DraftStatus::Pending,
        };

        runtime.repo.save_social_draft(&draft).unwrap();

        // Verify it's there and pending
        let loaded = runtime
            .repo
            .get_social_draft("social_draft_test_001")
            .unwrap()
            .expect("Draft should exist");
        assert_eq!(loaded.status, DraftStatus::Pending);

        // Approve it
        let mut approved = loaded.clone();
        approved.status = DraftStatus::Approved;
        runtime.repo.save_social_draft(&approved).unwrap();

        let reloaded = runtime
            .repo
            .get_social_draft("social_draft_test_001")
            .unwrap()
            .unwrap();
        assert_eq!(reloaded.status, DraftStatus::Approved);

        // Send it
        let mut sent = reloaded.clone();
        sent.status = DraftStatus::Sent;
        runtime.repo.save_social_draft(&sent).unwrap();

        let final_draft = runtime
            .repo
            .get_social_draft("social_draft_test_001")
            .unwrap()
            .unwrap();
        assert_eq!(final_draft.status, DraftStatus::Sent);

        // List drafts
        let drafts = runtime
            .repo
            .list_social_drafts("qq_bot_elaina_lab")
            .unwrap();
        assert_eq!(drafts.len(), 1);
    }

    #[test]
    fn full_pipeline_audit_trail() {
        let runtime = make_runtime();

        let entry = SocialAuditEntry {
            audit_id: "social_audit_test_001".into(),
            connector_id: "qq_bot_elaina_lab".into(),
            platform: "qq".into(),
            action: SocialAuditAction::EventReceived,
            conversation_id: Some("group_test".into()),
            sender_id: Some("user_test".into()),
            reference_id: Some("qq_evt_test_001".into()),
            created_at: "2026-06-03T00:00:00Z".into(),
            reason: "Inbound event received".into(),
            extra: serde_json::Value::Null,
        };

        runtime.repo.save_social_audit_entry(&entry).unwrap();

        let audit = runtime.repo.list_social_audit("qq_bot_elaina_lab").unwrap();
        assert_eq!(audit.len(), 1);
        assert_eq!(audit[0].action, SocialAuditAction::EventReceived);
        assert_eq!(audit[0].reason, "Inbound event received");

        let count = runtime
            .repo
            .count_social_audit("qq_bot_elaina_lab")
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn delete_connector_cleans_up_related_data() {
        let runtime = make_runtime();

        // Setup policy + status
        let policy = ConnectorPolicy {
            connector_id: "qq_temp_conn".into(),
            platform: "qq".into(),
            enabled: true,
            access_mode: SocialAccessMode::ObserveOnly,
            allowed_senders: vec![],
            allowed_conversations: vec![],
            allowed_commands: vec![],
            outbound_policy: OutboundPolicy::default(),
            memory_policy: SocialMemoryPolicy::default(),
            rate_limits: ConnectorRateLimits::default(),
        };
        runtime.repo.save_social_connector_policy(&policy).unwrap();

        let status = ConnectorStatus {
            connector_id: "qq_temp_conn".into(),
            platform: "qq".into(),
            running: false,
            enabled: false,
            access_mode: SocialAccessMode::ObserveOnly,
            last_connected_at: None,
            last_event_at: None,
            events_received: 0,
            commands_dispatched: 0,
            outbound_sent: 0,
            error: None,
        };
        runtime.repo.save_social_connector_status(&status).unwrap();

        // Ingest an event to create inbox + audit data
        let event = SocialInboundEvent {
            schema_version: 1,
            event_id: "qq_temp_event".into(),
            platform: "qq".into(),
            connector_id: "qq_temp_conn".into(),
            account_id: "1904112861".into(),
            conversation_id: "dm_test".into(),
            conversation_type: ConversationType::Dm,
            sender_id: "user_temp".into(),
            sender_display: "".into(),
            text: "/status".into(),
            attachments: vec![],
            received_at: chrono::Utc::now(),
            raw_ref: None,
            risk: SocialEventRisk::default(),
        };
        runtime.repo.save_social_inbox_event(&event).unwrap();

        // Delete the connector
        runtime.repo.purge_social_inbox("qq_temp_conn").unwrap();
        runtime.repo.purge_social_drafts("qq_temp_conn").unwrap();
        runtime
            .repo
            .delete_social_connector("qq_temp_conn")
            .unwrap();

        // Verify cleanup
        let policy_after = runtime
            .repo
            .get_social_connector_policy("qq_temp_conn")
            .unwrap();
        assert!(policy_after.is_none());

        let status_after = runtime
            .repo
            .get_social_connector_status("qq_temp_conn")
            .unwrap();
        assert!(status_after.is_none());

        let inbox_after = runtime.repo.count_social_inbox("qq_temp_conn").unwrap();
        assert_eq!(inbox_after, 0);
    }

}
