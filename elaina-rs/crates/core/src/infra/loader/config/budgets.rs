use super::RuntimeConfig;
use crate::{AppError, Result};

impl RuntimeConfig {
    /// Reject inconsistent operator edits before persistence or publication.
    /// This is deliberately not startup normalization: missing request caps
    /// continue to delegate actual model capacity enforcement to the provider.
    pub fn validate_budgets(&self) -> Result<()> {
        let fail = |message: &str| AppError::Config(format!("预算设置无效：{message}"));
        let memory = &self.memory;
        let reserved = u64::from(memory.reserved_output_tokens)
            + u64::from(memory.system_prompt_tokens)
            + u64::from(memory.min_dialogue_tokens);
        if memory.context_window_tokens == 0 || u64::from(memory.context_window_tokens) < reserved {
            return Err(fail("记忆总预算须容纳输出、系统提示词和历史对话预留之和。"));
        }
        for (value, max, label) in [
            (memory.facts_ratio, 0.6, "事实分配比例须在 0～60% 之间。"),
            (memory.lore_ratio, 0.6, "世界书分配比例须在 0～60% 之间。"),
            (
                memory.relevant_history_ratio,
                0.8,
                "相关历史分配比例须在 0～80% 之间。",
            ),
        ] {
            if !value.is_finite() || !(0.0..=max).contains(&value) {
                return Err(fail(label));
            }
        }
        if memory.max_lore_chars > u32::MAX as usize || memory.max_lore_entries > u32::MAX as usize
        {
            return Err(fail("世界书上限超过支持的整数范围。"));
        }
        let mut output = memory.reserved_output_tokens;
        for (name, provider) in &self.providers {
            if provider.max_tokens == 0 || provider.timeout_seconds == 0 {
                return Err(fail(&format!("{name} 的输出上限与等待时间须大于 0。")));
            }
            if !provider.temperature.is_finite() || !(0.0..=2.0).contains(&provider.temperature) {
                return Err(fail(&format!("{name} 的采样温度须在 0～2 之间。")));
            }
            for (model, params) in &provider.model_parameters {
                if params.max_tokens == Some(0) || params.timeout_seconds == Some(0) {
                    return Err(fail(&format!(
                        "{name} · {model} 的输出上限与等待时间须大于 0。"
                    )));
                }
                if params
                    .temperature
                    .is_some_and(|v| !v.is_finite() || !(0.0..=2.0).contains(&v))
                {
                    return Err(fail(&format!(
                        "{name} · {model} 的采样温度须在 0～2 之间。"
                    )));
                }
            }
        }
        for route in [
            &self.reason_primary,
            &self.reason_backup,
            &self.vision_primary,
        ] {
            if !route.model.trim().is_empty() {
                if let Some(provider) = self.providers.get(&route.provider) {
                    output = output.max(provider.model_max_tokens(&route.model));
                }
            }
        }
        if memory
            .request_context_window_tokens
            .is_some_and(|cap| cap <= output)
        {
            return Err(fail(
                "完整请求上限须大于启用模型的输出上限与输出预留，给输入留下空间。",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::ProviderConfig;
    use super::*;

    #[test]
    fn budget_edits_round_trip_without_enabling_an_implicit_request_cap() {
        let mut config = RuntimeConfig::default();
        config.memory.context_window_tokens = 16384;
        config.memory.reserved_output_tokens = 2400;
        config.memory.facts_ratio = 0.4;
        config.agent_runtime.max_iterations = 23;
        config.memory.embedding_model = "operator-owned-embedding".into();
        for cap in [None, Some(65536), None] {
            config.memory.request_context_window_tokens = cap;
            config.validate_budgets().unwrap();
            let json = serde_json::to_value(&config).unwrap();
            assert_eq!(
                json["memory"].get("requestContextWindowTokens").is_some(),
                cap.is_some()
            );
            let restored: RuntimeConfig = serde_json::from_value(json).unwrap();
            restored.validate_budgets().unwrap();
            assert_eq!(restored.memory.context_window_tokens, 16384);
            assert_eq!(restored.memory.request_context_window_tokens, cap);
            assert_eq!(restored.memory.embedding_model, "operator-owned-embedding");
            assert_eq!(restored.agent_runtime.max_iterations, 23);
        }
        // Explicit frontend null clears the optional ceiling too.
        let mut json = serde_json::to_value(&config).unwrap();
        json["memory"]["requestContextWindowTokens"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<RuntimeConfig>(json)
            .unwrap()
            .memory
            .request_context_window_tokens
            .is_none());
    }

    #[test]
    fn invalid_budgets_cannot_be_persisted() {
        let mut config = RuntimeConfig::default();
        config.memory.reserved_output_tokens = u32::MAX;
        assert!(config.validate_budgets().is_err());
        config.memory = Default::default();
        config.memory.facts_ratio = f64::NAN;
        assert!(config.validate_budgets().is_err());
        config.memory.facts_ratio = 0.61;
        assert!(config.validate_budgets().is_err());
        config.memory = Default::default();
        config.providers.insert(
            "budget-fixture".into(),
            ProviderConfig {
                model_parameters: Default::default(),
                api_type: Default::default(),
                base_url: String::new(),
                api_key: String::new(),
                timeout_seconds: 60,
                max_tokens: 3000,
                temperature: 0.5,
            },
        );
        config.reason_primary.provider = "budget-fixture".into();
        config.reason_primary.model = "active-model".into();
        config.memory.request_context_window_tokens = Some(3000);
        assert!(config.validate_budgets().is_err());
        config.memory.request_context_window_tokens = Some(65536);
        config.validate_budgets().unwrap();
        config
            .providers
            .get_mut("budget-fixture")
            .unwrap()
            .max_tokens = 0;
        assert!(config.validate_budgets().is_err());
    }
    #[test]
    fn model_parameters_validate_active_output_and_preserve_inactive_overrides() {
        let mut config = RuntimeConfig::default();
        let provider = serde_json::from_value(serde_json::json!({
            "base_url":"https://example.invalid", "api_key":"", "max_tokens":8000,
            "model_parameters":{"small":{"max_tokens":512},"inactive":{"max_tokens":12000}}
        }))
        .unwrap();
        config.providers.clear();
        config.providers.insert("fixture".into(), provider);
        config.reason_primary.provider = "fixture".into();
        config.reason_primary.model = "small".into();
        config.memory.request_context_window_tokens = Some(3000);
        config.validate_budgets().unwrap();
        let json = serde_json::to_value(&config).unwrap();
        let mut restored: RuntimeConfig = serde_json::from_value(json).unwrap();
        assert_eq!(
            restored.providers["fixture"].model_max_tokens("inactive"),
            12000
        );
        assert_eq!(
            restored.providers["fixture"].model_max_tokens("legacy"),
            8000
        );
        restored.reason_primary.model = "inactive".into();
        assert!(restored.validate_budgets().is_err());
        restored.reason_primary.model = "small".into();
        restored
            .providers
            .get_mut("fixture")
            .unwrap()
            .model_parameters
            .get_mut("inactive")
            .unwrap()
            .timeout_seconds = Some(0);
        assert!(
            restored.validate_budgets().is_err(),
            "invalid inactive values must not be persisted"
        );
    }
}
