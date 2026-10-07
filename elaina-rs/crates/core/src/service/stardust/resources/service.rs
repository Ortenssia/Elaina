use super::extractors::extract_file;
use super::indexer::{KnowledgeIndexStatus, KnowledgeIndexer};
use crate::domain::stardust::resources::*;
use crate::infra::blob_store::content_hash;
use crate::infra::database::postgres_workbench::PostgresWorkbenchRepository;
use crate::interface::embedding::EmbedRole;
use crate::interface::new_protocol_id;
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::Semaphore;

/// How long a search waits for its query vector before ranking by keyword.
const QUERY_EMBED_WAIT: Duration = Duration::from_secs(3);

/// Files, notes and knowledge bases. Records live in PostgreSQL; original
/// bytes of documents and images live in the repository's blob store. A note's
/// original is its text, so notes write no blob.
pub struct StardustResourcesService {
    pub(super) store: Arc<PostgresWorkbenchRepository>,
    extraction_slots: Arc<Semaphore>,
    indexer: OnceLock<Arc<KnowledgeIndexer>>,
}
impl StardustResourcesService {
    pub fn new(store: Arc<PostgresWorkbenchRepository>) -> Arc<Self> {
        Arc::new(Self {
            store,
            extraction_slots: Arc::new(Semaphore::new(2)),
            indexer: OnceLock::new(),
        })
    }
    /// Attaches the background indexer; membership changes wake it.
    pub fn attach_indexer(&self, indexer: Arc<KnowledgeIndexer>) -> Result<()> {
        self.indexer
            .set(indexer)
            .map_err(|_| invalid("The knowledge indexer is already attached"))
    }
    pub fn knowledge_index_status(&self) -> Result<KnowledgeIndexStatus> {
        self.indexer()?.status()
    }
    /// Runs an index pass now, for example after the model became available.
    pub fn retry_knowledge_index(&self) -> Result<KnowledgeIndexStatus> {
        let indexer = self.indexer()?;
        indexer.wake();
        indexer.status()
    }
    fn indexer(&self) -> Result<&Arc<KnowledgeIndexer>> {
        self.indexer
            .get()
            .ok_or_else(|| AppError::Unsupported("知识库向量索引没有启用".into()))
    }
    /// Wakes the indexer after a knowledge base's membership may have changed.
    fn membership_changed(&self) {
        if let Some(indexer) = self.indexer.get() {
            indexer.wake();
        }
    }
    pub async fn import_file(
        &self,
        display_name: &str,
        mime_hint: Option<&str>,
        bytes: Vec<u8>,
    ) -> Result<ResourceRecord> {
        check_name(display_name)?;
        if bytes.is_empty() || bytes.len() > MAX_DOCUMENT_BYTES {
            return Err(invalid("Imported file must be nonempty and at most 16 MiB"));
        }
        let hint = mime_hint.map(str::to_owned);
        let permit = self
            .extraction_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| {
                invalid("Two document extractions are already active; retry when one completes")
            })?;
        let (bytes, extracted) = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let extracted = extract_file(&bytes, hint.as_deref())?;
            Ok::<_, AppError>((bytes, extracted))
        })
        .await
        .map_err(|e| invalid(&format!("Document extraction worker failed: {e}")))??;
        validate_extracted(&extracted, bytes.len())?;
        if extracted.kind == ResourceKind::Note {
            return Err(invalid("Imported files cannot create note records"));
        }
        self.create_source(display_name, bytes, extracted)
    }
    pub fn create_note(&self, title: &str, text: &str) -> Result<ResourceRecord> {
        check_name(title)?;
        check_note(text)?;
        self.create_source(title, text.as_bytes().to_vec(), note_extraction(text))
    }
    fn create_source(
        &self,
        display_name: &str,
        bytes: Vec<u8>,
        extracted: ExtractedResource,
    ) -> Result<ResourceRecord> {
        let id = new_protocol_id("source");
        let now = now();
        let revision = new_revision(&id, 1, display_name, &now, &bytes, &extracted)?;
        let resource = ResourceRecord {
            id,
            kind: extracted.kind,
            display_name: display_name.into(),
            current_revision: 1,
            deleted: false,
            created_at: now.clone(),
            updated_at: now,
            revisions: vec![revision],
        };
        let original = (extracted.kind != ResourceKind::Note).then_some(bytes.as_slice());
        self.store.create_resource(&resource, &extracted, original)?;
        Ok(resource)
    }
    pub fn save_note(
        &self,
        id: &str,
        expected_revision: u64,
        title: Option<&str>,
        text: &str,
    ) -> Result<ResourceRecord> {
        if let Some(title) = title {
            check_name(title)?;
        }
        check_note(text)?;
        let record = self.read_resource(id)?;
        let display_name = title.unwrap_or(&record.display_name);
        let next = expected_revision
            .checked_add(1)
            .ok_or_else(|| invalid("Note revision exhausted"))?;
        let extracted = note_extraction(text);
        let revision = new_revision(id, next, display_name, &now(), text.as_bytes(), &extracted)?;
        self.store
            .append_note_revision(id, expected_revision, &revision, &extracted)
    }
    pub fn delete_resource(&self, id: &str, expected_revision: u64) -> Result<ResourceRecord> {
        let deleted = self.store.delete_resource(id, expected_revision, &now())?;
        self.membership_changed();
        Ok(deleted)
    }
    pub fn list_resources(&self) -> Result<Vec<ResourceSummary>> {
        self.store.read_resources(|reader| reader.list_resources())
    }
    pub fn read_resource(&self, id: &str) -> Result<ResourceRecord> {
        let record = self
            .store
            .read_resources(|reader| reader.resource(id))?
            .ok_or_else(|| missing("resource", id))?;
        if record.deleted {
            return Err(invalid("Resource was deleted"));
        }
        Ok(record)
    }
    pub fn read_content(
        &self,
        id: &str,
        revision: Option<u64>,
        include_original: bool,
    ) -> Result<ResourceContent> {
        let (record, selected, text, pages) = self.store.read_resources(|reader| {
            let record = reader
                .resource(id)?
                .ok_or_else(|| missing("resource", id))?;
            if revision.is_none() && record.deleted {
                return Err(invalid(
                    "Resource was deleted; only explicit historical revisions remain readable",
                ));
            }
            let selected =
                resource_revision(&record, revision.unwrap_or(record.current_revision))?.clone();
            let (text, pages) = reader.extraction(id, selected.revision)?;
            Ok((record, selected, text, pages))
        })?;
        let original_base64 = if include_original {
            Some(STANDARD.encode(self.original_bytes(record.kind, &selected, &text)?))
        } else {
            None
        };
        Ok(ResourceContent {
            resource: record,
            revision: selected,
            text,
            pages,
            original_base64,
        })
    }
    pub fn create_knowledge(
        &self,
        name: &str,
        members: Vec<ResourceRef>,
    ) -> Result<KnowledgeRecord> {
        check_name(name)?;
        let now = now();
        let record = KnowledgeRecord {
            id: new_protocol_id("knowledge"),
            name: name.into(),
            revision: 1,
            deleted: false,
            created_at: now.clone(),
            updated_at: now.clone(),
            revisions: vec![KnowledgeRevision {
                revision: 1,
                members,
                created_at: now,
            }],
        };
        self.store.create_knowledge(&record)?;
        self.membership_changed();
        Ok(record)
    }
    pub fn update_knowledge(
        &self,
        id: &str,
        expected_revision: u64,
        name: &str,
        members: Vec<ResourceRef>,
    ) -> Result<KnowledgeRecord> {
        check_name(name)?;
        let updated = self
            .store
            .update_knowledge(id, expected_revision, name, &members, &now())?;
        self.membership_changed();
        Ok(updated)
    }
    pub fn delete_knowledge(&self, id: &str, expected_revision: u64) -> Result<KnowledgeRecord> {
        let deleted = self.store.delete_knowledge(id, expected_revision, &now())?;
        self.membership_changed();
        Ok(deleted)
    }
    pub fn list_knowledge(&self) -> Result<Vec<KnowledgeSummary>> {
        self.store.read_resources(|reader| reader.list_knowledge())
    }
    pub fn read_knowledge(&self, id: &str) -> Result<KnowledgeRecord> {
        let record = self
            .store
            .read_resources(|reader| reader.knowledge(id))?
            .ok_or_else(|| missing("knowledge base", id))?;
        if record.deleted {
            return Err(invalid("Knowledge base was deleted"));
        }
        Ok(record)
    }
    /// Searches a knowledge base: hybrid when the query could be embedded and
    /// members have vectors, keyword otherwise.
    pub async fn search(
        &self,
        id: &str,
        expected_revision: Option<u64>,
        query: &str,
        limit: usize,
    ) -> Result<KnowledgeSearchResult> {
        let query_vector = self.query_vector(query).await;
        self.store.read_resources(|reader| {
            super::resolver::search_in(
                reader,
                id,
                expected_revision,
                query,
                limit,
                query_vector.as_ref(),
            )
        })
    }
    /// `query` embedded by the indexer's embedder within `QUERY_EMBED_WAIT`.
    /// `None` (no indexer, a model that is loading or failed, a timeout)
    /// means a keyword search; a request to an unloaded model starts it.
    pub(super) async fn query_vector(&self, query: &str) -> Option<QueryVector> {
        let embedder = self.indexer.get()?.embedder().clone();
        let texts = [query.to_owned()];
        match tokio::time::timeout(QUERY_EMBED_WAIT, embedder.embed(EmbedRole::Query, &texts))
            .await
        {
            Ok(Ok(mut vectors)) if vectors.len() == 1 => Some(QueryVector {
                embedder: embedder.identity().to_owned(),
                vector: vectors.remove(0),
            }),
            _ => None,
        }
    }
    /// Original bytes of a revision, checked against its hash and length.
    /// `text` is the revision's extracted text, which is a note's original.
    pub(super) fn original_bytes(
        &self,
        kind: ResourceKind,
        revision: &ResourceRevision,
        text: &str,
    ) -> Result<Vec<u8>> {
        let bytes = if kind == ResourceKind::Note {
            let bytes = text.as_bytes().to_vec();
            if content_hash(&bytes) != revision.content_hash {
                return Err(invalid("Note text does not match its immutable revision"));
            }
            bytes
        } else {
            self.store.read_blob(&revision.content_hash, MAX_DOCUMENT_BYTES)?
        };
        if bytes.len() != revision.byte_len {
            return Err(invalid(
                "Original size does not match immutable revision",
            ));
        }
        Ok(bytes)
    }
}
fn new_revision(
    id: &str,
    revision: u64,
    display_name: &str,
    now: &str,
    bytes: &[u8],
    extracted: &ExtractedResource,
) -> Result<ResourceRevision> {
    validate_extracted(extracted, bytes.len())?;
    let text_hash = if extracted.kind != ResourceKind::Image {
        Some(content_hash(&serde_json::to_vec(extracted)?))
    } else {
        None
    };
    Ok(ResourceRevision {
        resource_id: id.into(),
        revision,
        display_name: display_name.into(),
        mime_type: extracted.mime_type.clone(),
        content_hash: content_hash(bytes),
        byte_len: bytes.len(),
        text_hash,
        text_chars: extracted.text.chars().count(),
        page_count: extracted.pages.len(),
        image: extracted.image.clone(),
        created_at: now.into(),
    })
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
