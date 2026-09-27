//! User-curated companion records. Illustrations are attachments, never facts.
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Item,
    Memory,
    Setting,
    Place,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EntryDraft {
    pub id: String,
    pub kind: EntryKind,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub quantity: u32,
    #[serde(default)]
    pub links: Vec<String>,
    #[serde(default)]
    pub source_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    #[serde(flatten)]
    pub data: EntryDraft,
    pub locked: bool,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Change {
    pub at: String,
    pub actor: String,
    pub action: String,
    pub entry_id: String,
    pub before: Option<Entry>,
    pub after: Option<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DrawingStatus {
    Running,
    Finished,
    Failed,
    Interrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawingJob {
    pub request_id: String,
    pub entry_id: String,
    pub prompt: String,
    pub model: String,
    pub status: DrawingStatus,
    pub created_at: String,
    pub updated_at: String,
    pub drawing: Option<serde_json::Value>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Handbook {
    pub version: u32,
    pub character_id: String,
    pub revision: u64,
    pub entries: Vec<Entry>,
    pub history: Vec<Change>,
    pub drawings: Vec<DrawingJob>,
}

impl Handbook {
    pub fn new(character_id: &str) -> Self {
        Self {
            version: 1,
            character_id: character_id.into(),
            revision: 0,
            entries: vec![],
            history: vec![],
            drawings: vec![],
        }
    }

    pub fn check_revision(&self, revision: u64) -> Result<()> {
        if self.revision != revision {
            return Err(AppError::Other(
                "手记已发生变化，请刷新后再保存；输入内容仍然保留。".into(),
            ));
        }
        Ok(())
    }

    pub fn entry(&self, id: &str) -> Result<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.data.id == id)
            .ok_or_else(|| AppError::NotFound("这条手记已不存在。".into()))
    }

    pub fn save(&mut self, mut draft: EntryDraft, actor: &str) -> Result<()> {
        draft.title = draft.title.trim().into();
        draft.body = draft.body.trim().into();
        if draft.title.is_empty()
            || draft.title.chars().count() > 80
            || draft.body.chars().count() > 6000
            || draft.quantity > 9999
            || draft.links.len() > 30
            || draft.source_ref.as_ref().is_some_and(|v| v.len() > 512)
        {
            return Err(AppError::Parse(
                "标题限 1–80 字，正文限 6000 字，关联限 30 条，数量限 9999。".into(),
            ));
        }
        if draft.kind == EntryKind::Memory
            && !matches!(draft.group.as_str(), "shared" | "user" | "promise")
        {
            return Err(AppError::Parse("请选择记忆分类。".into()));
        }
        if draft.kind != EntryKind::Memory {
            draft.group.clear();
        }
        if draft.kind != EntryKind::Item {
            draft.quantity = 0;
        }
        let before = if draft.id.is_empty() {
            if self.entries.len() >= 500 {
                return Err(AppError::Other("手记已达到 500 条容量。".into()));
            }
            draft.id = crate::interface::new_protocol_id("note");
            None
        } else {
            let entry = self.entry(&draft.id)?;
            if entry.locked || entry.archived {
                return Err(AppError::PermissionDenied(
                    "请先解锁或恢复条目再修改。".into(),
                ));
            }
            Some(entry.clone())
        };
        draft.links.sort();
        draft.links.dedup();
        for id in &draft.links {
            let retained = before
                .as_ref()
                .is_some_and(|old| old.data.links.contains(id));
            if id == &draft.id || (self.entry(id)?.archived && !retained) {
                return Err(AppError::Parse("不能关联自身或已归档条目。".into()));
            }
        }
        let now = chrono::Utc::now().to_rfc3339();
        // Relations are undirected. A single atomic edit updates both ends.
        for entry in &mut self.entries {
            let had = entry.data.links.contains(&draft.id);
            // `draft.links` was sorted and deduplicated above.
            let has = draft.links.binary_search(&entry.data.id).is_ok();
            entry.data.links.retain(|id| id != &draft.id);
            if has {
                entry.data.links.push(draft.id.clone());
            }
            if had != has {
                entry.updated_at = now.clone();
            }
        }
        let entry = Entry {
            data: draft,
            locked: false,
            archived: false,
            created_at: before
                .as_ref()
                .map(|e| e.created_at.clone())
                .unwrap_or_else(|| now.clone()),
            updated_at: now,
        };
        self.entries.retain(|e| e.data.id != entry.data.id);
        self.entries.push(entry.clone());
        self.record(actor, "save", before, entry);
        Ok(())
    }

    pub fn flag(&mut self, id: &str, flag: &str, value: bool, actor: &str) -> Result<()> {
        let before = self.entry(id)?.clone();
        let entry = self.entries.iter_mut().find(|e| e.data.id == id).unwrap();
        match flag {
            "locked" => entry.locked = value,
            "archived" if !entry.locked => entry.archived = value,
            _ => {
                return Err(AppError::PermissionDenied(
                    "锁定条目不能归档；请先解锁。".into(),
                ))
            }
        }
        entry.updated_at = chrono::Utc::now().to_rfc3339();
        let after = entry.clone();
        self.record(actor, flag, Some(before), after);
        Ok(())
    }

    fn record(&mut self, actor: &str, action: &str, before: Option<Entry>, after: Entry) {
        self.history.push(Change {
            at: after.updated_at.clone(),
            actor: actor.into(),
            action: action.into(),
            entry_id: after.data.id.clone(),
            before,
            after: Some(after),
        });
    }

    pub fn dialogue_context(&self, query: &str) -> serde_json::Value {
        let mut entries: Vec<_> = self.entries.iter().filter(|e| !e.archived).collect();
        // Cached keys: one `query.contains(title)` per entry rather than one
        // per comparison. Same stable order as `sort_by_key`.
        entries.sort_by_cached_key(|e| {
            (
                std::cmp::Reverse(query.contains(&e.data.title)),
                std::cmp::Reverse(e.locked),
                std::cmp::Reverse(&e.updated_at),
            )
        });
        serde_json::json!({"character_id":self.character_id,"revision":self.revision,
            "source":"user_curated_handbook","entries":entries.into_iter().take(16).map(|e| serde_json::json!({
                "kind":e.data.kind,"title":e.data.title,"body":e.data.body.chars().take(400).collect::<String>(),
                "quantity":e.data.quantity,"locked":e.locked,"updated_at":e.updated_at
            })).collect::<Vec<_>>()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(id: &str, title: &str, links: &[&str]) -> EntryDraft {
        EntryDraft {
            id: id.into(),
            kind: EntryKind::Item,
            title: title.into(),
            body: format!("{title} body"),
            group: String::new(),
            quantity: 1,
            links: links.iter().map(|l| l.to_string()).collect(),
            source_ref: None,
        }
    }

    fn titles(context: &serde_json::Value) -> Vec<String> {
        context["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["title"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn dialogue_context_orders_mentioned_then_locked_then_recent() {
        let mut book = Handbook::new("elaina");
        for (i, title) in ["书签", "扫帚", "帽子", "胸针"].iter().enumerate() {
            book.save(draft("", title, &[]), "test").unwrap();
            // Deterministic, distinct timestamps (later index = newer).
            book.entries.last_mut().unwrap().updated_at = format!("2026-09-27T00:00:0{i}Z");
        }
        book.entries[1].locked = true; // 扫帚
        book.entries[3].archived = true; // 胸针 is hidden

        // Mentioned title first, then locked, then newest first.
        assert_eq!(
            titles(&book.dialogue_context("我的帽子呢")),
            ["帽子", "扫帚", "书签"]
        );
        assert_eq!(titles(&book.dialogue_context("")), ["扫帚", "帽子", "书签"]);
    }

    #[test]
    fn save_reconciles_undirected_links_on_both_ends() {
        let mut book = Handbook::new("elaina");
        for title in ["a", "b", "c"] {
            book.save(draft("", title, &[]), "test").unwrap();
        }
        let ids: Vec<String> = book.entries.iter().map(|e| e.data.id.clone()).collect();
        let (a, b, c) = (&ids[0], &ids[1], &ids[2]);

        // Unsorted, duplicated links are normalized before reconciliation.
        book.save(draft(a, "a", &[c, b, c]), "test").unwrap();
        let links_of = |book: &Handbook, id: &str| book.entry(id).unwrap().data.links.clone();
        let mut expected = vec![b.clone(), c.clone()];
        expected.sort();
        assert_eq!(links_of(&book, a), expected);
        assert_eq!(links_of(&book, b), vec![a.clone()]);
        assert_eq!(links_of(&book, c), vec![a.clone()]);

        book.save(draft(a, "a", &[b]), "test").unwrap();
        assert_eq!(links_of(&book, b), vec![a.clone()]);
        assert!(links_of(&book, c).is_empty());
    }
}
