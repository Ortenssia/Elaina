//! Files, notes and knowledge bases. Revisions are immutable rows and deletes
//! are tombstones. Each mutation checks the expected revision inside the
//! transaction that applies it; locks are taken on resources before knowledge
//! bases. Reads that combine several records run in one snapshot through
//! `read_resources`.

use std::collections::HashMap;

use tokio_postgres::Row;

use super::{
    escape_like, from_json, to_i32, to_i64, to_json, to_u64, to_usize, PostgresWorkbenchRepository,
};
use crate::domain::stardust::resources::*;
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::Result;

const REVISION_COLUMNS: &str = "v.resource_id,v.revision,v.display_name,v.mime_type,\
                                v.content_hash,v.byte_len,v.text_hash,v.text_chars,\
                                v.page_count,v.image,v.created_at";

/// A member chunk that contains at least one query term as a substring.
#[derive(Debug, Clone)]
pub struct CandidateChunk {
    pub source: ResourceRef,
    pub display_name: String,
    pub content_hash: String,
    pub chunk_index: usize,
    pub chunk: TextChunk,
}

/// Keyword candidates of a membership and the number of chunks it holds.
#[derive(Debug, Clone)]
pub struct SearchCorpus {
    pub total_chunks: usize,
    pub candidates: Vec<CandidateChunk>,
}

/// Read access inside one repeatable-read snapshot.
pub struct ResourceReader<'a> {
    pub(super) tx: PgTransaction<'a>,
}

impl PostgresWorkbenchRepository {
    /// Runs `read` against one read-only snapshot of the materials tables.
    pub fn read_resources<T>(
        &self,
        read: impl FnOnce(&mut ResourceReader<'_>) -> Result<T>,
    ) -> Result<T> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        tx.batch_execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")?;
        let mut reader = ResourceReader { tx };
        let output = read(&mut reader)?;
        reader.tx.commit()?;
        Ok(output)
    }

    /// Inserts a resource with its first revision, extracted content and
    /// keyword chunks. Documents and images pass their `original` bytes, which
    /// are registered in the blob store; a note's original is its text.
    pub fn create_resource(
        &self,
        record: &ResourceRecord,
        extracted: &ExtractedResource,
        original: Option<&[u8]>,
    ) -> Result<()> {
        let [revision] = record.revisions.as_slice() else {
            return Err(invalid("A new resource has exactly one revision"));
        };
        if (record.kind == ResourceKind::Note) != original.is_none() {
            return Err(invalid(
                "Documents and images need their original bytes; notes have none",
            ));
        }
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let blob_hash = original
            .map(|bytes| self.retain_blob(&mut tx, bytes))
            .transpose()?;
        if blob_hash
            .as_ref()
            .is_some_and(|hash| *hash != revision.content_hash)
        {
            return Err(invalid("Original bytes do not match the revision hash"));
        }
        tx.execute(
            "INSERT INTO workbench_resources
             (id,kind,display_name,current_revision,deleted,created_at,updated_at)
             VALUES($1,$2,$3,$4,$5,$6,$7)",
            &[
                &record.id,
                &kind_text(record.kind),
                &record.display_name,
                &to_i64(record.current_revision)?,
                &record.deleted,
                &record.created_at,
                &record.updated_at,
            ],
        )?;
        insert_revision(&mut tx, revision, extracted, blob_hash.as_deref())?;
        tx.commit()
    }

