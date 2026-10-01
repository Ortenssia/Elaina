use super::StardustResourcesService;
use crate::domain::stardust::resources::*;
use crate::interface::stardust_resources::StardustResourceContext;
use std::path::PathBuf;

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(crate::interface::new_protocol_id("stardust-resources-test"));
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
    fn service(&self) -> std::sync::Arc<StardustResourcesService> {
        StardustResourcesService::new(&self.0).unwrap()
    }
    fn resources(&self) -> PathBuf {
        self.0
            .join("Data")
            .join("Runtime")
            .join("Stardust")
            .join("resources")
    }
    fn catalog(&self) -> PathBuf {
        self.resources().join("catalog.json")
    }
    fn blobs(&self) -> usize {
        std::fs::read_dir(self.resources().join("blobs"))
            .unwrap()
            .count()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn reference(record: &ResourceRecord) -> ResourceRef {
    ResourceRef {
        id: record.id.clone(),
        revision: record.current_revision,
    }
}

#[test]
fn notes_cas_immutable_titles_and_pinned_membership_survive_restart_and_delete() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let first = service
        .create_note("original title", "  amber quantum\n银河观测记录\n ")
        .unwrap();
    let knowledge = service
        .create_knowledge("science", vec![reference(&first)])
        .unwrap();
    let first_snapshot = service
        .resolve_context(&ResourceContextRequest {
            note_refs: vec![reference(&first)],
            ..Default::default()
        })
        .unwrap()
        .snapshot;
    let second = service
        .save_note(&first.id, 1, Some("new title"), "edited green pulsar")
        .unwrap();
    assert_eq!(second.current_revision, 2);
    let before = std::fs::read(fixture.catalog()).unwrap();
    let blobs = fixture.blobs();
    assert!(service
        .save_note(&first.id, 1, None, "stale write")
        .is_err());
    assert_eq!(std::fs::read(fixture.catalog()).unwrap(), before);
    assert_eq!(fixture.blobs(), blobs);
    let old = service.read_content(&first.id, Some(1), true).unwrap();
    assert_eq!(old.text, "  amber quantum\n银河观测记录\n ");
    assert_eq!(old.revision.display_name, "original title");
    assert_eq!(old.resource.display_name, "new title");
    let search = service
        .search(&knowledge.id, Some(1), "amber quantum", 6)
        .unwrap();
    assert_eq!(search.retrieval_mode, "keyword");
    assert_eq!(search.collection.expected_revision, Some(1));
    assert_eq!(search.excerpts[0].source, reference(&first));
    assert_eq!(search.excerpts[0].display_name, "original title");
    assert_eq!(search.excerpts[0].collection_revision, Some(1));
    assert_eq!(search.excerpts[0].line_start, Some(1));
    assert!(service
        .resolve_context(&ResourceContextRequest {
            note_refs: vec![reference(&first)],
            ..Default::default()
        })
        .is_err());
    let updated = service
        .update_knowledge(&knowledge.id, 1, "science", vec![reference(&second)])
        .unwrap();
    assert_eq!(updated.revision, 2);
    assert!(service.search(&knowledge.id, Some(1), "green", 6).is_err());
    assert_eq!(
        service
            .search(&knowledge.id, Some(2), "green pulsar", 6)
            .unwrap()
            .excerpts[0]
            .source,
        reference(&second)
    );
    let deleted = service.delete_resource(&first.id, 2).unwrap();
    assert!(deleted.deleted);
    assert_eq!(deleted.current_revision, 2);
    let updated = service.read_knowledge(&knowledge.id).unwrap();
    assert_eq!(updated.revision, 3);
    assert!(updated.revisions.last().unwrap().members.is_empty());
    assert_eq!(updated.revisions[0].members, vec![reference(&first)]);
    assert!(service.read_content(&first.id, None, false).is_err());
    assert!(service.save_note(&first.id, 2, None, "resurrect").is_err());
    assert!(service
        .resolve_context(&ResourceContextRequest {
            note_refs: vec![reference(&second)],
            ..Default::default()
        })
        .is_err());
    assert_eq!(
        first_snapshot.excerpts[0].text,
        "  amber quantum\n银河观测记录\n "
    );
    let reopened = fixture.service();
    assert!(reopened.list_resources().unwrap().is_empty());
    assert_eq!(
        reopened
            .read_content(&first.id, Some(1), false)
            .unwrap()
            .text,
        old.text
    );
    assert_eq!(reopened.read_knowledge(&knowledge.id).unwrap().revision, 3);
    assert!(reopened.delete_knowledge(&knowledge.id, 2).is_err());
    let tombstone = reopened.delete_knowledge(&knowledge.id, 3).unwrap();
    assert!(tombstone.deleted);
    assert_eq!(tombstone.revision, 3);
    assert!(reopened.list_knowledge().unwrap().is_empty());
}

