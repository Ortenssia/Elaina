use super::StardustResourcesService;
use crate::domain::stardust::resources::*;
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::interface::stardust_resources::StardustResourceContext;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

/// An isolated database schema with its temporary blob directory. A new
/// service over the same store stands for an application restart.
struct Fixture {
    store: Arc<PostgresWorkbenchRepository>,
}
impl Fixture {
    fn new() -> Self {
        Self {
            store: Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap()),
        }
    }
    fn service(&self) -> Arc<StardustResourcesService> {
        StardustResourcesService::new(self.store.clone())
    }
    fn blob_dir(&self) -> PathBuf {
        self.store.blob_root_for_tests().to_path_buf()
    }
    fn blobs(&self) -> usize {
        std::fs::read_dir(self.blob_dir()).unwrap().count()
    }
    /// Every live record in full, for "nothing changed" checks.
    fn stored(&self, service: &StardustResourcesService) -> Value {
        let resources = service.list_resources().unwrap();
        let records: Vec<_> = resources
            .iter()
            .map(|summary| service.read_resource(&summary.id).unwrap())
            .collect();
        json!({
            "resources": resources,
            "records": records,
            "knowledge": service.list_knowledge().unwrap(),
        })
    }
    /// Makes every new resource revision fail inside the database.
    fn reject_revisions(&self, rejected: bool) {
        self.store
            .execute_for_tests(if rejected {
                "CREATE FUNCTION reject_revisions() RETURNS trigger LANGUAGE plpgsql AS
                 $$ BEGIN RAISE EXCEPTION 'resource storage unavailable'; END $$;
                 CREATE TRIGGER reject_revisions BEFORE INSERT ON workbench_resource_revisions
                 FOR EACH ROW EXECUTE FUNCTION reject_revisions();"
            } else {
                "DROP TRIGGER reject_revisions ON workbench_resource_revisions;
                 DROP FUNCTION reject_revisions();"
            })
            .unwrap();
    }
}
fn reference(record: &ResourceRecord) -> ResourceRef {
    ResourceRef {
        id: record.id.clone(),
        revision: record.current_revision,
    }
}

#[tokio::test]
async fn notes_cas_immutable_titles_and_pinned_membership_survive_restart_and_delete() {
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
    let before = fixture.stored(&service);
    assert!(service
        .save_note(&first.id, 1, None, "stale write")
        .is_err());
    assert_eq!(fixture.stored(&service), before);
    assert_eq!(fixture.blobs(), 0, "notes wrote blobs");
    let old = service.read_content(&first.id, Some(1), true).unwrap();
    assert_eq!(old.text, "  amber quantum\n银河观测记录\n ");
    assert_eq!(
        old.original_base64.as_deref(),
        Some(base64_of(old.text.as_bytes()).as_str())
    );
    assert_eq!(old.revision.display_name, "original title");
    assert_eq!(old.resource.display_name, "new title");
    let search = service
        .search(&knowledge.id, Some(1), "amber quantum", 6).await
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
    assert!(service.search(&knowledge.id, Some(1), "green", 6).await.is_err());
    assert_eq!(
        service
            .search(&knowledge.id, Some(2), "green pulsar", 6).await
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

#[tokio::test]
async fn failed_database_writes_leave_records_and_content_unchanged() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let note = service.create_note("durable", "unchanged source").unwrap();
    let before = fixture.stored(&service);
    fixture.reject_revisions(true);
    assert!(service
        .save_note(&note.id, 1, Some("unpublished"), "new uncommitted bytes")
        .is_err());
    assert!(service
        .create_note("rejected", "never stored")
        .is_err());
    assert!(service
        .import_file("rejected.txt", Some("text/plain"), b"orphan bytes".to_vec())
        .await
        .is_err());
    assert_eq!(fixture.stored(&service), before);
    let retained = service.read_content(&note.id, None, false).unwrap();
    assert_eq!(retained.revision.revision, 1);
    assert_eq!(retained.text, "unchanged source");
    assert_eq!(retained.resource.display_name, "durable");
    fixture.reject_revisions(false);
    // The failed import left an unregistered file; recovery removes it and a
    // retry writes it again.
    assert_eq!(fixture.blobs(), 1);
    assert_eq!(fixture.store.recover_blobs().unwrap().removed, 1);
    assert_eq!(fixture.blobs(), 0);
    let retried = service
        .import_file("retried.txt", Some("text/plain"), b"orphan bytes".to_vec())
        .await
        .unwrap();
    assert_eq!(fixture.blobs(), 1);
    assert_eq!(
        fixture
            .service()
            .read_content(&retried.id, None, true)
            .unwrap()
            .original_base64,
        Some(base64_of(b"orphan bytes"))
    );
    assert_eq!(
        fixture
            .service()
            .read_content(&note.id, None, false)
            .unwrap()
            .text,
        "unchanged source"
    );
}

#[tokio::test]
async fn tampered_original_is_an_error_without_losing_records_or_text() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let document = service
        .import_file("source.txt", Some("text/plain"), b"retained content".to_vec())
        .await
        .unwrap();
    let blob = fixture
        .blob_dir()
        .join(format!("{}.blob", document.revisions[0].content_hash));
    std::fs::write(&blob, b"tampered content").unwrap();
    assert!(service.read_content(&document.id, None, true).is_err());
    assert_eq!(
        service
            .read_content(&document.id, None, false)
            .unwrap()
            .text,
        "retained content"
    );
    assert_eq!(
        service.read_resource(&document.id).unwrap().current_revision,
        1
    );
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
    assert_eq!(current.resource.revisions.len(), 2);
    assert!(matches!(
        current.text.as_str(),
        "first contender" | "second contender"
    ));
    assert_eq!(
        service.read_content(&note.id, Some(1), false).unwrap().text,
        "starting text"
    );
}