    /// Appends a note revision if the note is live and still at
    /// `expected_revision`. The note takes the revision's display name.
    pub fn append_note_revision(
        &self,
        id: &str,
        expected_revision: u64,
        revision: &ResourceRevision,
        extracted: &ExtractedResource,
    ) -> Result<ResourceRecord> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let record =
            load_resource(&mut tx, id, " FOR UPDATE")?.ok_or_else(|| missing("resource", id))?;
        check_current(&record, expected_revision)?;
        if record.kind != ResourceKind::Note {
            return Err(invalid("Only notes can be edited"));
        }
        if revision.resource_id != id || Some(revision.revision) != expected_revision.checked_add(1)
        {
            return Err(invalid("Note revision does not follow the expected revision"));
        }
        insert_revision(&mut tx, revision, extracted, None)?;
        tx.execute(
            "UPDATE workbench_resources
             SET display_name=$2,current_revision=$3,updated_at=$4 WHERE id=$1",
            &[
                &id,
                &revision.display_name,
                &to_i64(revision.revision)?,
                &revision.created_at,
            ],
        )?;
        let record = load_resource(&mut tx, id, "")?.ok_or_else(|| missing("resource", id))?;
        tx.commit()?;
        Ok(record)
    }

    /// Tombstones a resource at `expected_revision` and gives every live
    /// knowledge base that contained it a new revision without it.
    pub fn delete_resource(
        &self,
        id: &str,
        expected_revision: u64,
        now: &str,
    ) -> Result<ResourceRecord> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let record =
            load_resource(&mut tx, id, " FOR UPDATE")?.ok_or_else(|| missing("resource", id))?;
        check_current(&record, expected_revision)?;
        tx.execute(
            "UPDATE workbench_resources SET deleted=true,updated_at=$2 WHERE id=$1",
            &[&id, &now],
        )?;
        let containing = tx.query(
            "SELECT k.id FROM workbench_knowledge_bases k
             JOIN workbench_knowledge_members m
               ON m.knowledge_id=k.id AND m.knowledge_revision=k.revision
             WHERE NOT k.deleted AND m.resource_id=$1
             ORDER BY k.id
             FOR UPDATE OF k",
            &[&id],
        )?;
        for row in containing {
            let knowledge_id: String = row.get(0);
            let knowledge = load_knowledge(&mut tx, &knowledge_id, "")?
                .ok_or_else(|| missing("knowledge base", &knowledge_id))?;
            let members = current_members(&knowledge)?
                .iter()
                .filter(|member| member.id != id)
                .cloned()
                .collect::<Vec<_>>();
            advance_knowledge(&mut tx, &knowledge, &knowledge.name, &members, now)?;
        }
        let record = load_resource(&mut tx, id, "")?.ok_or_else(|| missing("resource", id))?;
        tx.commit()?;
        Ok(record)
    }

    pub fn create_knowledge(&self, record: &KnowledgeRecord) -> Result<()> {
        let [revision] = record.revisions.as_slice() else {
            return Err(invalid("A new knowledge base has exactly one revision"));
        };
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        check_members(&mut tx, &revision.members)?;
        tx.execute(
            "INSERT INTO workbench_knowledge_bases
             (id,name,revision,deleted,created_at,updated_at)
             VALUES($1,$2,$3,$4,$5,$6)",
            &[
                &record.id,
                &record.name,
                &to_i64(record.revision)?,
                &record.deleted,
                &record.created_at,
                &record.updated_at,
            ],
        )?;
        insert_knowledge_revision(&mut tx, &record.id, revision)?;
        tx.commit()
    }

    /// Renames a knowledge base and replaces its members as a new revision
    /// if it is live and still at `expected_revision`.
    pub fn update_knowledge(
        &self,
        id: &str,
        expected_revision: u64,
        name: &str,
        members: &[ResourceRef],
        now: &str,
    ) -> Result<KnowledgeRecord> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        check_members(&mut tx, members)?;
        let knowledge = load_knowledge(&mut tx, id, " FOR UPDATE")?
            .ok_or_else(|| missing("knowledge base", id))?;
        check_knowledge_current(&knowledge, expected_revision)?;
        advance_knowledge(&mut tx, &knowledge, name, members, now)?;
        let knowledge =
            load_knowledge(&mut tx, id, "")?.ok_or_else(|| missing("knowledge base", id))?;
        tx.commit()?;
        Ok(knowledge)
    }

    /// Tombstones a knowledge base. Its membership history is kept and no
    /// content revision is consumed.
    pub fn delete_knowledge(
        &self,
        id: &str,
        expected_revision: u64,
        now: &str,
    ) -> Result<KnowledgeRecord> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let knowledge = load_knowledge(&mut tx, id, " FOR UPDATE")?
            .ok_or_else(|| missing("knowledge base", id))?;
        check_knowledge_current(&knowledge, expected_revision)?;
        tx.execute(
            "UPDATE workbench_knowledge_bases SET deleted=true,updated_at=$2 WHERE id=$1",
            &[&id, &now],
        )?;
        let knowledge =
            load_knowledge(&mut tx, id, "")?.ok_or_else(|| missing("knowledge base", id))?;
        tx.commit()?;
        Ok(knowledge)
    }
}