#[test]
fn failed_catalog_replace_preserves_cache_blobs_and_original_bytes() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let note = service.create_note("durable", "unchanged source").unwrap();
    let saved = std::fs::read(fixture.catalog()).unwrap();
    let blobs = fixture.blobs();
    let backup = fixture.resources().join("catalog-backup.json");
    std::fs::rename(fixture.catalog(), &backup).unwrap();
    std::fs::create_dir(fixture.catalog()).unwrap();
    assert!(service
        .save_note(&note.id, 1, Some("unpublished"), "new uncommitted bytes")
        .is_err());
    assert_eq!(std::fs::read(&backup).unwrap(), saved);
    assert_eq!(fixture.blobs(), blobs);
    let retained = service.read_content(&note.id, None, false).unwrap();
    assert_eq!(retained.revision.revision, 1);
    assert_eq!(retained.text, "unchanged source");
    assert_eq!(retained.resource.display_name, "durable");
    std::fs::remove_dir(fixture.catalog()).unwrap();
    std::fs::rename(backup, fixture.catalog()).unwrap();
    let reopened = fixture.service();
    assert_eq!(
        reopened.read_content(&note.id, None, false).unwrap().text,
        "unchanged source"
    );
}

#[test]
fn corrupt_catalog_or_blob_is_an_error_without_empty_reset() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let note = service
        .create_note("corruption", "retained content")
        .unwrap();
    let catalog = std::fs::read(fixture.catalog()).unwrap();
    std::fs::write(fixture.catalog(), b"{not valid json").unwrap();
    assert!(StardustResourcesService::new(&fixture.0).is_err());
    assert_eq!(
        std::fs::read(fixture.catalog()).unwrap(),
        b"{not valid json"
    );
    std::fs::write(fixture.catalog(), &catalog).unwrap();
    let blob = fixture.resources().join("blobs").join(format!(
        "{}.blob",
        note.revisions[0].text_hash.as_ref().unwrap()
    ));
    std::fs::write(&blob, b"tampered").unwrap();
    assert!(service.read_content(&note.id, None, false).is_err());
    assert_eq!(std::fs::read(fixture.catalog()).unwrap(), catalog);
    assert_eq!(service.read_resource(&note.id).unwrap().current_revision, 1);
}

#[test]
fn concurrent_note_saves_admit_one_revision_and_preserve_loser_bytes() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let note = service.create_note("CAS", "starting text").unwrap();
    let gate = std::sync::Arc::new(std::sync::Barrier::new(3));
    let handles: Vec<_> = ["first contender", "second contender"]
        .into_iter()
        .map(|text| {
            let service = service.clone();
            let id = note.id.clone();
            let gate = gate.clone();
            std::thread::spawn(move || {
                gate.wait();
                service.save_note(&id, 1, None, text)
            })
        })
        .collect();
    gate.wait();
    let outcomes: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect();
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(outcomes.iter().filter(|result| result.is_err()).count(), 1);
    let current = fixture
        .service()
        .read_content(&note.id, None, false)
        .unwrap();
    assert_eq!(current.revision.revision, 2);
    assert!(matches!(
        current.text.as_str(),
        "first contender" | "second contender"
    ));
    assert_eq!(fixture.blobs(), 4, "the rejected CAS contender wrote blobs");
    assert_eq!(
        service.read_content(&note.id, Some(1), false).unwrap().text,
        "starting text"
    );
}

#[test]
fn blob_quota_failure_keeps_catalog_and_existing_content() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let note = service.create_note("quota", "existing source").unwrap();
    let catalog = std::fs::read(fixture.catalog()).unwrap();
    let large = fixture
        .resources()
        .join("blobs")
        .join("owned-quota-fixture.blob");
    std::fs::File::create(&large)
        .unwrap()
        .set_len(256 * 1024 * 1024 + 1)
        .unwrap();
    assert!(service
        .create_note("rejected", "would exceed quota")
        .is_err());
    assert_eq!(std::fs::read(fixture.catalog()).unwrap(), catalog);
    assert_eq!(
        service.read_content(&note.id, None, false).unwrap().text,
        "existing source"
    );
    assert!(StardustResourcesService::new(&fixture.0).is_err());
    std::fs::remove_file(large).unwrap();
    assert_eq!(
        fixture
            .service()
            .read_content(&note.id, None, false)
            .unwrap()
            .text,
        "existing source"
    );
}

