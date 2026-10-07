//! Hybrid knowledge search against real PostgreSQL (isolated schema): a
//! concept embedder whose vectors the tests control, the indexer that fills
//! them, and, explicitly, the real local E5 model.
use super::indexer::{IndexState, KnowledgeIndexer};
use super::StardustResourcesService;
use crate::domain::stardust::resources::*;
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::interface::bus::EventBus;
use crate::interface::embedding::{EmbedRole, EmbedderState, TextEmbedder};
use crate::interface::stardust_resources::StardustResourceContext;
use crate::AppError;
use futures::future::BoxFuture;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Words that share a direction, across languages; anything else is a
/// small common component.
const CONCEPTS: [&[&str]; 3] = [
    &["cat", "kitten", "猫", "ねこ"],
    &["comet", "彗星", "asteroid"],
    &["recipe", "bread", "面包"],
];

/// Vectors by concept; passages can be made to fail so indexing stalls
/// while queries still embed.
struct Concepts {
    passages_fail: AtomicBool,
}
fn concept_vector(text: &str) -> Vec<f32> {
    let lower = text.to_lowercase();
    let mut vector: Vec<f32> = CONCEPTS
        .iter()
        .map(|words| words.iter().filter(|word| lower.contains(*word)).count() as f32)
        .collect();
    vector.push(0.1);
    let norm = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
    vector.iter().map(|v| v / norm).collect()
}
impl TextEmbedder for Concepts {
    fn identity(&self) -> &str {
        "concepts::v1"
    }
    fn state(&self) -> EmbedderState {
        if self.passages_fail.load(Ordering::SeqCst) {
            EmbedderState::Unavailable("passages fail".into())
        } else {
            EmbedderState::Ready
        }
    }
    fn embed<'a>(
        &'a self,
        role: EmbedRole,
        texts: &'a [String],
    ) -> BoxFuture<'a, crate::Result<Vec<Vec<f32>>>> {
        Box::pin(async move {
            if role == EmbedRole::Passage && self.passages_fail.load(Ordering::SeqCst) {
                return Err(AppError::Other("passages fail".into()));
            }
            Ok(texts.iter().map(|text| concept_vector(text)).collect())
        })
    }
}

struct Library {
    store: Arc<PostgresWorkbenchRepository>,
    resources: Arc<StardustResourcesService>,
    indexer: Arc<KnowledgeIndexer>,
    knowledge: KnowledgeRecord,
    notes: Vec<ResourceRecord>,
}

fn member(record: &ResourceRecord) -> ResourceRef {
    ResourceRef {
        id: record.id.clone(),
        revision: record.current_revision,
    }
}

