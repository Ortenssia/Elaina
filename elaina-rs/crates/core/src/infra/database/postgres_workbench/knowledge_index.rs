//! Vectors of knowledge chunks. A chunk belongs to an immutable revision, so
//! its vector for one embedder is computed once and serves every later
//! search: this table is the Workbench's embedding cache. Only chunks of the
//! current members of live knowledge bases are indexed.

use super::resources::{candidate_from_row, CandidateChunk, ResourceReader, CANDIDATE_COLUMNS};
use super::{to_i32, to_i64, to_u64, to_usize, PostgresWorkbenchRepository};
use crate::domain::stardust::resources::ResourceRef;
use crate::infra::database::postgres::PgExecutor;
use crate::{AppError, Result};

/// Values one vector may hold.
const MAX_DIMENSION: usize = 4096;

/// A member chunk that has no vector for an embedder yet.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingChunk {
    pub source: ResourceRef,
    pub chunk_index: usize,
    pub text: String,
}

/// How much of a live knowledge base's current members one embedder covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeCoverage {
    pub knowledge_id: String,
    pub revision: u64,
    pub chunks: usize,
    pub embedded: usize,
}

/// One chunk's vector.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkVector {
    pub source: ResourceRef,
    pub chunk_index: usize,
    pub vector: Vec<f32>,
}

fn invalid(message: &str) -> AppError {
    AppError::Config(message.into())
}

/// A vector as stored: little-endian `f32` values.
fn to_bytes(vector: &[f32]) -> Vec<u8> {
    vector
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn from_bytes(bytes: &[u8]) -> Result<Vec<f32>> {
    if bytes.len() % 4 != 0 {
        return Err(AppError::Database(
            "A stored vector is not whole f32 values".into(),
        ));
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|value| f32::from_le_bytes([value[0], value[1], value[2], value[3]]))
        .collect())
}

/// Chunks of the current members of live knowledge bases, once each.
const CURRENT_MEMBER_CHUNKS: &str = "
    SELECT DISTINCT c.resource_id, c.revision, c.chunk_index, c.text
    FROM workbench_knowledge_bases k
    JOIN workbench_knowledge_members m
      ON m.knowledge_id=k.id AND m.knowledge_revision=k.revision
    JOIN workbench_resource_chunks c
      ON c.resource_id=m.resource_id AND c.revision=m.resource_revision
    WHERE NOT k.deleted";

impl PostgresWorkbenchRepository {
    /// At most `limit` member chunks without a vector from `embedder`, in a
    /// stable order (resource, revision, chunk).
    pub fn pending_knowledge_chunks(
        &self,
        embedder: &str,
        limit: usize,
    ) -> Result<Vec<PendingChunk>> {
        let mut connection = self.database.connection()?;
        connection
            .query(
                &format!(
                    "SELECT p.resource_id, p.revision, p.chunk_index, p.text
                     FROM ({CURRENT_MEMBER_CHUNKS}) p
                     WHERE NOT EXISTS (
                         SELECT 1 FROM workbench_chunk_embeddings e
                         WHERE e.resource_id=p.resource_id AND e.revision=p.revision
                           AND e.chunk_index=p.chunk_index AND e.embedder=$1)
                     ORDER BY p.resource_id, p.revision, p.chunk_index
                     LIMIT $2"
                ),
                &[&embedder, &to_i64(limit as u64)?],
            )?
            .iter()
            .map(|row| {
                Ok(PendingChunk {
                    source: ResourceRef {
                        id: row.get(0),
                        revision: to_u64(row.get(1))?,
                    },
                    chunk_index: to_usize(i64::from(row.get::<_, i32>(2)))?,
                    text: row.get(3),
                })
            })
            .collect()
    }