impl ResourceReader<'_> {
    /// A resource with its whole revision history, tombstoned or not.
    pub fn resource(&mut self, id: &str) -> Result<Option<ResourceRecord>> {
        load_resource(&mut self.tx, id, "")
    }

    /// Live resources with their current revision, most recently updated
    /// first.
    pub fn list_resources(&mut self) -> Result<Vec<ResourceSummary>> {
        self.tx
            .query(
                &format!(
                    "SELECT r.id,r.kind,r.display_name,r.current_revision,r.deleted,
                            r.created_at,r.updated_at,{REVISION_COLUMNS}
                     FROM workbench_resources r
                     JOIN workbench_resource_revisions v
                       ON v.resource_id=r.id AND v.revision=r.current_revision
                     WHERE NOT r.deleted
                     ORDER BY r.updated_at DESC, r.id"
                ),
                &[],
            )?
            .iter()
            .map(|row| {
                Ok(ResourceSummary {
                    id: row.get(0),
                    kind: parse_kind(row.get(1))?,
                    display_name: row.get(2),
                    current_revision: to_u64(row.get(3))?,
                    deleted: row.get(4),
                    created_at: row.get(5),
                    updated_at: row.get(6),
                    latest: revision_from_row(row, 7)?,
                })
            })
            .collect()
    }

    /// Extracted text and pages of a revision; empty for images.
    pub fn extraction(&mut self, id: &str, revision: u64) -> Result<(String, Vec<ResourcePage>)> {
        let row = self
            .tx
            .query_opt(
                "SELECT extracted_text,pages FROM workbench_resource_revisions
                 WHERE resource_id=$1 AND revision=$2",
                &[&id, &to_i64(revision)?],
            )?
            .ok_or_else(|| invalid("Requested resource revision does not exist"))?;
        let text: Option<String> = row.get(0);
        let pages: Option<serde_json::Value> = row.get(1);
        Ok((
            text.unwrap_or_default(),
            pages.map(from_json).transpose()?.unwrap_or_default(),
        ))
    }

    /// A knowledge base with its whole revision history, tombstoned or not.
    pub fn knowledge(&mut self, id: &str) -> Result<Option<KnowledgeRecord>> {
        load_knowledge(&mut self.tx, id, "")
    }

    /// Live knowledge bases with their current members, most recently updated
    /// first.
    pub fn list_knowledge(&mut self) -> Result<Vec<KnowledgeSummary>> {
        let mut members: HashMap<String, Vec<ResourceRef>> = HashMap::new();
        for row in self.tx.query(
            "SELECT m.knowledge_id,m.resource_id,m.resource_revision
             FROM workbench_knowledge_members m
             JOIN workbench_knowledge_bases k
               ON k.id=m.knowledge_id AND k.revision=m.knowledge_revision
             WHERE NOT k.deleted
             ORDER BY m.knowledge_id, m.position",
            &[],
        )? {
            members.entry(row.get(0)).or_default().push(ResourceRef {
                id: row.get(1),
                revision: to_u64(row.get(2))?,
            });
        }
        self.tx
            .query(
                "SELECT id,name,revision,deleted,created_at,updated_at
                 FROM workbench_knowledge_bases WHERE NOT deleted
                 ORDER BY updated_at DESC, id",
                &[],
            )?
            .iter()
            .map(|row| {
                let id: String = row.get(0);
                Ok(KnowledgeSummary {
                    members: members.remove(&id).unwrap_or_default(),
                    id,
                    name: row.get(1),
                    revision: to_u64(row.get(2))?,
                    deleted: row.get(3),
                    created_at: row.get(4),
                    updated_at: row.get(5),
                })
            })
            .collect()
    }

    /// Chunks of `members` whose search text contains any of `terms`, at most
    /// `limit` of them, plus the members' total chunk count. Fails when a
    /// member resource is missing or deleted.
    pub fn search_corpus(
        &mut self,
        members: &[ResourceRef],
        terms: &[String],
        limit: usize,
    ) -> Result<SearchCorpus> {
        let ids: Vec<&str> = members.iter().map(|member| member.id.as_str()).collect();
        let revisions = members
            .iter()
            .map(|member| to_i64(member.revision))
            .collect::<Result<Vec<_>>>()?;
        if let Some(row) = self.tx.query_opt(
            "SELECT m.id, r.id IS NULL
             FROM unnest($1::text[]) AS m(id)
             LEFT JOIN workbench_resources r ON r.id=m.id
             WHERE r.id IS NULL OR r.deleted
             LIMIT 1",
            &[&ids],
        )? {
            let id: String = row.get(0);
            return Err(if row.get::<_, bool>(1) {
                missing("member resource", &id)
            } else {
                invalid("Knowledge membership contains a deleted resource")
            });
        }
        let total: i64 = self
            .tx
            .query(
                "SELECT count(*) FROM workbench_resource_chunks c
                 JOIN unnest($1::text[], $2::bigint[]) AS m(resource_id, revision)
                   USING (resource_id, revision)",
                &[&ids, &revisions],
            )?
            .first()
            .map(|row| row.get(0))
            .unwrap_or_default();
        let patterns: Vec<String> = terms
            .iter()
            .map(|term| format!("%{}%", escape_like(term)))
            .collect();
        let candidates = self
            .tx
            .query(
                &format!(
                    "SELECT {CANDIDATE_COLUMNS}
                     FROM workbench_resource_chunks c
                     JOIN unnest($1::text[], $2::bigint[]) AS m(resource_id, revision)
                       USING (resource_id, revision)
                     JOIN workbench_resource_revisions v
                       ON v.resource_id=c.resource_id AND v.revision=c.revision
                     WHERE c.search_text LIKE ANY($3::text[])
                     ORDER BY c.resource_id, c.revision, c.chunk_index
                     LIMIT $4"
                ),
                &[&ids, &revisions, &patterns, &to_i64(limit as u64)?],
            )?
            .iter()
            .map(candidate_from_row)
            .collect::<Result<Vec<_>>>()?;
        Ok(SearchCorpus {
            total_chunks: to_usize(total)?,
            candidates,
        })
    }
}

