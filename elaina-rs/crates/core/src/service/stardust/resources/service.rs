use super::extractors::extract_file;
use crate::domain::stardust::resources::*;
use crate::infra::database::json_stardust_resources::{
    content_hash, valid_name, JsonStardustResourceStore, ResourceCatalog, MAX_EXTRACTION_BYTES,
    MAX_KNOWLEDGE_REVISIONS, MAX_MEMBERS, MAX_RESOURCE_REVISIONS,
};
use crate::interface::new_protocol_id;
use crate::{AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Semaphore;

pub struct StardustResourcesService {
    pub store: Arc<JsonStardustResourceStore>,
    extraction_slots: Arc<Semaphore>,
}
impl StardustResourcesService {
    /// The injected project/data base owns Data/Runtime/Stardust/resources.
    pub fn new(root: &Path) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            store: Arc::new(JsonStardustResourceStore::open(
                root.join("Data")
                    .join("Runtime")
                    .join("Stardust")
                    .join("resources"),
            )?),
            extraction_slots: Arc::new(Semaphore::new(2)),
        }))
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
        let (revision, blobs) = revision_blobs(&id, 1, display_name, &now, bytes, &extracted)?;
        let resource = ResourceRecord {
            id: id.clone(),
            kind: extracted.kind,
            display_name: display_name.into(),
            current_revision: 1,
            deleted: false,
            created_at: now.clone(),
            updated_at: now,
            revisions: vec![revision],
        };
        self.store.transact(&blobs, |catalog| {
            catalog.resources.insert(id, resource.clone());
            Ok(resource)
        })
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
        let now = now();
        let (revision, blobs) = revision_blobs(
            id,
            next,
            display_name,
            &now,
            text.as_bytes().to_vec(),
            &note_extraction(text),
        )?;
        self.store.transact(&blobs, |catalog| {
            let record = catalog
                .resources
                .get_mut(id)
                .ok_or_else(|| missing("resource", id))?;
            check_current(record, expected_revision)?;
            if record.kind != ResourceKind::Note {
                return Err(invalid("Only notes can be edited"));
            }
            if record.revisions.len() >= MAX_RESOURCE_REVISIONS {
                return Err(invalid(
                    "Note reached its 32-revision limit; create a new note",
                ));
            }
            if let Some(title) = title {
                record.display_name = title.into();
            }
            record.current_revision = next;
            record.updated_at = now;
            record.revisions.push(revision);
            Ok(record.clone())
        })
    }
    pub fn delete_resource(&self, id: &str, expected_revision: u64) -> Result<ResourceRecord> {
        self.store.transact(&[], |catalog| {
            let record = catalog
                .resources
                .get_mut(id)
                .ok_or_else(|| missing("resource", id))?;
            check_current(record, expected_revision)?;
            record.deleted = true;
            record.updated_at = now();
            let result = record.clone();
            for knowledge in catalog.knowledge_bases.values_mut().filter(|k| !k.deleted) {
                let mut members = knowledge
                    .revisions
                    .last()
                    .expect("validated revisions")
                    .members
                    .clone();
                let previous = members.len();
                members.retain(|member| member.id != id);
                if members.len() != previous {
                    advance_knowledge(knowledge, members)?;
                }
            }
            Ok(result)
        })
    }
    pub fn list_resources(&self) -> Result<Vec<ResourceSummary>> {
        let mut resources: Vec<_> = self
            .store
            .snapshot()?
            .resources
            .values()
            .filter(|r| !r.deleted)
            .map(|r| ResourceSummary {
                id: r.id.clone(),
                kind: r.kind,
                display_name: r.display_name.clone(),
                current_revision: r.current_revision,
                deleted: r.deleted,
                created_at: r.created_at.clone(),
                updated_at: r.updated_at.clone(),
                latest: r.revisions.last().expect("validated revisions").clone(),
            })
            .collect();
        resources.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(resources)
    }
    pub fn read_resource(&self, id: &str) -> Result<ResourceRecord> {
        let record = self
            .store
            .snapshot()?
            .resources
            .get(id)
            .cloned()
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
        let record = self
            .store
            .snapshot()?
            .resources
            .get(id)
            .cloned()
            .ok_or_else(|| missing("resource", id))?;
        if revision.is_none() && record.deleted {
            return Err(invalid(
                "Resource was deleted; only explicit historical revisions remain readable",
            ));
        }
        let selected =
            resource_revision(&record, revision.unwrap_or(record.current_revision))?.clone();
        let extracted = self.extracted(&record, &selected)?;
        let original_base64 = if include_original {
            Some(STANDARD.encode(self.original_bytes(&selected)?))
        } else {
            None
        };
        Ok(ResourceContent {
            resource: record,
            revision: selected,
            text: extracted.text,
            pages: extracted.pages,
            original_base64,
        })
    }
    pub fn create_knowledge(
        &self,
        name: &str,
        members: Vec<ResourceRef>,
    ) -> Result<KnowledgeRecord> {
        check_name(name)?;
        let id = new_protocol_id("knowledge");
        let now = now();
        self.store.transact(&[], |catalog| {
            validate_members(catalog, &members)?;
            let record = KnowledgeRecord {
                id: id.clone(),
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
            catalog.knowledge_bases.insert(id, record.clone());
            Ok(record)
        })
    }
    pub fn update_knowledge(
        &self,
        id: &str,
        expected_revision: u64,
        name: &str,
        members: Vec<ResourceRef>,
    ) -> Result<KnowledgeRecord> {
        check_name(name)?;
        self.store.transact(&[], |catalog| {
            validate_members(catalog, &members)?;
            let record = catalog
                .knowledge_bases
                .get_mut(id)
                .ok_or_else(|| missing("knowledge base", id))?;
            check_knowledge_current(record, expected_revision)?;
            advance_knowledge(record, members)?;
            record.name = name.into();
            Ok(record.clone())
        })
    }
    pub fn delete_knowledge(&self, id: &str, expected_revision: u64) -> Result<KnowledgeRecord> {
        self.store.transact(&[], |catalog| {
            let record = catalog
                .knowledge_bases
                .get_mut(id)
                .ok_or_else(|| missing("knowledge base", id))?;
            check_knowledge_current(record, expected_revision)?;
            // Tombstoning does not discard membership or consume a content revision.
            record.deleted = true;
            record.updated_at = now();
            Ok(record.clone())
        })
    }
    pub fn list_knowledge(&self) -> Result<Vec<KnowledgeSummary>> {
        let mut records: Vec<_> = self
            .store
            .snapshot()?
            .knowledge_bases
            .values()
            .filter(|k| !k.deleted)
            .map(|k| KnowledgeSummary {
                id: k.id.clone(),
                name: k.name.clone(),
                revision: k.revision,
                deleted: k.deleted,
                created_at: k.created_at.clone(),
                updated_at: k.updated_at.clone(),
                members: k
                    .revisions
                    .last()
                    .expect("validated revisions")
                    .members
                    .clone(),
            })
            .collect();
        records.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        Ok(records)
    }
    pub fn read_knowledge(&self, id: &str) -> Result<KnowledgeRecord> {
        let record = self
            .store
            .snapshot()?
            .knowledge_bases
            .get(id)
            .cloned()
            .ok_or_else(|| missing("knowledge base", id))?;
        if record.deleted {
            return Err(invalid("Knowledge base was deleted"));
        }
        Ok(record)
    }
    pub fn search(
        &self,
        id: &str,
        expected_revision: Option<u64>,
        query: &str,
        limit: usize,
    ) -> Result<KnowledgeSearchResult> {
        self.search_catalog(&self.store.snapshot()?, id, expected_revision, query, limit)
    }
    pub(super) fn extracted(
        &self,
        record: &ResourceRecord,
        revision: &ResourceRevision,
    ) -> Result<ExtractedResource> {
        if record.kind == ResourceKind::Image {
            return Ok(ExtractedResource {
                kind: ResourceKind::Image,
                mime_type: revision.mime_type.clone(),
                text: String::new(),
                pages: vec![],
                image: revision.image.clone(),
            });
        }
        let hash = revision
            .text_hash
            .as_ref()
            .ok_or_else(|| invalid("Text revision has no extraction blob"))?;
        let extracted: ExtractedResource =
            serde_json::from_slice(&self.store.read_blob(hash, MAX_EXTRACTION_BYTES)?)?;
        validate_extracted(&extracted, revision.byte_len)?;
        if extracted.kind != record.kind
            || extracted.mime_type != revision.mime_type
            || extracted.text.chars().count() != revision.text_chars
            || extracted.pages.len() != revision.page_count
        {
            return Err(invalid(
                "Extraction blob does not match immutable revision metadata",
            ));
        }
        Ok(extracted)
    }
    pub(super) fn original_bytes(&self, revision: &ResourceRevision) -> Result<Vec<u8>> {
        let bytes = self
            .store
            .read_blob(&revision.content_hash, MAX_DOCUMENT_BYTES)?;
        if bytes.len() != revision.byte_len {
            return Err(invalid(
                "Original blob size does not match immutable revision",
            ));
        }
        Ok(bytes)
    }
}
pub(super) fn resource_revision(
    record: &ResourceRecord,
    revision: u64,
) -> Result<&ResourceRevision> {
    record
        .revisions
        .iter()
        .find(|r| r.revision == revision)
        .ok_or_else(|| invalid("Requested resource revision does not exist"))
}
pub(super) fn check_current(record: &ResourceRecord, expected_revision: u64) -> Result<()> {
    if record.deleted {
        return Err(invalid("Resource was deleted"));
    }
    if record.current_revision != expected_revision {
        return Err(invalid(
            "resource_revision_conflict: refresh the resource before using or saving it",
        ));
    }
    Ok(())
}
pub(super) fn check_knowledge_current(record: &KnowledgeRecord, expected: u64) -> Result<()> {
    if record.deleted {
        return Err(invalid("Knowledge base was deleted"));
    }
    if record.revision != expected {
        return Err(invalid(
            "knowledge_revision_conflict: refresh the collection",
        ));
    }
    Ok(())
}
fn validate_members(catalog: &ResourceCatalog, members: &[ResourceRef]) -> Result<()> {
    if members.len() > MAX_MEMBERS {
        return Err(invalid("Knowledge base supports at most 128 members"));
    }
    let mut seen = std::collections::HashSet::new();
    for member in members {
        if !seen.insert(member.id.as_str()) {
            return Err(invalid("Duplicate knowledge member"));
        }
        let record = catalog
            .resources
            .get(&member.id)
            .ok_or_else(|| missing("resource", &member.id))?;
        if record.deleted || record.kind == ResourceKind::Image {
            return Err(invalid(
                "Knowledge membership requires a live document or note",
            ));
        }
        resource_revision(record, member.revision)?;
    }
    Ok(())
}
fn advance_knowledge(record: &mut KnowledgeRecord, members: Vec<ResourceRef>) -> Result<()> {
    if record.revisions.len() >= MAX_KNOWLEDGE_REVISIONS {
        return Err(invalid("Knowledge base reached its 64-revision limit"));
    }
    record.revision = record
        .revision
        .checked_add(1)
        .ok_or_else(|| invalid("Knowledge revision exhausted"))?;
    record.updated_at = now();
    record.revisions.push(KnowledgeRevision {
        revision: record.revision,
        members,
        created_at: record.updated_at.clone(),
    });
    Ok(())
}
fn revision_blobs(
    id: &str,
    revision: u64,
    display_name: &str,
    now: &str,
    bytes: Vec<u8>,
    extracted: &ExtractedResource,
) -> Result<(ResourceRevision, Vec<(String, Vec<u8>)>)> {
    validate_extracted(extracted, bytes.len())?;
    let hash = content_hash(&bytes);
    let byte_len = bytes.len();
    let mut blobs = vec![(hash.clone(), bytes)];
    let text_hash = if extracted.kind != ResourceKind::Image {
        let text_bytes = serde_json::to_vec(extracted)?;
        if text_bytes.len() > MAX_EXTRACTION_BYTES {
            return Err(invalid("Extraction serialization exceeds its bound"));
        }
        let hash = content_hash(&text_bytes);
        blobs.push((hash.clone(), text_bytes));
        Some(hash)
    } else {
        None
    };
    Ok((
        ResourceRevision {
            resource_id: id.into(),
            revision,
            display_name: display_name.into(),
            mime_type: extracted.mime_type.clone(),
            content_hash: hash,
            byte_len,
            text_hash,
            text_chars: extracted.text.chars().count(),
            page_count: extracted.pages.len(),
            image: extracted.image.clone(),
            created_at: now.into(),
        },
        blobs,
    ))
}
fn validate_extracted(extracted: &ExtractedResource, byte_len: usize) -> Result<()> {
    if extracted.kind == ResourceKind::Image {
        let image = extracted
            .image
            .as_ref()
            .ok_or_else(|| invalid("Image has no dimensions"))?;
        if byte_len > MAX_IMAGE_BYTES
            || image.width == 0
            || image.height == 0
            || !extracted.text.is_empty()
            || !extracted.pages.is_empty()
        {
            return Err(invalid("Invalid or oversized image extraction"));
        }
    } else if extracted.text.trim().is_empty()
        || extracted.text.len() > MAX_TEXT_BYTES
        || extracted.text.contains('\0')
        || extracted.pages.is_empty()
        || extracted.pages.len() > 200
        || extracted.pages.iter().map(|p| p.text.len()).sum::<usize>() > MAX_TEXT_BYTES
        || extracted.image.is_some()
    {
        return Err(invalid(
            "Document text is empty, unextractable or exceeds 2 MiB; OCR is not available",
        ));
    }
    Ok(())
}
fn note_extraction(text: &str) -> ExtractedResource {
    ExtractedResource {
        kind: ResourceKind::Note,
        mime_type: "text/markdown".into(),
        text: text.into(),
        pages: vec![ResourcePage {
            page: None,
            text: text.into(),
        }],
        image: None,
    }
}
fn check_note(text: &str) -> Result<()> {
    if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES || text.contains('\0') {
        Err(invalid("Note text must be nonempty, contain no NUL and be at most 2 MiB; text was not truncated"))
    } else {
        Ok(())
    }
}
fn check_name(name: &str) -> Result<()> {
    if valid_name(name) {
        Ok(())
    } else {
        Err(invalid(
            "Name must contain 1 to 200 characters and no control characters",
        ))
    }
}
pub(super) fn invalid(message: &str) -> AppError {
    AppError::Parse(message.into())
}
pub(super) fn missing(kind: &str, id: &str) -> AppError {
    AppError::NotFound(format!("Stardust {kind} '{id}' not found"))
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
