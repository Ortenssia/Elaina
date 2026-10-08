//! Transactional ownership of native shortcuts, independent of the desktop backend.
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Binding {
    pub id: u32,
    pub display: String,
}

pub(super) trait Backend {
    fn parse(&self, text: &str) -> Result<Binding, String>;
    fn register(&mut self, binding: &Binding) -> Result<(), String>;
    fn unregister(&mut self, binding: &Binding) -> Result<(), String>;
}

#[derive(Clone)]
pub(super) enum Availability {
    Ready,
    Unsupported,
    Failed(String),
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShortcutStatus {
    pub id: String,
    pub requested: String,
    pub active: Option<String>,
    pub state: String,
    pub registration: String,
    pub message: String,
}

struct Entry<H> {
    status: ShortcutStatus,
    active: Option<(Binding, H)>,
    // A failed rollback still owns an OS registration. Keep it reserved until
    // a later operation successfully removes it; it never receives callbacks.
    residuals: Vec<Binding>,
}

pub(super) struct Registry<B, H> {
    backend: B,
    availability: Availability,
    entries: BTreeMap<String, Entry<H>>,
    owners: HashMap<u32, String>,
}

impl<B: Backend, H: Clone> Registry<B, H> {
    pub fn new(backend: B, availability: Availability) -> Self {
        Self {
            backend,
            availability,
            entries: BTreeMap::new(),
            owners: HashMap::new(),
        }
    }

    pub fn snapshot(&self) -> Vec<ShortcutStatus> {
        self.entries
            .values()
            .map(|entry| entry.status.clone())
            .collect()
    }

    pub fn routes(&self) -> HashMap<u32, H> {
        self.entries
            .values()
            .filter_map(|entry| {
                entry
                    .active
                    .as_ref()
                    .map(|(binding, handler)| (binding.id, handler.clone()))
            })
            .collect()
    }

    fn set_result(&mut self, id: &str, registration: &str, mut message: String) -> ShortcutStatus {
        let entry = self
            .entries
            .get_mut(id)
            .expect("entry created before result");
        entry.status.active = entry
            .active
            .as_ref()
            .map(|(binding, _)| binding.display.clone());
        entry.status.state = match registration {
            "registered" => "supported",
            "unsupported" => "unsupported",
            _ => "degraded",
        }
        .into();
        entry.status.registration = registration.into();
        if !entry.residuals.is_empty() {
            let residuals = entry
                .residuals
                .iter()
                .map(|binding| binding.display.as_str())
                .collect::<Vec<_>>()
                .join("、");
            message.push_str(&format!(" 额外原生占用：{residuals}，等待重试清理。"));
        }
        entry.status.message = message;
        entry.status.clone()
    }

    fn cleanup_residuals(&mut self, id: &str) -> Result<(), String> {
        loop {
            let binding = self.entries[id].residuals.last().cloned();
            let Some(binding) = binding else {
                return Ok(());
            };
            self.backend.unregister(&binding).map_err(|error| {
                format!(
                    "无法清理之前的额外快捷键 {}：{error}；原快捷键仍然有效。",
                    binding.display
                )
            })?;
            self.entries.get_mut(id).unwrap().residuals.pop();
            self.owners.remove(&binding.id);
        }
    }

    pub fn validate(&self, id: &str, requested: &str) -> Result<Binding, (&'static str, String)> {
        let text = requested.trim();
        if text.is_empty() || text.len() > 128 || text.chars().any(char::is_control) {
            return Err((
                "invalid",
                "快捷键不能为空、包含控制字符或超过 128 字节。".into(),
            ));
        }
        let binding = self
            .backend
            .parse(text)
            .map_err(|error| ("invalid", error))?;
        if let Some(owner) = self.owners.get(&binding.id) {
            if owner != id {
                return Err((
                    "conflict",
                    format!("{} 已由 {owner} 使用。", binding.display),
                ));
            }
        }
        Ok(binding)
    }

    fn record_request(&mut self, id: &str, requested: &str) {
        self.entries
            .entry(id.into())
            .or_insert_with(|| Entry {
                status: ShortcutStatus {
                    id: id.into(),
                    requested: String::new(),
                    active: None,
                    state: "unknown".into(),
                    registration: "failed".into(),
                    message: String::new(),
                },
                active: None,
                residuals: Vec::new(),
            })
            .status
            .requested = requested.into();
    }

    pub fn reject(
        &mut self,
        id: &str,
        requested: &str,
        registration: &str,
        message: String,
    ) -> ShortcutStatus {
        self.record_request(id, requested);
        self.set_result(id, registration, message)
    }

