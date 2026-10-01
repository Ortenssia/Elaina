use crate::infra::database::MemoryRepo;
use crate::interface::DialogueTurn;
use crate::Result;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::Arc;
pub trait RoomHistory: Send + Sync {
    fn read(
        &self,
        conversation: &str,
        participant: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<DialogueTurn>>;
    fn record(
        &self,
        conversation: &str,
        participant: &str,
        context: &str,
        reply: &str,
    ) -> Result<()>;
}
pub struct RepositoryRoomHistory {
    repo: Arc<dyn MemoryRepo>,
}
impl RepositoryRoomHistory {
    pub fn new(repo: Arc<dyn MemoryRepo>) -> Self {
        Self { repo }
    }
}
fn session_id(conversation: &str, participant: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(conversation.trim().as_bytes());
    digest.update([0]);
    digest.update(participant.trim().as_bytes());
    format!(
        "stardust.room.{}",
        &format!("{:x}", digest.finalize())[..24]
    )
}
impl RoomHistory for RepositoryRoomHistory {
    fn read(
        &self,
        conversation: &str,
        participant: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<DialogueTurn>> {
        let session = session_id(conversation, participant);
        let mut turns = self.repo.get_recent_room_turns(limit.max(1), &session)?;
        if !query.trim().is_empty() {
            turns.extend(
                self.repo
                    .search_room_history(query, limit.max(1), &session)?,
            );
        }
        let mut seen = HashSet::new();
        turns.retain(|t| {
            seen.insert(format!(
                "{}\0{}\0{}\0{}",
                t.timestamp, t.sender, t.zh_text, t.ja_text
            ))
        });
        turns.sort_by_key(|t| t.timestamp);
        if turns.len() > limit {
            turns.drain(0..turns.len() - limit);
        }
        Ok(turns)
    }
    fn record(
        &self,
        conversation: &str,
        participant: &str,
        context: &str,
        reply: &str,
    ) -> Result<()> {
        let session = session_id(conversation, participant);
        self.repo
            .record_room_exchange(&session, participant, context, reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::postgres_memory::PostgresMemoryRepository;
    #[test]
    fn scoped_room_memory_isolated_by_participant() {
        let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
        let service = RepositoryRoomHistory::new(repo);

        service
            .record("room-main", "elaina", "我喜欢红茶", "我会记住你喜欢红茶。")
            .unwrap();
        service
            .record("room-main", "saya", "我喜欢咖啡", "沙耶记住啦。")
            .unwrap();

        let elaina = service.read("room-main", "elaina", "红茶", 10).unwrap();
        let saya = service.read("room-main", "saya", "咖啡", 10).unwrap();

        assert!(elaina.iter().any(|turn| turn.zh_text.contains("红茶")));
        assert!(!elaina.iter().any(|turn| turn.zh_text.contains("咖啡")));
        assert!(saya.iter().any(|turn| turn.zh_text.contains("咖啡")));
        assert!(!saya.iter().any(|turn| turn.zh_text.contains("红茶")));
    }
}