#[tokio::test]
async fn real_keyword_ranking_has_stable_provenance_and_no_semantic_claim() {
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
    let result = service.search(&kb.id, None, "blue comet", 2).await.unwrap();
    assert_eq!(result.excerpts[0].source.id, astronomy.id);
    assert_eq!(
        result.excerpts[0].content_hash,
        astronomy.revisions[0].content_hash
    );
    assert_eq!(result.excerpts[0].page, None);
    assert_eq!(result.excerpts[0].line_start, Some(1));
    assert_eq!(result.excerpts[0].line_end, Some(2));
    let chinese = service.search(&kb.id, Some(1), "银河观测", 2).await.unwrap();
    assert_eq!(chinese.excerpts.len(), 1);
    assert_eq!(chinese.excerpts[0].source.id, astronomy.id);
    assert_eq!(
        chinese.excerpts[0].citation_id,
        result.excerpts[0].citation_id
    );
    let no_hits = service.search(&kb.id, None, "xylophone", 6).await.unwrap();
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

/// The ranking before candidate pre-filtering: every chunk of every member is
/// tokenized and scored.
fn full_scan_ranking(
    service: &StardustResourcesService,
    members: &[ResourceRef],
    collection: (&str, u64),
    query: &str,
    limit: usize,
) -> Vec<(String, String)> {
    let terms: HashSet<_> = tokens(query).into_iter().collect();
    let mut chunks = Vec::new();
    let mut frequency: HashMap<String, usize> = HashMap::new();
    for member in members {
        let content = service
            .read_content(&member.id, Some(member.revision), false)
            .unwrap();
        for (index, chunk) in chunk_pages(&content.pages).into_iter().enumerate() {
            let mut hits: HashMap<String, usize> = HashMap::new();
            for token in tokens(&chunk.text) {
                if terms.contains(&token) {
                    *hits.entry(token).or_insert(0) += 1;
                }
            }
            for term in hits.keys() {
                *frequency.entry(term.clone()).or_insert(0) += 1;
            }
            let citation = format!(
                "{}-r{}-p{}-{}-r{}-c{}",
                member.id,
                member.revision,
                chunk.page.unwrap_or(0),
                collection.0,
                collection.1,
                index
            );
            chunks.push((citation, hits));
        }
    }
    let count = chunks.len() as f64;
    let mut ranked: Vec<(f64, String)> = chunks
        .into_iter()
        .filter(|(_, hits)| !hits.is_empty())
        .map(|(citation, hits)| {
            let score = hits
                .iter()
                .map(|(term, hits)| {
                    let rarity = ((count + 1.0) / (frequency[term] as f64 + 1.0)).ln() + 1.0;
                    rarity * (1.0 + ((*hits).min(8) as f64).ln())
                })
                .sum();
            (score, citation)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    ranked.truncate(limit);
    ranked
        .into_iter()
        .map(|(score, citation)| (format!("{score:.12}"), citation))
        .collect()
}

#[tokio::test]
async fn prefiltered_search_ranks_exactly_like_a_full_scan() {
    let fixture = Fixture::new();
    let service = fixture.service();
    let texts = [
        format!("cat category\n{}\ncat cat dog", "filler words ".repeat(120)),
        "Category theory has no feline; concatenate strings.".to_string(),
        "银河观测站记录银河与恒星。CAT and DOG sleep.".to_string(),
        format!("{}\nΣΟΦΙΑ dog dog dog", "unrelated text ".repeat(90)),
        "nothing relevant here at all".to_string(),
    ];
    let members: Vec<ResourceRef> = texts
        .iter()
        .enumerate()
        .map(|(index, text)| {
            reference(&service.create_note(&format!("note {index}"), text).unwrap())
        })
        .collect();
    let kb = service.create_knowledge("corpus", members.clone()).unwrap();
    for query in ["cat dog", "银河 恒星", "category", "σοφια dog", "absent", "cat"] {
        let expected = full_scan_ranking(&service, &members, (&kb.id, 1), query, 12);
        let actual: Vec<String> = service
            .search(&kb.id, Some(1), query, 12).await
            .unwrap()
            .excerpts
            .into_iter()
            .map(|excerpt| excerpt.citation_id)
            .collect();
        let expected: Vec<String> = expected.into_iter().map(|(_, citation)| citation).collect();
        assert_eq!(actual, expected, "ranking differs for {query:?}");
    }
}

#[tokio::test]
async fn direct_context_budget_rejects_without_truncation_and_keyword_retrieval_still_works() {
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
    assert!(service.search(&kb.id, None, &"x".repeat(4097), 6).await.is_err());
    let saved = fixture.stored(&service);
    assert!(service
        .create_note("oversized", &"x".repeat(MAX_TEXT_BYTES + 1))
        .is_err());
    assert!(service
        .create_knowledge("duplicate", vec![reference(&note), reference(&note)])
        .is_err());
    assert_eq!(fixture.stored(&service), saved);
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
    assert!(!fixture.blob_dir().join("display-name.png").exists());
    assert!(!fixture.blob_dir().with_file_name("display-name.png").exists());
}
fn base64_of(bytes: &[u8]) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    STANDARD.encode(bytes)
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