/// The chunk columns `CANDIDATE_COLUMNS` selects, in that order.
pub(super) const CANDIDATE_COLUMNS: &str = "c.resource_id,c.revision,v.display_name,v.content_hash,\
    c.chunk_index,c.page,c.line_start,c.line_end,c.text";
pub(super) fn candidate_from_row(row: &Row) -> Result<CandidateChunk> {
    Ok(CandidateChunk {
        source: ResourceRef {
            id: row.get(0),
            revision: to_u64(row.get(1))?,
        },
        display_name: row.get(2),
        content_hash: row.get(3),
        chunk_index: to_usize(i64::from(row.get::<_, i32>(4)))?,
        chunk: TextChunk {
            page: row.get::<_, Option<i32>>(5).map(to_u32).transpose()?,
            line_start: to_u32(row.get(6))?,
            line_end: to_u32(row.get(7))?,
            text: row.get(8),
        },
    })
}

fn insert_revision(
    tx: &mut PgTransaction<'_>,
    revision: &ResourceRevision,
    extracted: &ExtractedResource,
    blob_hash: Option<&str>,
) -> Result<()> {
    let (text, pages) = if extracted.kind == ResourceKind::Image {
        (None, None)
    } else {
        (Some(extracted.text.as_str()), Some(to_json(&extracted.pages)?))
    };
    tx.execute(
        "INSERT INTO workbench_resource_revisions
         (resource_id,revision,display_name,mime_type,content_hash,byte_len,text_hash,
          text_chars,page_count,image,extracted_text,pages,created_at,blob_hash)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        &[
            &revision.resource_id,
            &to_i64(revision.revision)?,
            &revision.display_name,
            &revision.mime_type,
            &revision.content_hash,
            &to_i64(revision.byte_len as u64)?,
            &revision.text_hash,
            &to_i64(revision.text_chars as u64)?,
            &to_i32(revision.page_count)?,
            &revision.image.as_ref().map(to_json).transpose()?,
            &text,
            &pages,
            &revision.created_at,
            &blob_hash,
        ],
    )?;
    if text.is_none() {
        return Ok(());
    }
    let chunks = chunk_pages(&extracted.pages);
    let mut indexes = Vec::with_capacity(chunks.len());
    let mut pages = Vec::with_capacity(chunks.len());
    let mut starts = Vec::with_capacity(chunks.len());
    let mut ends = Vec::with_capacity(chunks.len());
    let mut texts = Vec::with_capacity(chunks.len());
    let mut search = Vec::with_capacity(chunks.len());
    for (index, chunk) in chunks.iter().enumerate() {
        indexes.push(to_i32(index)?);
        pages.push(chunk.page.map(from_u32).transpose()?);
        starts.push(from_u32(chunk.line_start)?);
        ends.push(from_u32(chunk.line_end)?);
        texts.push(chunk.text.as_str());
        search.push(search_text(&chunk.text));
    }
    tx.execute(
        "INSERT INTO workbench_resource_chunks
         (resource_id,revision,chunk_index,page,line_start,line_end,text,search_text)
         SELECT $1::text,$2::bigint,* FROM unnest($3::int[],$4::int[],$5::int[],$6::int[],$7::text[],$8::text[])",
        &[
            &revision.resource_id,
            &to_i64(revision.revision)?,
            &indexes,
            &pages,
            &starts,
            &ends,
            &texts,
            &search,
        ],
    )?;
    Ok(())
}

