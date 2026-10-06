//! Where a new input continues in a topic's tree, and the history it carries.
use super::chat::missing;
use crate::domain::stardust::workbench::{
    ChatExchange, ChatResponseStatus, ChatSendRequest, ChatTopic,
};
use crate::{AppError, Result};
use std::collections::HashSet;

/// The response a new exchange continues, or `None` for a first exchange. An
/// explicit parent must be a completed response; editing makes a sibling of
/// the edited exchange; otherwise the input continues the active path.
pub(super) fn resolve_parent(topic: &ChatTopic, request: &ChatSendRequest) -> Result<Option<String>> {
    match (
        request.parent_response_id.as_deref(),
        request.edit_exchange_id.as_deref(),
    ) {
        (Some(_), Some(_)) => Err(AppError::Parse(
            "Continue a response or edit an exchange, not both".into(),
        )),
        (Some(parent), None) => completed(topic, parent).map(Some),
        (None, Some(edited)) => topic
            .exchanges
            .iter()
            .find(|exchange| exchange.id == edited)
            .ok_or_else(|| missing("exchange", edited))?
            .parent_response_id
            .as_deref()
            .map(|parent| completed(topic, parent))
            .transpose(),
        (None, None) => path_end(topic),
    }
}

/// The end of the active path: its selected completed response. An end with
/// nothing completed is retried as its own sibling; one whose completed
/// answers are not chosen needs a choice first.
fn path_end(topic: &ChatTopic) -> Result<Option<String>> {
    let Some(end) = topic.active_path().last().copied() else {
        return Ok(None);
    };
    let selected = end
        .selected_response_id
        .as_deref()
        .and_then(|id| end.responses.iter().find(|response| response.id == id));
    if let Some(response) = selected.filter(|response| response.status == ChatResponseStatus::Completed) {
        return Ok(Some(response.id.clone()));
    }
    if end
        .responses
        .iter()
        .any(|response| response.status == ChatResponseStatus::Completed)
    {
        return Err(AppError::Parse(
            "Select a completed response before continuing this topic".into(),
        ));
    }
    Ok(end.parent_response_id.clone())
}

fn completed(topic: &ChatTopic, id: &str) -> Result<String> {
    let response = topic
        .exchanges
        .iter()
        .flat_map(|exchange| &exchange.responses)
        .find(|response| response.id == id)
        .ok_or_else(|| missing("parent response", id))?;
    if response.status != ChatResponseStatus::Completed {
        return Err(AppError::Parse(
            "Continuation parent must be a completed response".into(),
        ));
    }
    Ok(response.id.clone())
}

/// Each exchange and the answer it was continued from, from the first step
/// down to `parent`, oldest first.
pub(super) fn ancestry(
    topic: &ChatTopic,
    parent: Option<&str>,
) -> Result<Vec<(ChatExchange, String)>> {
    let mut pairs = vec![];
    let mut cursor = parent;
    let mut seen = HashSet::new();
    while let Some(id) = cursor {
        if !seen.insert(id) {
            return Err(AppError::Config("Chat ancestry contains a cycle".into()));
        }
        let exchange = topic
            .exchanges
            .iter()
            .find(|e| e.responses.iter().any(|r| r.id == id))
            .ok_or_else(|| missing("ancestor response", id))?;
        let response = exchange
            .responses
            .iter()
            .find(|r| r.id == id && r.status == ChatResponseStatus::Completed)
            .ok_or_else(|| AppError::Config("Chat ancestor was not completed".into()))?;
        pairs.push((exchange.clone(), response.text.clone()));
        cursor = exchange.parent_response_id.as_deref();
    }
    Ok(pairs.into_iter().rev().collect())
}
