//! Local keyword retrieval over explicit immutable collection membership.
use super::service::StardustResourcesService;
use crate::domain::stardust::resources::*;
use crate::infra::database::postgres_workbench::knowledge_index::ChunkVector;
use crate::infra::database::postgres_workbench::resources::{CandidateChunk, ResourceReader};
use crate::interface::stardust_resources::StardustResourceContext;
use crate::Result;
use futures::future::BoxFuture;
use std::collections::{HashMap, HashSet};

/// Most chunks one keyword query may match before it must be narrowed.
const MAX_SEARCH_CANDIDATES: usize = 8192;
/// Chunks each ranking contributes to a hybrid fusion.
const FUSION_DEPTH: usize = 40;
/// Reciprocal rank fusion constant.
const RRF_K: f64 = 60.0;
/// A ranked chunk: its index in its revision and its excerpt.
struct Ranked {
    chunk_index: usize,
    excerpt: ResourceExcerpt,
}
/// Searches a knowledge base's current members for `query`. Without a query
/// vector, or when no member chunk has a vector from its embedder, chunks are
/// ranked by keyword; otherwise the keyword and vector rankings are fused
/// with reciprocal rank fusion. The store returns only chunks containing a
/// query term plus the corpus size, so keyword scores equal a full scan.
pub(super) fn search_in(
    reader: &mut ResourceReader<'_>,
    id: &str,
    expected_revision: Option<u64>,
    query: &str,
    limit: usize,
    query_vector: Option<&QueryVector>,
) -> Result<KnowledgeSearchResult> {
    if query.trim().is_empty() || query.chars().count() > 4096 || !(1..=12).contains(&limit) {
        return Err(invalid(
            "Keyword query must contain 1 to 4096 characters and search limit must be 1 to 12",
        ));
    }
    let knowledge = reader
        .knowledge(id)?
        .ok_or_else(|| missing("knowledge base", id))?;
    check_knowledge_current(&knowledge, expected_revision.unwrap_or(knowledge.revision))?;
    let terms: HashSet<_> = tokens(query).into_iter().collect();
    if terms.is_empty() || terms.len() > 512 {
        return Err(invalid(
            "Keyword query must contain at most 512 searchable terms",
        ));
    }
    let members = &knowledge
        .revisions
        .last()
        .ok_or_else(|| invalid("Knowledge base has no revision"))?
        .members;
    let mut ordered_terms: Vec<String> = terms.iter().cloned().collect();
    ordered_terms.sort();
    let corpus = reader.search_corpus(members, &ordered_terms, MAX_SEARCH_CANDIDATES + 1)?;
    let vectors = match query_vector {
        Some(query) => reader.member_vectors(members, &query.embedder)?,
        None => vec![],
    };
    let hybrid = query_vector.filter(|_| !vectors.is_empty());
    let collection = CollectionRef {
        id: id.into(),
        expected_revision: Some(knowledge.revision),
    };
    let over_cap = corpus.candidates.len() > MAX_SEARCH_CANDIDATES;
    let Some(query_vector) = hybrid else {
        if over_cap {
            return Err(invalid(
                "Keyword query matches more than 8192 chunks; use more specific terms",
            ));
        }
        let keyword = keyword_ranking(
            id,
            knowledge.revision,
            &terms,
            corpus.candidates,
            corpus.total_chunks,
        );
        return Ok(KnowledgeSearchResult {
            collection,
            retrieval_mode: "keyword".into(),
            excerpts: keyword
                .into_iter()
                .take(limit)
                .map(|ranked| ranked.excerpt)
                .collect(),
            coverage: None,
        });
    };
    // A keyword match set over the cap drops out; vectors still rank.
    let keyword = if over_cap {
        vec![]
    } else {
        keyword_ranking(
            id,
            knowledge.revision,
            &terms,
            corpus.candidates,
            corpus.total_chunks,
        )
    };
    let mut semantic: Vec<(f32, &ChunkVector)> = vectors
        .iter()
        .filter_map(|row| cosine(&query_vector.vector, &row.vector).map(|score| (score, row)))
        .collect();
    semantic.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.1.source.id.cmp(&b.1.source.id))
            .then_with(|| a.1.source.revision.cmp(&b.1.source.revision))
            .then_with(|| a.1.chunk_index.cmp(&b.1.chunk_index))
    });
    let mut fused: HashMap<(String, u64, usize), (f64, Option<ResourceExcerpt>)> = HashMap::new();
    for (rank, ranked) in keyword.into_iter().take(FUSION_DEPTH).enumerate() {
        let key = (
            ranked.excerpt.source.id.clone(),
            ranked.excerpt.source.revision,
            ranked.chunk_index,
        );
        fused.insert(
            key,
            (1.0 / (RRF_K + rank as f64 + 1.0), Some(ranked.excerpt)),
        );
    }
    for (rank, (_, row)) in semantic.iter().take(FUSION_DEPTH).enumerate() {
        let entry = fused
            .entry((row.source.id.clone(), row.source.revision, row.chunk_index))
            .or_insert((0.0, None));
        entry.0 += 1.0 / (RRF_K + rank as f64 + 1.0);
    }
    // Chunks only the vectors found are read for their excerpts.
    let unread: Vec<(ResourceRef, usize)> = fused
        .iter()
        .filter(|(_, (_, excerpt))| excerpt.is_none())
        .map(|((id, revision, chunk_index), _)| {
            (
                ResourceRef {
                    id: id.clone(),
                    revision: *revision,
                },
                *chunk_index,
            )
        })
        .collect();
    for chunk in reader.member_chunks(&unread)? {
        if let Some(entry) = fused.get_mut(&(
            chunk.source.id.clone(),
            chunk.source.revision,
            chunk.chunk_index,
        )) {
            entry.1 = Some(make_excerpt(
                &chunk.source,
                &chunk.display_name,
                &chunk.content_hash,
                chunk.chunk_index,
                chunk.chunk,
                Some((id, knowledge.revision)),
            ));
        }
    }
    let mut ranked: Vec<(f64, ResourceExcerpt)> = fused
        .into_values()
        .filter_map(|(score, excerpt)| excerpt.map(|excerpt| (score, excerpt)))
        .collect();
    ranked.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(a.1.citation_id.cmp(&b.1.citation_id))
    });
    ranked.truncate(limit);
    Ok(KnowledgeSearchResult {
        collection,
        retrieval_mode: "hybrid".into(),
        excerpts: ranked.into_iter().map(|(_, excerpt)| excerpt).collect(),
        coverage: Some(SearchCoverage {
            embedded: vectors.len(),
            chunks: corpus.total_chunks,
        }),
    })
}
/// Cosine similarity, or `None` for vectors that cannot be compared.
fn cosine(a: &[f32], b: &[f32]) -> Option<f32> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    let (dot, a_norm, b_norm) = a
        .iter()
        .zip(b)
        .fold((0.0_f32, 0.0_f32, 0.0_f32), |sum, (a, b)| {
            (sum.0 + a * b, sum.1 + a * a, sum.2 + b * b)
        });
    let score = dot / (a_norm.sqrt() * b_norm.sqrt());
    score.is_finite().then_some(score)
}
/// Keyword candidates ranked by term frequency times rarity, best first.
fn keyword_ranking(
    id: &str,
    knowledge_revision: u64,
    terms: &HashSet<String>,
    candidates: Vec<CandidateChunk>,
    total_chunks: usize,
) -> Vec<Ranked> {
    let mut chunks = Vec::new();
    let mut document_frequency: HashMap<String, usize> = HashMap::new();
    for candidate in candidates {
        let mut hits = HashMap::new();
        for token in tokens(&candidate.chunk.text) {
            if terms.contains(&token) {
                *hits.entry(token).or_insert(0) += 1;
            }
        }
        for term in hits.keys() {
            *document_frequency.entry(term.clone()).or_insert(0) += 1;
        }
        let excerpt = make_excerpt(
            &candidate.source,
            &candidate.display_name,
            &candidate.content_hash,
            candidate.chunk_index,
            candidate.chunk,
            Some((id, knowledge_revision)),
        );
        chunks.push((candidate.chunk_index, excerpt, hits));
    }
    let count = total_chunks as f64;
    let mut ranked: Vec<(f64, Ranked)> = chunks
        .into_iter()
        .filter(|(_, _, hits)| !hits.is_empty())
        .map(|(chunk_index, excerpt, hits)| {
            let score: f64 = hits
                .iter()
                .map(|(term, hits)| {
                    let rarity = ((count + 1.0)
                        / (*document_frequency.get(term).expect("counted term") as f64 + 1.0))
                        .ln()
                        + 1.0;
                    rarity * (1.0 + ((*hits).min(8) as f64).ln())
                })
                .sum();
            (
                score,
                Ranked {
                    chunk_index,
                    excerpt,
                },
            )
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(a.1.excerpt.citation_id.cmp(&b.1.excerpt.citation_id))
    });
    ranked.into_iter().map(|(_, ranked)| ranked).collect()
}
impl StardustResourceContext for StardustResourcesService {
    fn resolve_context(&self, request: &ResourceContextRequest) -> Result<ResolvedResourceContext> {
        if request.attachment_refs.len() > 8
            || request.note_refs.len() > 8
            || request.knowledge_base_refs.len() > 4
        {
            return Err(invalid(
                "Context supports at most eight attachments, eight notes and four knowledge bases",
            ));
        }
        // Every reference resolves against one snapshot.
        self.store.read_resources(|reader| {
            let mut snapshot = ResourceContextSnapshot::default();
            let mut direct_ids = HashSet::new();
            let mut chars = 0usize;
            let mut encoded_images = 0usize;
            for (reference, is_note) in request
                .attachment_refs
                .iter()
                .map(|r| (r, false))
                .chain(request.note_refs.iter().map(|r| (r, true)))
            {
                if !direct_ids.insert(reference.id.as_str()) {
                    return Err(invalid("Duplicate direct resource reference"));
                }
                let record = reader
                    .resource(&reference.id)?
                    .ok_or_else(|| missing("resource", &reference.id))?;
                check_current(&record, reference.revision)?;
                if (record.kind == ResourceKind::Note) != is_note {
                    return Err(invalid("Attachment/note reference kind mismatch"));
                }
                let revision = resource_revision(&record, reference.revision)?;
                snapshot.resources.push(reference.clone());
                if record.kind == ResourceKind::Image {
                    let image = revision
                        .image
                        .as_ref()
                        .ok_or_else(|| invalid("Image revision is missing dimensions"))?;
                    encoded_images = encoded_images
                        .checked_add(revision.byte_len.div_ceil(3) * 4)
                        .ok_or_else(|| invalid("Image budget overflow"))?;
                    if snapshot.images.len() >= 4 || encoded_images > MAX_ENCODED_IMAGE_BYTES {
                        return Err(invalid("Current attachment images exceed four images or 16 MiB encoded; choose smaller images"));
                    }
                    // Read/verify before admission; nonexistent/corrupt blobs never become accepted context.
                    self.original_bytes(record.kind, revision, "")?;
                    snapshot.images.push(ResourceImageRef {
                        source: reference.clone(),
                        display_name: revision.display_name.clone(),
                        blob_hash: revision.content_hash.clone(),
                        mime_type: revision.mime_type.clone(),
                        width: image.width,
                        height: image.height,
                    });
                } else {
                    let (_, pages) = reader.extraction(&reference.id, reference.revision)?;
                    for excerpt in full_pages(reference, revision, &pages) {
                        add_excerpt(&mut snapshot, excerpt, &mut chars)?;
                    }
                }
            }
            let mut collections = HashSet::new();
            for collection in &request.knowledge_base_refs {
                if !collections.insert(collection.id.as_str()) {
                    return Err(invalid("Duplicate knowledge collection reference"));
                }
                let result = search_in(
                    reader,
                    &collection.id,
                    collection.expected_revision,
                    &request.query,
                    6,
                    request.query_vector.as_ref(),
                )?;
                snapshot.collections.push(result.collection);
                // One hybrid collection makes the snapshot hybrid.
                if snapshot.retrieval_mode.as_deref() != Some("hybrid") {
                    snapshot.retrieval_mode = Some(result.retrieval_mode);
                }
                for excerpt in result.excerpts {
                    if !snapshot.resources.contains(&excerpt.source) {
                        snapshot.resources.push(excerpt.source.clone());
                    }
                    add_excerpt(&mut snapshot, excerpt, &mut chars)?;
                }
            }
            Ok(ResolvedResourceContext { snapshot })
        })
    }
    fn embed_query<'a>(&'a self, query: &'a str) -> BoxFuture<'a, Option<QueryVector>> {
        Box::pin(self.query_vector(query))
    }
    fn image_bytes(&self, reference: &ResourceImageRef) -> Result<Vec<u8>> {
        let record = self
            .store
            .read_resources(|reader| reader.resource(&reference.source.id))?
            .ok_or_else(|| missing("image resource", &reference.source.id))?;
        let revision = resource_revision(&record, reference.source.revision)?;
        let image = revision
            .image
            .as_ref()
            .ok_or_else(|| invalid("Historical reference is not an image"))?;
        if record.kind != ResourceKind::Image
            || revision.content_hash != reference.blob_hash
            || revision.mime_type != reference.mime_type
            || revision.display_name != reference.display_name
            || image.width != reference.width
            || image.height != reference.height
        {
            return Err(invalid(
                "Historical image identity does not match immutable metadata",
            ));
        }
        self.original_bytes(record.kind, revision, "")
    }
}
fn add_excerpt(
    snapshot: &mut ResourceContextSnapshot,
    excerpt: ResourceExcerpt,
    chars: &mut usize,
) -> Result<()> {
    *chars = chars
        .checked_add(excerpt.text.chars().count())
        .ok_or_else(|| invalid("Context text budget overflow"))?;
    if *chars > MAX_CONTEXT_CHARS {
        return Err(invalid("Selected source context exceeds 32000 characters; use knowledge retrieval or smaller direct attachments"));
    }
    snapshot.excerpts.push(excerpt);
    Ok(())
}
fn full_pages(
    source: &ResourceRef,
    revision: &ResourceRevision,
    pages: &[ResourcePage],
) -> Vec<ResourceExcerpt> {
    pages
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.text.is_empty())
        .map(|(index, page)| {
            make_excerpt(
                source,
                &revision.display_name,
                &revision.content_hash,
                index,
                TextChunk {
                    page: page.page,
                    line_start: 1,
                    line_end: page.text.split('\n').count() as u32,
                    text: page.text.clone(),
                },
                None,
            )
        })
        .collect()
}
fn make_excerpt(
    source: &ResourceRef,
    display_name: &str,
    content_hash: &str,
    index: usize,
    chunk: TextChunk,
    collection: Option<(&str, u64)>,
) -> ResourceExcerpt {
    ResourceExcerpt {
        citation_id: format!(
            "{}-r{}-p{}-{}-c{}",
            source.id,
            source.revision,
            chunk.page.unwrap_or(0),
            collection
                .map(|(id, revision)| format!("{id}-r{revision}"))
                .unwrap_or_else(|| "direct".into()),
            index
        ),
        source: source.clone(),
        display_name: display_name.into(),
        text: chunk.text,
        content_hash: content_hash.into(),
        page: chunk.page,
        collection_id: collection.map(|(id, _)| id.into()),
        collection_revision: collection.map(|(_, revision)| revision),
        line_start: Some(chunk.line_start),
        line_end: Some(chunk.line_end),
    }
}
