use super::*;
use crate::domain::handbook::{DrawingJob, EntryDraft, EntryKind};

fn draft(title: &str) -> EntryDraft {
    EntryDraft {
        id: String::new(),
        kind: EntryKind::Item,
        title: title.into(),
        body: "keepsake".into(),
        group: String::new(),
        quantity: 1,
        links: vec![],
        source_ref: None,
    }
}

#[test]
fn handbook_persists_links_locks_history_and_scope_without_lost_updates() {
    let root = std::env::temp_dir().join(crate::interface::new_protocol_id("handbook-test"));
    let store = HandbookStore::new(&root);
    store
        .update("elaina", |doc| doc.save(draft("bookmark"), "ui.frontend"))
        .unwrap();
    let first = store.read("elaina").unwrap();
    let id = first.entries[0].data.id.clone();
    let mut memory = draft("a rainy afternoon");
    memory.kind = EntryKind::Memory;
    memory.group = "shared".into();
    memory.links = vec![id.clone()];
    store
        .update("elaina", |doc| {
            doc.check_revision(1)?;
            doc.save(memory, "ui.frontend")
        })
        .unwrap();
    assert!(store.update("elaina", |doc| doc.check_revision(1)).is_err());
    assert!(store
        .update("elaina", |doc| {
            let mut d = draft("bad");
            d.links.push("missing".into());
            doc.save(d, "ui.frontend")
        })
        .is_err());
    store
        .update("elaina", |doc| doc.flag(&id, "locked", true, "ui.frontend"))
        .unwrap();
    assert!(store
        .update("elaina", |doc| doc
            .save(first.entries[0].data.clone(), "ui.frontend"))
        .is_err());
    assert!(store.read("another-character").unwrap().entries.is_empty());
    drop(store);
    let reopened = HandbookStore::new(&root);
    let saved = reopened.read("elaina").unwrap();
    assert_eq!(saved.revision, 3);
    assert_eq!(saved.history.len(), 3);
    assert_eq!(
        saved.entries[0].data.links,
        vec![saved.entries[1].data.id.clone()]
    );
    assert_eq!(saved.entries[1].data.links, vec![id.clone()]);
    reopened
        .update("elaina", |doc| {
            doc.flag(&id, "locked", false, "ui.frontend")
        })
        .unwrap();
    reopened
        .update("elaina", |doc| {
            let mut data = doc.entry(&id)?.data.clone();
            data.links.clear();
            doc.save(data, "ui.frontend")
        })
        .unwrap();
    assert!(reopened
        .read("elaina")
        .unwrap()
        .entries
        .iter()
        .all(|e| e.data.links.is_empty()));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn handbook_corruption_is_preserved_and_interrupted_images_do_not_restart() {
    let root = std::env::temp_dir().join(crate::interface::new_protocol_id("handbook-recovery"));
    let store = HandbookStore::new(&root);
    store
        .update("elaina", |doc| {
            doc.drawings.push(DrawingJob {
                request_id: "request".into(),
                entry_id: "item".into(),
                prompt: "prompt".into(),
                model: "fixture".into(),
                status: DrawingStatus::Running,
                created_at: "now".into(),
                updated_at: "now".into(),
                drawing: None,
                error: None,
            });
            Ok(())
        })
        .unwrap();
    let path = store.path("elaina");
    drop(store);
    let store = HandbookStore::new(&root);
    assert_eq!(
        store.read("elaina").unwrap().drawings[0].status,
        DrawingStatus::Interrupted
    );
    drop(store);
    std::fs::write(&path, b"broken").unwrap();
    let store = HandbookStore::new(&root);
    assert!(store.read("elaina").is_err());
    assert!(store
        .update("elaina", |doc| doc.save(draft("new"), "ui.frontend"))
        .is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"broken");
    std::fs::remove_dir_all(root).unwrap();
}