#[test]
fn real_keyword_ranking_has_stable_provenance_and_no_semantic_claim() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let astronomy = service
        .create_note("astronomy", "blue comet\n银河观测与恒星记录")
        .unwrap();
    let unrelated = service
        .create_note("other", "blue chair furniture")
        .unwrap();
    let kb = service
        .create_knowledge(
            "chosen corpus",
            vec![reference(&unrelated), reference(&astronomy)],
        )
        .unwrap();
    let result = service.search(&kb.id, None, "blue comet", 2).unwrap();
    assert_eq!(result.excerpts[0].source.id, astronomy.id);
    assert_eq!(
        result.excerpts[0].content_hash,
        astronomy.revisions[0].content_hash
    );
    assert_eq!(result.excerpts[0].page, None);
    assert_eq!(result.excerpts[0].line_start, Some(1));
    assert_eq!(result.excerpts[0].line_end, Some(2));
    let chinese = service.search(&kb.id, Some(1), "银河观测", 2).unwrap();
    assert_eq!(chinese.excerpts.len(), 1);
    assert_eq!(chinese.excerpts[0].source.id, astronomy.id);
    assert_eq!(
        chinese.excerpts[0].citation_id,
        result.excerpts[0].citation_id
    );
    let no_hits = service.search(&kb.id, None, "xylophone", 6).unwrap();
    assert!(no_hits.excerpts.is_empty());
    assert_eq!(no_hits.retrieval_mode, "keyword");
    let snapshot = service
        .resolve_context(&ResourceContextRequest {
            knowledge_base_refs: vec![CollectionRef {
                id: kb.id,
                expected_revision: Some(1),
            }],
            query: "comet".into(),
            ..Default::default()
        })
        .unwrap()
        .snapshot;
    assert_eq!(snapshot.retrieval_mode.as_deref(), Some("keyword"));
    assert_eq!(snapshot.collections[0].expected_revision, Some(1));
    assert_eq!(snapshot.resources, vec![reference(&astronomy)]);
}

#[test]
fn direct_context_budget_rejects_without_truncation_and_keyword_retrieval_still_works() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let text = format!("rareword\n{}", "ordinary ".repeat(5000));
    let note = service.create_note("long note", &text).unwrap();
    assert!(service
        .resolve_context(&ResourceContextRequest {
            note_refs: vec![reference(&note)],
            ..Default::default()
        })
        .is_err());
    assert_eq!(
        service.read_content(&note.id, None, false).unwrap().text,
        text
    );
    let kb = service
        .create_knowledge("retrievable", vec![reference(&note)])
        .unwrap();
    let context = service
        .resolve_context(&ResourceContextRequest {
            knowledge_base_refs: vec![CollectionRef {
                id: kb.id.clone(),
                expected_revision: Some(1),
            }],
            query: "rareword".into(),
            ..Default::default()
        })
        .unwrap()
        .snapshot;
    assert_eq!(context.excerpts.len(), 1);
    assert!(context.excerpts[0].text.starts_with("rareword"));
    assert!(context.excerpts[0].text.chars().count() <= 1024);
    assert!(service.search(&kb.id, None, &"x".repeat(4097), 6).is_err());
    let saved = std::fs::read(fixture.catalog()).unwrap();
    assert!(service
        .create_note("oversized", &"x".repeat(MAX_TEXT_BYTES + 1))
        .is_err());
    assert_eq!(std::fs::read(fixture.catalog()).unwrap(), saved);
    assert!(service
        .create_knowledge("duplicate", vec![reference(&note), reference(&note)])
        .is_err());
}

#[tokio::test]
async fn image_originals_are_real_and_historical_refs_survive_tombstones() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let bytes = png();
    let image = service
        .import_file("../display-name.png", Some("image/png"), bytes.clone())
        .await
        .unwrap();
    assert_eq!(image.kind, ResourceKind::Image);
    assert_eq!(image.revisions[0].image.as_ref().unwrap().width, 1);
    let snapshot = service
        .resolve_context(&ResourceContextRequest {
            attachment_refs: vec![reference(&image)],
            ..Default::default()
        })
        .unwrap()
        .snapshot;
    assert!(snapshot.excerpts.is_empty());
    assert_eq!(snapshot.images.len(), 1);
    assert_eq!(service.image_bytes(&snapshot.images[0]).unwrap(), bytes);
    assert!(service
        .create_knowledge("images are not indexed", vec![reference(&image)])
        .is_err());
    service.delete_resource(&image.id, 1).unwrap();
    assert!(service
        .resolve_context(&ResourceContextRequest {
            attachment_refs: vec![reference(&image)],
            ..Default::default()
        })
        .is_err());
    let reopened = fixture.service();
    assert_eq!(reopened.image_bytes(&snapshot.images[0]).unwrap(), bytes);
    let mut forged = snapshot.images[0].clone();
    forged.blob_hash = "0".repeat(64);
    assert!(reopened.image_bytes(&forged).is_err());
    assert!(!fixture.0.join("display-name.png").exists());
}
fn png() -> Vec<u8> {
    use std::io::Write;
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) {
        out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(bytes);
        let mut crc = crc32fast::Hasher::new();
        crc.update(kind);
        crc.update(bytes);
        out.extend_from_slice(&crc.finalize().to_be_bytes());
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    zlib.write_all(&[0, 10, 20, 30, 255]).unwrap();
    chunk(&mut png, b"IDAT", &zlib.finish().unwrap());
    chunk(&mut png, b"IEND", &[]);
    png
}