    /// Every live knowledge base with its current revision, its member chunks
    /// and how many of them have a vector from `embedder`, by id.
    pub fn knowledge_coverage(&self, embedder: &str) -> Result<Vec<KnowledgeCoverage>> {
        let mut connection = self.database.connection()?;
        connection
            .query(
                "SELECT k.id, k.revision, count(c.chunk_index), count(e.chunk_index)
                 FROM workbench_knowledge_bases k
                 LEFT JOIN workbench_knowledge_members m
                   ON m.knowledge_id=k.id AND m.knowledge_revision=k.revision
                 LEFT JOIN workbench_resource_chunks c
                   ON c.resource_id=m.resource_id AND c.revision=m.resource_revision
                 LEFT JOIN workbench_chunk_embeddings e
                   ON e.resource_id=c.resource_id AND e.revision=c.revision
                  AND e.chunk_index=c.chunk_index AND e.embedder=$1
                 WHERE NOT k.deleted
                 GROUP BY k.id, k.revision
                 ORDER BY k.id",
                &[&embedder],
            )?
            .iter()
            .map(|row| {
                Ok(KnowledgeCoverage {
                    knowledge_id: row.get(0),
                    revision: to_u64(row.get(1))?,
                    chunks: to_usize(row.get(2))?,
                    embedded: to_usize(row.get(3))?,
                })
            })
            .collect()
    }

    /// Stores `embedder`'s vectors; a chunk that already has one keeps it.
    /// Values must be finite, and every vector of one embedder has one
    /// dimension. Returns how many vectors were added.
    pub fn store_chunk_embeddings(&self, embedder: &str, vectors: &[ChunkVector]) -> Result<usize> {
        let Some(first) = vectors.first() else {
            return Ok(0);
        };
        let dimension = first.vector.len();
        if embedder.is_empty() || !(1..=MAX_DIMENSION).contains(&dimension) {
            return Err(invalid("An embedder and 1–4096 vector values are required"));
        }
        if vectors
            .iter()
            .any(|row| row.vector.len() != dimension || row.vector.iter().any(|v| !v.is_finite()))
        {
            return Err(invalid(
                "Vectors of one embedder share a dimension and hold finite values",
            ));
        }
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        // One writer per embedder at a time keeps the dimension check exact.
        tx.execute("SELECT pg_advisory_xact_lock(hashtext($1))", &[&embedder])?;
        if let Some(row) = tx.query_opt(
            "SELECT octet_length(embedding) / 4 FROM workbench_chunk_embeddings
             WHERE embedder=$1 LIMIT 1",
            &[&embedder],
        )? {
            if row.get::<_, i32>(0) as usize != dimension {
                return Err(invalid(
                    "The embedder's stored vectors have another dimension",
                ));
            }
        }
        let now = chrono::Utc::now().to_rfc3339();
        let mut added = 0;
        for row in vectors {
            added += tx.execute(
                "INSERT INTO workbench_chunk_embeddings
                 (resource_id,revision,chunk_index,embedder,embedding,created_at)
                 VALUES($1,$2,$3,$4,$5,$6)
                 ON CONFLICT DO NOTHING",
                &[
                    &row.source.id,
                    &to_i64(row.source.revision)?,
                    &to_i32(row.chunk_index)?,
                    &embedder,
                    &to_bytes(&row.vector),
                    &now,
                ],
            )? as usize;
        }
        tx.commit()?;
        Ok(added)
    }

    /// Removes every vector another embedder made; returns how many.
    pub fn drop_other_chunk_embeddings(&self, embedder: &str) -> Result<u64> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let removed = tx.execute(
            "DELETE FROM workbench_chunk_embeddings WHERE embedder<>$1",
            &[&embedder],
        )?;
        tx.commit()?;
        Ok(removed)
    }
}