    pub fn bind(&mut self, id: &str, requested: &str, handler: H) -> ShortcutStatus {
        self.record_request(id, requested);

        let binding = match self.validate(id, requested) {
            Ok(binding) => binding,
            Err((registration, error)) => return self.set_result(id, registration, error),
        };
        match &self.availability {
            Availability::Unsupported => {
                return self.set_result(id, "unsupported", "此平台暂不支持全局快捷键。".into())
            }
            Availability::Failed(error) => {
                return self.set_result(id, "failed", format!("全局快捷键服务未能启动：{error}"))
            }
            Availability::Ready => {}
        }
        if let Err(error) = self.cleanup_residuals(id) {
            return self.set_result(id, "failed", error);
        }
        let old = self.entries[id].active.clone();
        if old.as_ref().is_some_and(|(old, _)| old.id == binding.id) {
            self.entries.get_mut(id).unwrap().active = Some((binding, handler));
            return self.set_result(id, "registered", String::new());
        }
        if let Err(error) = self.backend.register(&binding) {
            return self.set_result(
                id,
                "failed",
                format!("无法注册 {}：{error}", binding.display),
            );
        }
        self.owners.insert(binding.id, id.into());
        if let Some((previous, _)) = &old {
            if let Err(error) = self.backend.unregister(previous) {
                let message = match self.backend.unregister(&binding) {
                    Ok(()) => {
                        self.owners.remove(&binding.id);
                        format!(
                            "无法移除原快捷键 {}：{error}；已保留原快捷键。",
                            previous.display
                        )
                    }
                    Err(rollback) => {
                        self.entries
                            .get_mut(id)
                            .unwrap()
                            .residuals
                            .push(binding.clone());
                        format!("无法移除原快捷键 {}：{error}；回滚 {} 也失败：{rollback}。原快捷键继续使用，额外注册仍被保留，等待重试清理。", previous.display, binding.display)
                    }
                };
                return self.set_result(id, "failed", message);
            }
            self.owners.remove(&previous.id);
        }
        self.entries.get_mut(id).unwrap().active = Some((binding, handler));
        self.set_result(id, "registered", String::new())
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        if !self.entries.contains_key(id) {
            return Ok(());
        }
        if let Err(error) = self.cleanup_residuals(id) {
            self.set_result(id, "failed", error.clone());
            return Err(error);
        }
        if let Some((binding, _)) = &self.entries[id].active {
            let binding = binding.clone();
            if let Err(error) = self.backend.unregister(&binding) {
                let error = format!("无法移除快捷键 {}：{error}", binding.display);
                self.set_result(id, "failed", error.clone());
                return Err(error);
            }
            self.owners.remove(&binding.id);
        }
        self.entries.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[derive(Default)]
    struct FakeBackend {
        active: HashSet<u32>,
        fail_register: HashSet<u32>,
        fail_unregister: HashSet<u32>,
        operations: Vec<(bool, u32)>,
    }
    impl Backend for FakeBackend {
        fn parse(&self, text: &str) -> Result<Binding, String> {
            let id = match text {
                "Ctrl+Space" | "Control+Space" => 1,
                "Ctrl+Shift+Space" => 2,
                "Ctrl+Q" => 3,
                _ => return Err("invalid chord".into()),
            };
            Ok(Binding {
                id,
                display: match id {
                    1 => "Ctrl+Space",
                    2 => "Ctrl+Shift+Space",
                    _ => "Ctrl+Q",
                }
                .into(),
            })
        }
        fn register(&mut self, binding: &Binding) -> Result<(), String> {
            self.operations.push((true, binding.id));
            if self.fail_register.contains(&binding.id) || !self.active.insert(binding.id) {
                return Err("native register failure".into());
            }
            Ok(())
        }
        fn unregister(&mut self, binding: &Binding) -> Result<(), String> {
            self.operations.push((false, binding.id));
            if self.fail_unregister.contains(&binding.id) {
                return Err("native unregister failure".into());
            }
            assert!(self.active.remove(&binding.id));
            Ok(())
        }
    }
    fn registry() -> Registry<FakeBackend, usize> {
        Registry::new(FakeBackend::default(), Availability::Ready)
    }

    #[test]
    fn validates_before_native_calls_and_keeps_owners_separate() {
        let mut registry = registry();
        registry.bind("companion", "Ctrl+Space", 10);
        registry.bind("ask", "Ctrl+Shift+Space", 20);
        let operations = registry.backend.operations.clone();
        let invalid = registry.bind("companion", "broken", 30);
        assert_eq!(invalid.registration, "invalid");
        assert_eq!(invalid.active.as_deref(), Some("Ctrl+Space"));
        let conflict = registry.bind("ask", "Control+Space", 30);
        assert_eq!(conflict.registration, "conflict");
        assert_eq!(conflict.active.as_deref(), Some("Ctrl+Shift+Space"));
        assert_eq!(registry.backend.operations, operations);
        assert_eq!(
            registry.bind("third", "Ctrl+Space", 30).registration,
            "conflict"
        );
        registry.remove("third").unwrap();
        assert_eq!(registry.backend.active, HashSet::from([1, 2]));
        assert_eq!(registry.routes(), HashMap::from([(1, 10), (2, 20)]));
    }

    #[test]
    fn failed_native_replacement_preserves_old_callback_and_binding() {
        let mut registry = registry();
        registry.bind("companion", "Ctrl+Space", 10);
        registry.backend.fail_register.insert(3);
        let status = registry.bind("companion", "Ctrl+Q", 20);
        assert_eq!(status.registration, "failed");
        assert_eq!(status.requested, "Ctrl+Q");
        assert_eq!(status.active.as_deref(), Some("Ctrl+Space"));
        assert_eq!(registry.backend.active, HashSet::from([1]));
        assert_eq!(registry.routes(), HashMap::from([(1, 10)]));
    }

    #[test]
    fn successful_replacement_registers_first_and_same_chord_does_not_refcount() {
        let mut registry = registry();
        registry.bind("companion", "Ctrl+Space", 10);
        registry.bind("companion", "Control+Space", 11);
        assert_eq!(registry.backend.operations, vec![(true, 1)]);
        registry.bind("companion", "Ctrl+Q", 20);
        assert_eq!(
            registry.backend.operations,
            vec![(true, 1), (true, 3), (false, 1)]
        );
        assert_eq!(registry.routes(), HashMap::from([(3, 20)]));
        registry.remove("companion").unwrap();
        registry.remove("companion").unwrap();
        assert!(registry.backend.active.is_empty());
        assert!(registry.owners.is_empty());
    }

    #[test]
    fn failed_old_removal_rolls_back_new_native_registration() {
        let mut registry = registry();
        registry.bind("companion", "Ctrl+Space", 10);
        registry.backend.fail_unregister.insert(1);
        assert_eq!(
            registry.bind("companion", "Ctrl+Q", 20).registration,
            "failed"
        );
        assert_eq!(registry.backend.active, HashSet::from([1]));
        assert_eq!(registry.owners, HashMap::from([(1, "companion".into())]));
        assert_eq!(registry.routes(), HashMap::from([(1, 10)]));
        assert!(registry.remove("companion").is_err());
        assert_eq!(registry.routes(), HashMap::from([(1, 10)]));
    }

    #[test]
    fn failed_rollback_keeps_extra_registration_reserved_until_cleanup_succeeds() {
        let mut registry = registry();
        registry.bind("companion", "Ctrl+Space", 10);
        registry.backend.fail_unregister.extend([1, 3]);
        let failed = registry.bind("companion", "Ctrl+Q", 20);
        assert!(failed.message.contains("回滚"));
        assert_eq!(registry.backend.active, HashSet::from([1, 3]));
        assert_eq!(registry.routes(), HashMap::from([(1, 10)]));
        let invalid = registry.bind("companion", "broken", 20);
        assert_eq!(invalid.registration, "invalid");
        assert!(invalid.message.contains("Ctrl+Q"));
        assert_eq!(registry.bind("ask", "Ctrl+Q", 30).registration, "conflict");
        assert!(registry.remove("companion").is_err());
        registry.backend.fail_unregister.clear();
        assert_eq!(
            registry.bind("companion", "Ctrl+Q", 20).registration,
            "registered"
        );
        assert_eq!(registry.backend.active, HashSet::from([3]));
        assert_eq!(registry.routes(), HashMap::from([(3, 20)]));
        registry.remove("companion").unwrap();
        assert!(registry.owners.is_empty());
        assert!(registry.backend.active.is_empty());
    }

    #[test]
    fn unavailable_backends_do_not_attempt_native_registration() {
        for availability in [
            Availability::Unsupported,
            Availability::Failed("service unavailable".into()),
        ] {
            let mut registry = Registry::new(FakeBackend::default(), availability.clone());
            let status = registry.bind("companion", "Ctrl+Space", 1);
            assert_eq!(
                status.registration,
                if matches!(availability, Availability::Unsupported) {
                    "unsupported"
                } else {
                    "failed"
                }
            );
            assert_eq!(status.active, None);
            assert!(registry.backend.operations.is_empty());
        }
    }

    #[test]
    fn preflight_is_read_only_even_when_registration_is_unavailable() {
        let registry: Registry<FakeBackend, usize> =
            Registry::new(FakeBackend::default(), Availability::Unsupported);
        assert!(registry.validate("ask", "broken").is_err());
        assert!(registry.validate("ask", "Ctrl+Shift+Space").is_ok());
        assert!(registry.snapshot().is_empty());
        assert!(registry.backend.operations.is_empty());
    }

    #[test]
    fn reserved_request_rejection_preserves_active_handler_and_native_ownership() {
        let mut registry = registry();
        registry.bind("quick_ask", "Ctrl+Shift+Space", 20);
        let operations = registry.backend.operations.clone();
        let status = registry.reject("quick_ask", "Control+Space", "conflict", "reserved".into());
        assert_eq!(status.registration, "conflict");
        assert_eq!(status.active.as_deref(), Some("Ctrl+Shift+Space"));
        assert_eq!(registry.routes(), HashMap::from([(2, 20)]));
        assert_eq!(registry.backend.operations, operations);
    }
}
