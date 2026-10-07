//! Topic fixtures shared by the chat repository tests.

use super::*;
use crate::domain::stardust::workbench::{ChatModelRoute, ChatSettings, ResourceContextSnapshot};

pub(in crate::infra::database::postgres_workbench) const T0: &str = "2026-10-05T00:00:00+00:00";

/// A test schema whose catalog holds the default assistant, which every
/// fixture topic belongs to.
pub(in crate::infra::database::postgres_workbench) fn seeded() -> PostgresWorkbenchRepository {
    let repo = PostgresWorkbenchRepository::new_for_tests().unwrap();
    repo.import_assistant_catalog(&crate::domain::stardust::workspaces::AssistantCatalog::default())
        .unwrap();
    repo
}

pub(in crate::infra::database::postgres_workbench) fn route(model: &str) -> ChatModelRoute {
    ChatModelRoute {
        provider: "fixture".into(),
        model: model.into(),
        thinking_mode: None,
    }
}

pub(in crate::infra::database::postgres_workbench) fn response(id: &str, status: ChatResponseStatus, text: &str) -> ChatResponse {
    ChatResponse {
        id: id.into(),
        route: route(id),
        status,
        text: text.into(),
        error: None,
        seq: 0,
        selected_exchange_id: None,
        usage: None,
        tool_calls: vec![],
    }
}

pub(in crate::infra::database::postgres_workbench) fn exchange(id: &str, parent: Option<&str>, responses: Vec<ChatResponse>) -> ChatExchange {
    ChatExchange {
        id: id.into(),
        input: format!("input of {id}"),
        parent_response_id: parent.map(Into::into),
        context_snapshot: ResourceContextSnapshot::default(),
        languages: None,
        tools: None,
        responses,
        selected_response_id: None,
        created_at: T0.into(),
    }
}

pub(in crate::infra::database::postgres_workbench) fn topic(id: &str, exchanges: Vec<ChatExchange>) -> ChatTopic {
    ChatTopic {
        id: id.into(),
        assistant_id: "default".into(),
        purpose: ChatPurpose::Chat,
        title: format!("Topic {id}"),
        settings: ChatSettings::default(),
        revision: 1,
        created_at: T0.into(),
        updated_at: T0.into(),
        pinned_position: None,
        opened_at: None,
        draft: String::new(),
        selected_root_id: None,
        exchanges,
    }
}

pub(in crate::infra::database::postgres_workbench) fn same(left: &ChatTopic, right: &ChatTopic) {
    assert_eq!(
        serde_json::to_value(left).unwrap(),
        serde_json::to_value(right).unwrap()
    );
}
