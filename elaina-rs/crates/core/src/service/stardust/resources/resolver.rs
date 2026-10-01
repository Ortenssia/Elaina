//! Local keyword retrieval over explicit immutable collection membership.
use super::service::{
    check_current, check_knowledge_current, invalid, missing, resource_revision,
    StardustResourcesService,
};
use crate::domain::stardust::resources::*;
use crate::infra::database::json_stardust_resources::ResourceCatalog;
use crate::interface::stardust_resources::StardustResourceContext;
use crate::Result;
use std::collections::{HashMap, HashSet};

const CHUNK_CHARS: usize = 1024;
const MAX_SEARCH_CHUNKS: usize = 8192;
struct Chunk {
    excerpt: ResourceExcerpt,
    hits: HashMap<String, usize>,
}
impl StardustResourcesService {
    pub(super) fn search_catalog(
        &self,
        catalog: &ResourceCatalog,
        id: &str,
        expected_revision: Option<u64>,
        query: &str,
        limit: usize,
    ) -> Result<KnowledgeSearchResult> {
        if query.trim().is_empty() || query.chars().count() > 4096 || !(1..=12).contains(&limit) {
            return Err(invalid(
                "Keyword query must contain 1 to 4096 characters and search limit must be 1 to 12",
            ));
        }
        let knowledge = catalog
            .knowledge_bases
            .get(id)
            .ok_or_else(|| missing("knowledge base", id))?;
        check_knowledge_current(knowledge, expected_revision.unwrap_or(knowledge.revision))?;
        let terms: HashSet<_> = tokens(query).into_iter().collect();
        if terms.is_empty() || terms.len() > 512 {
            return Err(invalid(
                "Keyword query must contain at most 512 searchable terms",
            ));
        }
        let mut chunks = Vec::new();
        let mut document_frequency: HashMap<String, usize> = HashMap::new();
        for member in &knowledge
            .revisions
            .last()
            .expect("validated membership")
            .members
        {
            let resource = catalog
                .resources
                .get(&member.id)
                .ok_or_else(|| missing("member resource", &member.id))?;
            if resource.deleted {
                return Err(invalid("Knowledge membership contains a deleted resource"));
            }
            let revision = resource_revision(resource, member.revision)?;
            let extracted = self.extracted(resource, revision)?;
            for excerpt in chunk_pages(
                member,
                revision,
                &extracted.pages,
                Some((id, knowledge.revision)),
            ) {
                if chunks.len() >= MAX_SEARCH_CHUNKS {
                    return Err(invalid(
                        "Knowledge corpus exceeds 8192 keyword chunks; use smaller collections",
                    ));
                }
                let mut hits = HashMap::new();
                for token in tokens(&excerpt.text) {
                    if terms.contains(&token) {
                        *hits.entry(token).or_insert(0) += 1;
                    }
                }
                for term in hits.keys() {
                    *document_frequency.entry(term.clone()).or_insert(0) += 1;
                }
                chunks.push(Chunk { excerpt, hits });
            }
        }
        let count = chunks.len() as f64;
        let mut ranked: Vec<_> = chunks
            .into_iter()
            .filter(|chunk| !chunk.hits.is_empty())
            .map(|chunk| {
                let score: f64 = chunk
                    .hits
                    .iter()
                    .map(|(term, hits)| {
                        let rarity = ((count + 1.0)
                            / (*document_frequency.get(term).expect("counted term") as f64 + 1.0))
                            .ln()
                            + 1.0;
                        rarity * (1.0 + ((*hits).min(8) as f64).ln())
                    })
                    .sum();
                (score, chunk.excerpt)
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then(a.1.citation_id.cmp(&b.1.citation_id))
        });
        ranked.truncate(limit);
        Ok(KnowledgeSearchResult {
            collection: CollectionRef {
                id: id.into(),
                expected_revision: Some(knowledge.revision),
            },
            retrieval_mode: "keyword".into(),
            excerpts: ranked.into_iter().map(|(_, excerpt)| excerpt).collect(),
        })
    }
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
        let catalog = self.store.snapshot()?;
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
            let record = catalog
                .resources
                .get(&reference.id)
                .ok_or_else(|| missing("resource", &reference.id))?;
            check_current(record, reference.revision)?;
            if (record.kind == ResourceKind::Note) != is_note {
                return Err(invalid("Attachment/note reference kind mismatch"));
            }
            let revision = resource_revision(record, reference.revision)?;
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
                self.original_bytes(revision)?;
                snapshot.images.push(ResourceImageRef {
                    source: reference.clone(),
                    display_name: revision.display_name.clone(),
                    blob_hash: revision.content_hash.clone(),
                    mime_type: revision.mime_type.clone(),
                    width: image.width,
                    height: image.height,
                });
            } else {
                let extracted = self.extracted(record, revision)?;
                for excerpt in full_pages(reference, revision, &extracted.pages) {
                    add_excerpt(&mut snapshot, excerpt, &mut chars)?;
                }
            }
        }
        let mut collections = HashSet::new();
        for collection in &request.knowledge_base_refs {
            if !collections.insert(collection.id.as_str()) {
                return Err(invalid("Duplicate knowledge collection reference"));
            }
            let result = self.search_catalog(
                &catalog,
                &collection.id,
                collection.expected_revision,
                &request.query,
                6,
            )?;
            snapshot.collections.push(result.collection);
            snapshot.retrieval_mode = Some("keyword".into());
            for excerpt in result.excerpts {
                if !snapshot.resources.contains(&excerpt.source) {
                    snapshot.resources.push(excerpt.source.clone());
                }
                add_excerpt(&mut snapshot, excerpt, &mut chars)?;
            }
        }
        Ok(ResolvedResourceContext { snapshot })
    }
    fn image_bytes(&self, reference: &ResourceImageRef) -> Result<Vec<u8>> {
        let catalog = self.store.snapshot()?;
        let record = catalog
            .resources
            .get(&reference.source.id)
            .ok_or_else(|| missing("image resource", &reference.source.id))?;
        let revision = resource_revision(record, reference.source.revision)?;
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
        self.original_bytes(revision)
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
                revision,
                page.page,
                1,
                page.text.split('\n').count() as u32,
                index,
                page.text.clone(),
                None,
            )
        })
        .collect()
}
fn chunk_pages(
    source: &ResourceRef,
    revision: &ResourceRevision,
    pages: &[ResourcePage],
    collection: Option<(&str, u64)>,
) -> Vec<ResourceExcerpt> {
    let mut excerpts = Vec::new();
    for page in pages {
        let mut text = String::new();
        let mut count = 0usize;
        let mut line = 1u32;
        let mut start = 1u32;
        for character in page.text.chars() {
            text.push(character);
            count += 1;
            if character == '\n' {
                line += 1;
            }
            if count >= CHUNK_CHARS || character == '\n' && count >= CHUNK_CHARS / 2 {
                let end = if character == '\n' { line - 1 } else { line };
                excerpts.push(make_excerpt(
                    source,
                    revision,
                    page.page,
                    start,
                    end,
                    excerpts.len(),
                    std::mem::take(&mut text),
                    collection,
                ));
                count = 0;
                start = line;
            }
        }
        if !text.is_empty() {
            excerpts.push(make_excerpt(
                source,
                revision,
                page.page,
                start,
                line,
                excerpts.len(),
                text,
                collection,
            ));
        }
    }
    excerpts
}
fn make_excerpt(
    source: &ResourceRef,
    revision: &ResourceRevision,
    page: Option<u32>,
    start: u32,
    end: u32,
    index: usize,
    text: String,
    collection: Option<(&str, u64)>,
) -> ResourceExcerpt {
    ResourceExcerpt {
        citation_id: format!(
            "{}-r{}-p{}-{}-c{}",
            source.id,
            source.revision,
            page.unwrap_or(0),
            collection
                .map(|(id, revision)| format!("{id}-r{revision}"))
                .unwrap_or_else(|| "direct".into()),
            index
        ),
        source: source.clone(),
        display_name: revision.display_name.clone(),
        text,
        content_hash: revision.content_hash.clone(),
        page,
        collection_id: collection.map(|(id, _)| id.into()),
        collection_revision: collection.map(|(_, revision)| revision),
        line_start: Some(start),
        line_end: Some(end),
    }
}
fn tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut word_chars = 0usize;
    let mut previous = None;
    for character in text.chars() {
        let cjk = matches!(character as u32,0x3040..=0x30ff|0x3400..=0x9fff|0xac00..=0xd7af|0x20000..=0x2ffff);
        if cjk {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
                word_chars = 0;
            }
            tokens.push(character.to_string());
            if let Some(last) = previous {
                tokens.push(format!("{last}{character}"));
            }
            previous = Some(character);
        } else {
            previous = None;
            if character.is_alphanumeric() {
                for lower in character.to_lowercase() {
                    word.push(lower);
                    word_chars += 1;
                }
                if word_chars >= 64 {
                    tokens.push(std::mem::take(&mut word));
                    word_chars = 0;
                }
            } else if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
                word_chars = 0;
            }
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    tokens
}
