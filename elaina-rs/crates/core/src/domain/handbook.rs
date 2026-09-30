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

/// One archived offline-travel story. It is fictional continuity inferred for
/// time the companion was not running, kept so it is never lost when the next
/// resume replaces the live bridge.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JourneyPage {
    /// Stable identity: the resume instant (RFC 3339) of the originating bridge.
    pub id: String,
    pub scene: String,
    pub scene_label: String,
    pub last_observed_at: String,
    pub resumed_at: String,
    pub premise: String,
    pub beats: Vec<String>,
    pub lingering_thought: String,
    pub archived_at: String,
    #[serde(default)]
    pub read_at: Option<String>,
    #[serde(default)]
    pub endpoint: Option<crate::domain::life::presentation::HistoricalLifeState>,
}

/// Upper bound on archived journey pages per character.
pub const MAX_JOURNEY_PAGES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Handbook {
    pub version: u32,
    pub character_id: String,
    pub revision: u64,
    pub entries: Vec<Entry>,
    pub history: Vec<Change>,
    pub drawings: Vec<DrawingJob>,
    /// Added in iteration 2; absent in older documents.
    #[serde(default)]
    pub journeys: Vec<JourneyPage>,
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
            journeys: vec![],
        }
    }

    /// Stores a journey page once. Returns whether the document changed.
    ///
    /// Pages are kept in resume order. Past the cap, the oldest already-read
    /// page is dropped first so an unread page is never silently discarded.
    pub fn archive_journey(&mut self, page: JourneyPage) -> bool {
        if page.premise.trim().is_empty()
            || page.lingering_thought.trim().is_empty()
            || page.beats.is_empty()
            || self.journeys.iter().any(|existing| existing.id == page.id)
        {
            return false;
        }
        let at = self
            .journeys
            .partition_point(|existing| existing.resumed_at <= page.resumed_at);
        self.journeys.insert(at, page);
        while self.journeys.len() > MAX_JOURNEY_PAGES {
            let drop_at = self
                .journeys
                .iter()
                .position(|existing| existing.read_at.is_some())
                .unwrap_or(0);
            self.journeys.remove(drop_at);
        }
        true
    }

    pub fn mark_journey_read(&mut self, id: &str, at: &str) -> Result<()> {
        let page = self
            .journeys
            .iter_mut()
            .find(|page| page.id == id)
            .ok_or_else(|| AppError::NotFound("这页旅途手记已不存在。".into()))?;
        if page.read_at.is_none() {
            page.read_at = Some(at.to_string());
        }
        Ok(())
    }

    /// Unread pages, newest first.
    pub fn unread_journeys(&self) -> Vec<&JourneyPage> {
        self.journeys
            .iter()
            .rev()
            .filter(|page| page.read_at.is_none())
            .collect()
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

    fn page(id: &str, read: bool) -> JourneyPage {
        JourneyPage {
            id: id.into(),
            scene: "evening_stop".into(),
            scene_label: "傍晚歇脚".into(),
            last_observed_at: "2026-09-26T08:00:00+00:00".into(),
            resumed_at: id.into(),
            premise: "在河边小镇歇脚".into(),
            beats: vec!["买了一袋面包".into()],
            lingering_thought: "明天去看看钟楼".into(),
            archived_at: id.into(),
            endpoint: None,
            read_at: read.then(|| "2026-09-27T00:00:00+00:00".into()),
        }
    }

    #[test]
    fn journeys_archive_once_in_resume_order_and_track_reading() {
        let mut book = Handbook::new("elaina");
        assert!(book.archive_journey(page("2026-09-26T10:00:00+00:00", false)));
        assert!(book.archive_journey(page("2026-09-25T10:00:00+00:00", false)));
        assert!(!book.archive_journey(page("2026-09-26T10:00:00+00:00", false)));
        let mut blank = page("2026-09-27T10:00:00+00:00", false);
        blank.beats.clear();
        assert!(!book.archive_journey(blank));
        let ids: Vec<_> = book.journeys.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            ["2026-09-25T10:00:00+00:00", "2026-09-26T10:00:00+00:00"]
        );
        assert_eq!(book.unread_journeys()[0].id, "2026-09-26T10:00:00+00:00");

        book.mark_journey_read("2026-09-26T10:00:00+00:00", "first")
            .unwrap();
        book.mark_journey_read("2026-09-26T10:00:00+00:00", "second")
            .unwrap();
        assert_eq!(book.journeys[1].read_at.as_deref(), Some("first"));
        assert_eq!(book.unread_journeys().len(), 1);
        assert!(book.mark_journey_read("missing", "x").is_err());
    }

    #[test]
    fn journey_cap_drops_oldest_read_page_before_any_unread_page() {
        let mut book = Handbook::new("elaina");
        for i in 0..MAX_JOURNEY_PAGES {
            // The oldest page stays unread; every other page is read.
            book.archive_journey(page(
                &format!("2026-01-01T00:{:02}:{:02}+00:00", i / 60, i % 60),
                i != 0,
            ));
        }
        assert!(book.archive_journey(page("2026-12-31T00:00:00+00:00", false)));
        assert_eq!(book.journeys.len(), MAX_JOURNEY_PAGES);
        assert_eq!(book.journeys[0].id, "2026-01-01T00:00:00+00:00");
        assert!(book.journeys[0].read_at.is_none());
        assert!(!book
            .journeys
            .iter()
            .any(|p| p.id == "2026-01-01T00:00:01+00:00"));
    }

    #[test]
    fn iteration_one_documents_load_without_journeys() {
        let old = r#"{"version":1,"character_id":"elaina","revision":3,"entries":[],"history":[],"drawings":[]}"#;
        let book: Handbook = serde_json::from_str(old).unwrap();
        assert!(book.journeys.is_empty());
        assert_eq!(book.revision, 3);
    }
    #[test]
    fn legacy_journey_keeps_unknown_endpoint_and_reading_preserves_history() {
        let mut raw = serde_json::to_value(page("2026-09-26T10:00:00+00:00", false)).unwrap();
        raw.as_object_mut().unwrap().remove("endpoint");
        let legacy: JourneyPage = serde_json::from_value(raw).unwrap();
        assert!(legacy.endpoint.is_none());
        let mut book = Handbook::new("elaina");
        assert!(book.archive_journey(legacy.clone()));
        book.mark_journey_read(&legacy.id, "later").unwrap();
        assert!(book.journeys[0].endpoint.is_none());
        assert_eq!(book.journeys[0].beats, legacy.beats);
        let restored: Handbook = serde_json::from_slice(&serde_json::to_vec(&book).unwrap()).unwrap();
        assert_eq!(restored.journeys, book.journeys);
    }

}