/// Loads a resource and its revisions; `lock` is appended to the resource
/// row query (for example " FOR UPDATE").
fn load_resource(
    tx: &mut PgTransaction<'_>,
    id: &str,
    lock: &str,
) -> Result<Option<ResourceRecord>> {
    let Some(row) = tx.query_opt(
        &format!(
            "SELECT id,kind,display_name,current_revision,deleted,created_at,updated_at
             FROM workbench_resources WHERE id=$1{lock}"
        ),
        &[&id],
    )?
    else {
        return Ok(None);
    };
    let revisions = tx
        .query(
            &format!(
                "SELECT {REVISION_COLUMNS} FROM workbench_resource_revisions v
                 WHERE v.resource_id=$1 ORDER BY v.revision"
            ),
            &[&id],
        )?
        .iter()
        .map(|row| revision_from_row(row, 0))
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(ResourceRecord {
        id: row.get(0),
        kind: parse_kind(row.get(1))?,
        display_name: row.get(2),
        current_revision: to_u64(row.get(3))?,
        deleted: row.get(4),
        created_at: row.get(5),
        updated_at: row.get(6),
        revisions,
    }))
}

fn revision_from_row(row: &Row, offset: usize) -> Result<ResourceRevision> {
    let image: Option<serde_json::Value> = row.get(offset + 9);
    Ok(ResourceRevision {
        resource_id: row.get(offset),
        revision: to_u64(row.get(offset + 1))?,
        display_name: row.get(offset + 2),
        mime_type: row.get(offset + 3),
        content_hash: row.get(offset + 4),
        byte_len: to_usize(row.get(offset + 5))?,
        text_hash: row.get(offset + 6),
        text_chars: to_usize(row.get(offset + 7))?,
        page_count: to_usize(i64::from(row.get::<_, i32>(offset + 8)))?,
        image: image.map(from_json).transpose()?,
        created_at: row.get(offset + 10),
    })
}

/// Checks a proposed membership against live resources, holding share locks
/// on them until the transaction ends so they cannot be deleted meanwhile.
fn check_members(tx: &mut PgTransaction<'_>, members: &[ResourceRef]) -> Result<()> {
    check_unique_members(members)?;
    let mut ordered: Vec<&ResourceRef> = members.iter().collect();
    ordered.sort_by(|a, b| a.id.cmp(&b.id));
    for member in ordered {
        let record = load_resource(tx, &member.id, " FOR SHARE")?
            .ok_or_else(|| missing("resource", &member.id))?;
        check_member(&record, member)?;
    }
    Ok(())
}

