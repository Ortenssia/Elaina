//! One-use coding authorization scopes. The service owns native effects; this
//! capability only authorizes the exact admitted operation through runtime policy.
use super::AppRuntime;
use crate::interface::{
    capability::{
        Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    },
    command::{AppCommand, CommandKind},
    new_protocol_id,
    object::{AppObject, ObjectMetadata, ObjectType},
    stardust_code::{CodeGovernancePort, CodeGovernanceRequest},
};
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

const ID: &str = "capability.stardust_code_execute";
type Bindings = Arc<Mutex<HashMap<String, Value>>>;
struct ScopeGuard {
    bindings: Bindings,
    id: String,
}
impl Drop for ScopeGuard {
    fn drop(&mut self) {
        if let Ok(mut rows) = self.bindings.lock() {
            rows.remove(&self.id);
        }
    }
}
struct CodeAuthorization {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    bindings: Bindings,
}
impl AppObject for CodeAuthorization {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}
impl Capability for CodeAuthorization {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }
    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            take_binding(&self.bindings, &input)?;
            Ok(CapabilityOutput {
                payload: json!({"authorized":true}),
                artifacts: vec![],
            })
        })
    }
}
fn take_binding(bindings: &Bindings, input: &CapabilityInput) -> Result<()> {
    let id = input.context["command_id"]
        .as_str()
        .ok_or_else(|| denied("Missing coding command scope"))?;
    let mut rows = bindings
        .lock()
        .map_err(|_| denied("Coding scope lock poisoned"))?;
    let request = rows
        .get(id)
        .ok_or_else(|| denied("Coding operation requires an admitted single-use scope"))?;
    if input.context["source"] != "ui.frontend"
        || input.context["target"] != ID
        || input.context["kind"] != "settings_write"
        || request != &input.payload
    {
        return Err(denied("Coding scope does not match the admitted operation"));
    }
    rows.remove(id);
    Ok(())
}
fn denied(message: &str) -> AppError {
    AppError::PermissionDenied(message.into())
}

impl AppRuntime {
    pub fn attach_stardust_code_host(self: &Arc<Self>) -> Result<()> {
        let service = self.stardust.code()?;
        let bindings: Bindings = Arc::new(Mutex::new(HashMap::new()));
        let mut metadata = ObjectMetadata::new(ID, ObjectType::Capability, "Stardust 编程授权");
        metadata.tags = vec!["stardust".into(), "coding".into()];
        let capability: Arc<dyn Capability> = Arc::new(CodeAuthorization {
            metadata,
            descriptor: CapabilityDescriptor {
                id: ID.into(), kind: CapabilityKind::Custom("stardust_code_execute".into()),
                name: "Stardust 编程授权".into(),
                description: "Authorize one exact admitted coding operation; native execution is owned by its session driver.".into(),
                input_schema: json!({"type":"object"}), output_schema: json!({"type":"object"}),
                extra: json!({"requires_grant":true,"sensitivity":"dangerous","stardust_owned":true,"agent_usable":false}),
            }, bindings: bindings.clone(),
        });
        self.registry
            .register_batch(vec![], vec![capability], vec![])?;
        let runtime = Arc::downgrade(self);
        let host: CodeGovernancePort = Arc::new(move |request: CodeGovernanceRequest| {
            let bindings = bindings.clone();
            let runtime = runtime.clone();
            Box::pin(async move {
                let runtime = runtime
                    .upgrade()
                    .ok_or_else(|| denied("Coding runtime is unavailable"))?;
                let payload = serde_json::to_value(&request)?;
                let id = new_protocol_id("stardust-code-authorize");
                {
                    let mut rows = bindings
                        .lock()
                        .map_err(|_| denied("Coding scope lock poisoned"))?;
                    if rows.len() >= 32 {
                        return Err(denied("Too many concurrent coding scopes"));
                    }
                    rows.insert(id.clone(), payload.clone());
                }
                let _scope = ScopeGuard {
                    bindings,
                    id: id.clone(),
                };
                let command = AppCommand::new(id, "ui.frontend", ID, CommandKind::SettingsWrite)
                    .with_payload(payload);
                let result = runtime.dispatch(command).await?;
                if !result.ok {
                    return Err(denied(
                        "Coding operation was rejected by runtime authorization",
                    ));
                }
                Ok(())
            })
        });
        service.attach_governance(host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coding_authority_cannot_be_replayed_or_widened() {
        let bindings = Arc::new(Mutex::new(HashMap::from([(
            "one".into(),
            json!({"sessionId":"s","toolCallId":"c","operation":"tool_dispatch"}),
        )])));
        let input = CapabilityInput {
            payload: json!({"sessionId":"s","toolCallId":"c","operation":"tool_dispatch"}),
            context: json!({"command_id":"one","source":"ui.frontend","target":ID,"kind":"settings_write"}),
        };
        let mut forged = input.clone();
        forged.payload["sessionId"] = json!("other");
        assert!(take_binding(&bindings, &forged).is_err());
        forged = input.clone();
        forged.context["source"] = json!("agent.forged");
        assert!(take_binding(&bindings, &forged).is_err());
        take_binding(&bindings, &input).unwrap();
        assert!(take_binding(&bindings, &input).is_err());
    }
}