async fn indexed(indexer: &KnowledgeIndexer) {
    for _ in 0..9000 {
        let status = indexer.status().unwrap();
        if status.state == IndexState::Idle
            && status
                .knowledge
                .iter()
                .all(|knowledge| knowledge.embedded == knowledge.chunks)
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the library was not indexed: {:?}", indexer.status());
}

async fn library(embedder: Arc<dyn TextEmbedder>, texts: &[&str]) -> Library {
    let store = Arc::new(PostgresWorkbenchRepository::new_for_tests().unwrap());
    let resources = StardustResourcesService::new(store.clone());
    let notes: Vec<ResourceRecord> = texts
        .iter()
        .enumerate()
        .map(|(index, text)| {
            resources
                .create_note(&format!("Note {index}"), text)
                .unwrap()
        })
        .collect();
    let knowledge = resources
        .create_knowledge("Library", notes.iter().map(member).collect())
        .unwrap();
    let (bus, _) = EventBus::new(64);
    let indexer = KnowledgeIndexer::start(store.clone(), embedder, bus, Duration::ZERO);
    resources.attach_indexer(indexer.clone()).unwrap();
    indexed(&indexer).await;
    Library {
        store,
        resources,
        indexer,
        knowledge,
        notes,
    }
}

fn sources(result: &KnowledgeSearchResult) -> Vec<&str> {
    result
        .excerpts
        .iter()
        .map(|excerpt| excerpt.source.id.as_str())
        .collect()
}

const TEXTS: [&str; 3] = [
    "Caring for a young kitten at home",
    "The comet returns every seventy years",
    "A recipe for whole wheat bread",
];

#[tokio::test]
async fn vectors_find_what_keywords_miss_and_rankings_are_fused() {
    let concepts = Arc::new(Concepts {
        passages_fail: AtomicBool::new(false),
    });
    let library = library(concepts, &TEXTS).await;
    let id = &library.knowledge.id;
    let cat = library.resources.search(id, None, "猫", 3).await.unwrap();
    assert_eq!(cat.retrieval_mode, "hybrid");
    assert_eq!(
        cat.coverage,
        Some(SearchCoverage {
            embedded: 3,
            chunks: 3
        })
    );
    assert_eq!(
        sources(&cat)[0],
        library.notes[0].id,
        "a semantic-only match ranks first"
    );
    assert!(cat.excerpts.iter().all(|excerpt| {
        excerpt.collection_id.as_deref() == Some(id.as_str()) && excerpt.content_hash.len() == 64
    }));

    // A new service without an indexer is the keyword baseline.
    let keyword_only = StardustResourcesService::new(library.store.clone());
    let plain = keyword_only.search(id, None, "猫", 3).await.unwrap();
    assert_eq!(
        (plain.retrieval_mode.as_str(), plain.excerpts.len()),
        ("keyword", 0)
    );
    assert_eq!(plain.coverage, None);

    // Both rankings agree on two notes; the third trails.
    let both = library
        .resources
        .search(id, None, "comet kitten", 3)
        .await
        .unwrap();
    let mut top: Vec<&str> = sources(&both)[..2].to_vec();
    top.sort();
    let mut expected = vec![library.notes[0].id.as_str(), library.notes[1].id.as_str()];
    expected.sort();
    assert_eq!(top, expected);
    assert_eq!(sources(&both)[2], library.notes[2].id);
}

#[tokio::test]
async fn context_snapshots_and_partial_coverage_report_their_mode() {
    let concepts = Arc::new(Concepts {
        passages_fail: AtomicBool::new(false),
    });
    let library = library(concepts.clone(), &TEXTS).await;
    let collection = CollectionRef {
        id: library.knowledge.id.clone(),
        expected_revision: Some(1),
    };
    let query_vector = library.resources.embed_query("猫").await;
    assert_eq!(
        query_vector.as_ref().map(|q| q.embedder.as_str()),
        Some("concepts::v1")
    );
    let hybrid = library
        .resources
        .resolve_context(&ResourceContextRequest {
            knowledge_base_refs: vec![collection.clone()],
            query: "猫".into(),
            query_vector,
            ..Default::default()
        })
        .unwrap()
        .snapshot;
    assert_eq!(hybrid.retrieval_mode.as_deref(), Some("hybrid"));
    assert_eq!(hybrid.excerpts[0].source.id, library.notes[0].id);
    let keyword = library
        .resources
        .resolve_context(&ResourceContextRequest {
            knowledge_base_refs: vec![collection],
            query: "kitten".into(),
            ..Default::default()
        })
        .unwrap()
        .snapshot;
    assert_eq!(keyword.retrieval_mode.as_deref(), Some("keyword"));

    // Indexing stalls on a new member; it is still found by keyword.
    concepts.passages_fail.store(true, Ordering::SeqCst);
    let toys = library
        .resources
        .create_note("Toys", "kitten toys")
        .unwrap();
    let mut members: Vec<ResourceRef> = library.notes.iter().map(member).collect();
    members.push(member(&toys));
    library
        .resources
        .update_knowledge(&library.knowledge.id, 1, "Library", members)
        .unwrap();
    for _ in 0..500 {
        if library.indexer.status().unwrap().state == IndexState::Unavailable {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let partial = library
        .resources
        .search(&library.knowledge.id, None, "kitten", 4)
        .await
        .unwrap();
    assert_eq!(
        partial.coverage,
        Some(SearchCoverage {
            embedded: 3,
            chunks: 4
        })
    );
    assert!(sources(&partial).contains(&toys.id.as_str()));
    assert!(sources(&partial).contains(&library.notes[0].id.as_str()));
}

/// The real local E5 model on a small cross-lingual library: keywords find
/// only an unrelated English note for an English query about Chinese and
/// Japanese text; hybrid results add both right notes and leave out the
/// unrelated recipe. Run explicitly; it loads the model.
#[tokio::test]
#[ignore = "loads the local E5 model (Python, Torch, Data/Models)"]
async fn the_real_model_finds_paraphrases_across_languages() {
    let embedder = Arc::new(crate::infra::embedding::local_e5::LocalE5Embedder::new());
    let library = library(
        embedder.clone(),
        &[
            "伊蕾娜是一位四处旅行的魔女，她骑着扫帚从一个国家飞到另一个国家。",
            "灰の魔女イレイナは、ほうきに乗って様々な国を旅している。",
            "The database migration adds a table for chunk vectors.",
            "这份食谱介绍了如何烤制全麦面包。",
        ],
    )
    .await;
    let id = &library.knowledge.id;
    let keyword_only = StardustResourcesService::new(library.store.clone());
    let query = "a witch who travels between countries on a broom";
    let plain = keyword_only.search(id, None, query, 3).await.unwrap();
    assert_eq!(
        sources(&plain),
        [library.notes[2].id.as_str()],
        "keywords only match the English note"
    );
    let mut hybrid = library.resources.search(id, None, query, 3).await.unwrap();
    for _ in 0..90 {
        if hybrid.retrieval_mode == "hybrid" {
            break;
        }
        // The first query may find the model idle again; it reloads on demand.
        tokio::time::sleep(Duration::from_secs(1)).await;
        hybrid = library.resources.search(id, None, query, 3).await.unwrap();
    }
    assert_eq!(hybrid.retrieval_mode, "hybrid");
    let found = sources(&hybrid);
    assert!(
        found.contains(&library.notes[0].id.as_str())
            && found.contains(&library.notes[1].id.as_str())
            && !found.contains(&library.notes[3].id.as_str()),
        "{found:?}"
    );
    let bread = library
        .resources
        .search(id, None, "パンの焼き方", 2)
        .await
        .unwrap();
    assert!(
        sources(&bread).contains(&library.notes[3].id.as_str()),
        "{:?}",
        sources(&bread)
    );
}

/// Reading a large library's vectors inside a search: about 8,500 chunks
/// with 384 values each, the E5 width. Run explicitly.
#[tokio::test]
#[ignore = "builds an 8,500-chunk library"]
async fn a_large_library_searches_without_a_vector_cache() {
    struct Wide;
    impl TextEmbedder for Wide {
        fn identity(&self) -> &str {
            "wide::v1"
        }
        fn state(&self) -> EmbedderState {
            EmbedderState::Ready
        }
        fn embed<'a>(
            &'a self,
            _role: EmbedRole,
            texts: &'a [String],
        ) -> BoxFuture<'a, crate::Result<Vec<Vec<f32>>>> {
            Box::pin(async move {
                Ok(texts
                    .iter()
                    .map(|text| {
                        let base = crate::infra::embedding::fixture::fixture_vector(text);
                        let wide: Vec<f32> = base.iter().cycle().take(384).copied().collect();
                        let norm = wide.iter().map(|v| v * v).sum::<f32>().sqrt();
                        wide.iter().map(|v| v / norm).collect()
                    })
                    .collect())
            })
        }
    }
    // Each line fills a chunk; every chunk mentions "lorem".
    let line = format!("lorem {}\n", "ipsum dolor sit amet ".repeat(48));
    let notes: Vec<String> = (0..5)
        .map(|n| format!("{n}{}", line.repeat(1700)))
        .collect();
    let texts: Vec<&str> = notes.iter().map(String::as_str).collect();
    let library = library(Arc::new(Wide), &texts).await;
    let id = &library.knowledge.id;
    let keyword_only = StardustResourcesService::new(library.store.clone());
    assert!(
        keyword_only.search(id, None, "lorem", 6).await.is_err(),
        "over 8192 keyword matches"
    );
    let started = std::time::Instant::now();
    let result = library
        .resources
        .search(id, None, "lorem", 6)
        .await
        .unwrap();
    let elapsed = started.elapsed();
    let coverage = result.coverage.unwrap();
    println!(
        "hybrid search over {} vectors took {elapsed:?}",
        coverage.embedded
    );
    assert!(coverage.embedded > 8192 && result.excerpts.len() == 6);
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
}