impl ResourceReader<'_> {
    /// The chunks at `keys` with their revision's name and hash, for
    /// excerpts; absent keys are skipped.
    pub fn member_chunks(&mut self, keys: &[(ResourceRef, usize)]) -> Result<Vec<CandidateChunk>> {
        if keys.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<&str> = keys.iter().map(|(source, _)| source.id.as_str()).collect();
        let revisions = keys
            .iter()
            .map(|(source, _)| to_i64(source.revision))
            .collect::<Result<Vec<_>>>()?;
        let indexes = keys
            .iter()
            .map(|(_, index)| to_i32(*index))
            .collect::<Result<Vec<_>>>()?;
        self.tx
            .query(
                &format!(
                    "SELECT {CANDIDATE_COLUMNS}
                     FROM workbench_resource_chunks c
                     JOIN unnest($1::text[], $2::bigint[], $3::int[])
                       AS k(resource_id, revision, chunk_index)
                       USING (resource_id, revision, chunk_index)
                     JOIN workbench_resource_revisions v
                       ON v.resource_id=c.resource_id AND v.revision=c.revision
                     ORDER BY c.resource_id, c.revision, c.chunk_index"
                ),
                &[&ids, &revisions, &indexes],
            )?
            .iter()
            .map(candidate_from_row)
            .collect()
    }
    /// The vectors `embedder` made for the chunks of `members`, in chunk
    /// order; chunks without one are absent.
    pub fn member_vectors(
        &mut self,
        members: &[ResourceRef],
        embedder: &str,
    ) -> Result<Vec<ChunkVector>> {
        let ids: Vec<&str> = members.iter().map(|member| member.id.as_str()).collect();
        let revisions = members
            .iter()
            .map(|member| to_i64(member.revision))
            .collect::<Result<Vec<_>>>()?;
        self.tx
            .query(
                "SELECT e.resource_id, e.revision, e.chunk_index, e.embedding
                 FROM workbench_chunk_embeddings e
                 JOIN unnest($1::text[], $2::bigint[]) AS m(resource_id, revision)
                   USING (resource_id, revision)
                 WHERE e.embedder=$3
                 ORDER BY e.resource_id, e.revision, e.chunk_index",
                &[&ids, &revisions, &embedder],
            )?
            .iter()
            .map(|row| {
                Ok(ChunkVector {
                    source: ResourceRef {
                        id: row.get(0),
                        revision: to_u64(row.get(1))?,
                    },
                    chunk_index: to_usize(i64::from(row.get::<_, i32>(2)))?,
                    vector: from_bytes(row.get(3))?,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::postgres_workbench::resources::tests::{
        knowledge, note, reference, repository,
    };

    const E5: &str = "local-e5::fixture::prefix-v1";

    fn vector(source: &str, chunk_index: usize, value: f32) -> ChunkVector {
        ChunkVector {
            source: reference(source),
            chunk_index,
            vector: vec![value, 1.0 - value, 0.5],
        }
    }

    #[test]
    fn pending_chunks_and_coverage_follow_current_live_membership() {
        let repository = repository();
        let long = format!("{}\nsecond chunk", "x".repeat(1100));
        for (id, text) in [("a", long.as_str()), ("b", "beta"), ("c", "gamma")] {
            let (record, extracted) = note(id, text);
            repository
                .create_resource(&record, &extracted, None)
                .unwrap();
        }
        repository
            .create_knowledge(&knowledge("kb1", vec![reference("a"), reference("b")]))
            .unwrap();
        repository
            .create_knowledge(&knowledge("kb2", vec![reference("b")]))
            .unwrap();
        repository
            .create_knowledge(&knowledge("empty", vec![]))
            .unwrap();
        let pending = repository.pending_knowledge_chunks(E5, 10).unwrap();
        let keys: Vec<_> = pending
            .iter()
            .map(|chunk| (chunk.source.id.as_str(), chunk.chunk_index))
            .collect();
        assert_eq!(keys, [("a", 0), ("a", 1), ("b", 0)], "b is pending once");
        assert_eq!(pending[2].text, "beta");
        assert_eq!(repository.pending_knowledge_chunks(E5, 1).unwrap().len(), 1);
        let coverage = |embedder: &str| {
            repository
                .knowledge_coverage(embedder)
                .unwrap()
                .into_iter()
                .map(|row| (row.knowledge_id, row.chunks, row.embedded))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            coverage(E5),
            [
                ("empty".into(), 0, 0),
                ("kb1".into(), 3, 0),
                ("kb2".into(), 1, 0)
            ]
        );

        assert_eq!(
            repository
                .store_chunk_embeddings(E5, &[vector("a", 0, 0.1), vector("b", 0, 0.2)])
                .unwrap(),
            2
        );
        assert_eq!(
            coverage(E5),
            [
                ("empty".into(), 0, 0),
                ("kb1".into(), 3, 2),
                ("kb2".into(), 1, 1)
            ]
        );
        assert_eq!(coverage("other").iter().map(|row| row.2).sum::<usize>(), 0);
        let pending = repository.pending_knowledge_chunks(E5, 10).unwrap();
        assert_eq!((pending.len(), pending[0].chunk_index), (1, 1));

        // A new revision of kb1 drops a; deleting kb2 and c's absence change nothing else.
        repository
            .update_knowledge(
                "kb1",
                1,
                "kb1",
                &[reference("b"), reference("c")],
                "2026-10-07T00:00:00Z",
            )
            .unwrap();
        repository
            .delete_knowledge("kb2", 1, "2026-10-07T00:00:00Z")
            .unwrap();
        let pending = repository.pending_knowledge_chunks(E5, 10).unwrap();
        assert_eq!(
            pending
                .iter()
                .map(|chunk| chunk.source.id.as_str())
                .collect::<Vec<_>>(),
            ["c"]
        );
        assert_eq!(coverage(E5), [("empty".into(), 0, 0), ("kb1".into(), 2, 1)]);
    }

    #[test]
    fn vectors_are_checked_kept_read_per_member_and_dropped_by_embedder() {
        let repository = repository();
        for (id, text) in [("a", "alpha"), ("b", "beta")] {
            let (record, extracted) = note(id, text);
            repository
                .create_resource(&record, &extracted, None)
                .unwrap();
        }
        assert_eq!(repository.store_chunk_embeddings(E5, &[]).unwrap(), 0);
        let mut bad = vector("a", 0, 0.1);
        bad.vector[1] = f32::NAN;
        assert!(repository.store_chunk_embeddings(E5, &[bad]).is_err());
        assert!(repository
            .store_chunk_embeddings(
                E5,
                &[
                    vector("a", 0, 0.1),
                    ChunkVector {
                        vector: vec![1.0],
                        ..vector("b", 0, 0.2)
                    }
                ]
            )
            .is_err());
        assert!(
            repository
                .store_chunk_embeddings(E5, &[vector("a", 9, 0.1)])
                .is_err(),
            "no such chunk"
        );
        assert_eq!(
            repository
                .store_chunk_embeddings(E5, &[vector("a", 0, 0.1)])
                .unwrap(),
            1
        );
        assert_eq!(
            repository
                .store_chunk_embeddings(E5, &[vector("a", 0, 0.9)])
                .unwrap(),
            0,
            "an existing vector is kept"
        );
        assert!(
            repository
                .store_chunk_embeddings(
                    E5,
                    &[ChunkVector {
                        vector: vec![1.0],
                        ..vector("b", 0, 0.2)
                    }]
                )
                .is_err(),
            "one dimension per embedder"
        );
        repository
            .store_chunk_embeddings(
                "other",
                &[ChunkVector {
                    vector: vec![1.0],
                    ..vector("b", 0, 0.2)
                }],
            )
            .unwrap();
        let read = |embedder: &str| {
            repository
                .read_resources(|reader| {
                    reader.member_vectors(&[reference("a"), reference("b")], embedder)
                })
                .unwrap()
        };
        assert_eq!(read(E5), [vector("a", 0, 0.1)]);
        assert_eq!(read("other")[0].vector, [1.0]);
        assert_eq!(repository.drop_other_chunk_embeddings(E5).unwrap(), 1);
        assert!(read("other").is_empty());
        assert_eq!(read(E5).len(), 1);
    }
}