fn load_knowledge(
    tx: &mut PgTransaction<'_>,
    id: &str,
    lock: &str,
) -> Result<Option<KnowledgeRecord>> {
    let Some(row) = tx.query_opt(
        &format!(
            "SELECT id,name,revision,deleted,created_at,updated_at
             FROM workbench_knowledge_bases WHERE id=$1{lock}"
        ),
        &[&id],
    )?
    else {
        return Ok(None);
    };
    let mut members: HashMap<i64, Vec<ResourceRef>> = HashMap::new();
    for member in tx.query(
        "SELECT knowledge_revision,resource_id,resource_revision
         FROM workbench_knowledge_members WHERE knowledge_id=$1
         ORDER BY knowledge_revision, position",
        &[&id],
    )? {
        members
            .entry(member.get(0))
            .or_default()
            .push(ResourceRef {
                id: member.get(1),
                revision: to_u64(member.get(2))?,
            });
    }
    let revisions = tx
        .query(
            "SELECT revision,created_at FROM workbench_knowledge_revisions
             WHERE knowledge_id=$1 ORDER BY revision",
            &[&id],
        )?
        .iter()
        .map(|revision| {
            let number: i64 = revision.get(0);
            Ok(KnowledgeRevision {
                revision: to_u64(number)?,
                members: members.remove(&number).unwrap_or_default(),
                created_at: revision.get(1),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(KnowledgeRecord {
        id: row.get(0),
        name: row.get(1),
        revision: to_u64(row.get(2))?,
        deleted: row.get(3),
        created_at: row.get(4),
        updated_at: row.get(5),
        revisions,
    }))
}

fn current_members(knowledge: &KnowledgeRecord) -> Result<&[ResourceRef]> {
    knowledge
        .revisions
        .last()
        .map(|revision| revision.members.as_slice())
        .ok_or_else(|| invalid("Knowledge base has no revision"))
}

/// Stores `members` as the next revision of `knowledge` and renames it.
fn advance_knowledge(
    tx: &mut PgTransaction<'_>,
    knowledge: &KnowledgeRecord,
    name: &str,
    members: &[ResourceRef],
    now: &str,
) -> Result<()> {
    let revision = knowledge
        .revision
        .checked_add(1)
        .ok_or_else(|| invalid("Knowledge revision exhausted"))?;
    insert_knowledge_revision(
        tx,
        &knowledge.id,
        &KnowledgeRevision {
            revision,
            members: members.to_vec(),
            created_at: now.into(),
        },
    )?;
    tx.execute(
        "UPDATE workbench_knowledge_bases SET name=$2,revision=$3,updated_at=$4 WHERE id=$1",
        &[&knowledge.id, &name, &to_i64(revision)?, &now],
    )?;
    Ok(())
}

fn insert_knowledge_revision(
    tx: &mut PgTransaction<'_>,
    id: &str,
    revision: &KnowledgeRevision,
) -> Result<()> {
    let number = to_i64(revision.revision)?;
    tx.execute(
        "INSERT INTO workbench_knowledge_revisions (knowledge_id,revision,created_at)
         VALUES($1,$2,$3)",
        &[&id, &number, &revision.created_at],
    )?;
    for (position, member) in revision.members.iter().enumerate() {
        tx.execute(
            "INSERT INTO workbench_knowledge_members
             (knowledge_id,knowledge_revision,position,resource_id,resource_revision)
             VALUES($1,$2,$3,$4,$5)",
            &[
                &id,
                &number,
                &to_i32(position)?,
                &member.id,
                &to_i64(member.revision)?,
            ],
        )?;
    }
    Ok(())
}

fn kind_text(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Document => "document",
        ResourceKind::Image => "image",
        ResourceKind::Note => "note",
    }
}

fn parse_kind(kind: &str) -> Result<ResourceKind> {
    match kind {
        "document" => Ok(ResourceKind::Document),
        "image" => Ok(ResourceKind::Image),
        "note" => Ok(ResourceKind::Note),
        other => Err(crate::AppError::Database(format!(
            "Unknown stored resource kind '{other}'"
        ))),
    }
}

fn from_u32(value: u32) -> Result<i32> {
    to_i32(value as usize)
}

fn to_u32(value: i32) -> Result<u32> {
    u32::try_from(value)
        .map_err(|_| crate::AppError::Database("Negative stored line or page".into()))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::infra::database::postgres_workbench) fn repository() -> PostgresWorkbenchRepository {
        PostgresWorkbenchRepository::new_for_tests().unwrap()
    }

    pub(in crate::infra::database::postgres_workbench) fn note(
        id: &str,
        text: &str,
    ) -> (ResourceRecord, ExtractedResource) {
        let now = "2026-10-05T00:00:00Z".to_string();
        let extracted = note_extraction(text);
        let revision = ResourceRevision {
            resource_id: id.into(),
            revision: 1,
            display_name: id.into(),
            mime_type: extracted.mime_type.clone(),
            content_hash: "0".repeat(64),
            byte_len: text.len(),
            text_hash: Some("1".repeat(64)),
            text_chars: text.chars().count(),
            page_count: 1,
            image: None,
            created_at: now.clone(),
        };
        (
            ResourceRecord {
                id: id.into(),
                kind: ResourceKind::Note,
                display_name: id.into(),
                current_revision: 1,
                deleted: false,
                created_at: now.clone(),
                updated_at: now,
                revisions: vec![revision],
            },
            extracted,
        )
    }

    pub(in crate::infra::database::postgres_workbench) fn knowledge(
        id: &str,
        members: Vec<ResourceRef>,
    ) -> KnowledgeRecord {
        let now = "2026-10-05T00:00:00Z".to_string();
        KnowledgeRecord {
            id: id.into(),
            name: id.into(),
            revision: 1,
            deleted: false,
            created_at: now.clone(),
            updated_at: now.clone(),
            revisions: vec![KnowledgeRevision {
                revision: 1,
                members,
                created_at: now,
            }],
        }
    }

    pub(in crate::infra::database::postgres_workbench) fn reference(id: &str) -> ResourceRef {
        ResourceRef {
            id: id.into(),
            revision: 1,
        }
    }

    #[test]
    fn candidates_match_terms_as_substrings_and_count_the_whole_membership() {
        let repository = repository();
        let long = format!("{}\nneedle_% here", "x".repeat(600));
        for (id, text) in [("a", long.as_str()), ("b", "ΣΟΦΙΑ needle"), ("c", "unrelated")] {
            let (record, extracted) = note(id, text);
            repository.create_resource(&record, &extracted, None).unwrap();
        }
        let members = vec![reference("a"), reference("b"), reference("c")];
        let corpus = repository
            .read_resources(|reader| {
                reader.search_corpus(&members, &["needle_%".into(), "σοφια".into()], 10)
            })
            .unwrap();
        assert_eq!(corpus.total_chunks, 4);
        let found: Vec<_> = corpus
            .candidates
            .iter()
            .map(|c| (c.source.id.as_str(), c.chunk_index))
            .collect();
        assert_eq!(found, vec![("a", 1), ("b", 0)]);
        assert_eq!(corpus.candidates[0].chunk.line_start, 2);
        let limited = repository
            .read_resources(|reader| reader.search_corpus(&members, &["needle".into()], 1))
            .unwrap();
        assert_eq!(limited.candidates.len(), 1);
    }

    #[test]
    fn deleting_a_member_advances_live_knowledge_and_keeps_history() {
        let repository = repository();
        for id in ["kept", "removed"] {
            let (record, extracted) = note(id, id);
            repository.create_resource(&record, &extracted, None).unwrap();
        }
        repository
            .create_knowledge(&knowledge("live", vec![reference("kept"), reference("removed")]))
            .unwrap();
        repository
            .create_knowledge(&knowledge("gone", vec![reference("removed")]))
            .unwrap();
        repository
            .delete_knowledge("gone", 1, "2026-10-05T00:00:01Z")
            .unwrap();
        assert!(repository
            .delete_resource("removed", 2, "2026-10-05T00:00:02Z")
            .is_err());
        let deleted = repository
            .delete_resource("removed", 1, "2026-10-05T00:00:02Z")
            .unwrap();
        assert!(deleted.deleted);
        let (live, gone, listed) = repository
            .read_resources(|reader| {
                Ok((
                    reader.knowledge("live")?.unwrap(),
                    reader.knowledge("gone")?.unwrap(),
                    reader.list_resources()?,
                ))
            })
            .unwrap();
        assert_eq!(live.revision, 2);
        assert_eq!(live.revisions[0].members.len(), 2);
        assert_eq!(live.revisions[1].members, vec![reference("kept")]);
        assert_eq!(gone.revision, 1, "tombstoned knowledge was advanced");
        assert_eq!(listed.len(), 1);
        assert!(repository
            .create_knowledge(&knowledge("late", vec![reference("removed")]))
            .is_err());
    }
}
