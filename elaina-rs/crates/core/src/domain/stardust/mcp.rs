//! MCP server definitions: how to reach a server and which process
//! environment variables to hand it. Variable values are never stored.
use crate::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Seconds a call may take unless the server's definition says otherwise.
pub const DEFAULT_MCP_TIMEOUT_SECONDS: u32 = 60;
/// Servers one installation may define.
pub const MAX_MCP_SERVERS: usize = 32;

/// A variable the server sees, copied from the process environment (where
/// `.env` is loaded) when the server starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct McpEnvRef {
    pub name: String,
    pub from: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum McpTransport {
    /// A local process speaking MCP over its standard input and output.
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        env: Vec<McpEnvRef>,
    },
    /// A streamable HTTP endpoint.
    Http {
        url: String,
        /// The process variable that holds a bearer token, if the server needs one.
        #[serde(default)]
        bearer_token_from: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct McpServerDraft {
    pub name: String,
    pub enabled: bool,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u32,
    pub transport: McpTransport,
}
fn default_timeout() -> u32 {
    DEFAULT_MCP_TIMEOUT_SECONDS
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct McpServer {
    /// Part of every tool id of the server, so it never changes.
    pub id: String,
    pub revision: u64,
    pub name: String,
    pub enabled: bool,
    pub timeout_seconds: u32,
    pub transport: McpTransport,
    pub created_at: String,
    pub updated_at: String,
}
impl McpServer {
    pub fn draft(&self) -> McpServerDraft {
        McpServerDraft {
            name: self.name.clone(),
            enabled: self.enabled,
            timeout_seconds: self.timeout_seconds,
            transport: self.transport.clone(),
        }
    }
}

fn invalid(message: &str) -> AppError {
    AppError::Config(message.into())
}

/// One to 32 lowercase letters, digits, `_` or `-`, starting with a letter or digit.
pub fn validate_mcp_server_id(id: &str) -> Result<()> {
    let mut bytes = id.bytes();
    let valid = id.len() <= 32
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'));
    if !valid {
        return Err(invalid(
            "MCP 服务器标识须为 1～32 个小写字母、数字、下划线或连字符，并以字母或数字开头",
        ));
    }
    Ok(())
}

fn variable_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 128
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn plain(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max && !text.chars().any(char::is_control)
}

impl McpServerDraft {
    pub fn validate(&self) -> Result<()> {
        if !plain(&self.name, 240) || self.name.chars().count() > 80 {
            return Err(invalid("MCP 服务器名称须为 1～80 个字符"));
        }
        if !(1..=600).contains(&self.timeout_seconds) {
            return Err(invalid("MCP 调用超时须为 1～600 秒"));
        }
        match &self.transport {
            McpTransport::Stdio {
                command,
                args,
                cwd,
                env,
            } => {
                if !plain(command, 1024) || command.trim() != command {
                    return Err(invalid("请填写要启动的命令"));
                }
                if args.len() > 64 || args.iter().any(|arg| arg.len() > 4096 || arg.contains('\0')) {
                    return Err(invalid("命令参数最多 64 个，每个最多 4096 字节"));
                }
                if cwd.as_deref().is_some_and(|dir| {
                    !plain(dir, 4096) || !std::path::Path::new(dir).is_absolute()
                }) {
                    return Err(invalid("工作目录须为绝对路径"));
                }
                let mut names = HashSet::new();
                if env.len() > 32
                    || env.iter().any(|entry| {
                        !variable_name(&entry.name)
                            || !variable_name(&entry.from)
                            || !names.insert(entry.name.to_ascii_uppercase())
                    })
                {
                    return Err(invalid(
                        "环境变量最多 32 个；名称与来源须为字母、数字或下划线，且名称不重复",
                    ));
                }
            }
            McpTransport::Http {
                url,
                bearer_token_from,
            } => {
                let parsed = reqwest::Url::parse(url).ok().filter(|parsed| {
                    url.len() <= 2048
                        && matches!(parsed.scheme(), "http" | "https")
                        && parsed.host_str().is_some()
                        && parsed.username().is_empty()
                        && parsed.password().is_none()
                });
                if parsed.is_none() {
                    return Err(invalid(
                        "MCP 地址须为不含账号密码的 http 或 https 地址；令牌请放在环境变量中",
                    ));
                }
                if bearer_token_from
                    .as_deref()
                    .is_some_and(|name| !variable_name(name))
                {
                    return Err(invalid("令牌来源须为环境变量名"));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stdio() -> McpServerDraft {
        McpServerDraft {
            name: "Files".into(),
            enabled: true,
            timeout_seconds: DEFAULT_MCP_TIMEOUT_SECONDS,
            transport: McpTransport::Stdio {
                command: "npx".into(),
                args: vec!["-y".into(), "@modelcontextprotocol/server-filesystem".into()],
                cwd: None,
                env: vec![McpEnvRef {
                    name: "GITHUB_TOKEN".into(),
                    from: "ELAINA_GITHUB_TOKEN".into(),
                }],
            },
        }
    }

    fn with(transport: McpTransport) -> McpServerDraft {
        McpServerDraft {
            transport,
            ..stdio()
        }
    }

    fn reference(name: &str, from: &str) -> McpEnvRef {
        McpEnvRef {
            name: name.into(),
            from: from.into(),
        }
    }

    #[test]
    fn definitions_store_references_not_values_and_reject_bad_shapes() {
        assert!(stdio().validate().is_ok());
        let json = serde_json::to_value(stdio()).unwrap();
        assert_eq!(json["transport"]["kind"], "stdio");
        assert_eq!(json["transport"]["env"][0]["from"], "ELAINA_GITHUB_TOKEN");
        assert_eq!(serde_json::from_value::<McpServerDraft>(json).unwrap(), stdio());
        let http: McpServerDraft = serde_json::from_value(serde_json::json!({
            "name":"Remote","enabled":false,
            "transport":{"kind":"http","url":"https://mcp.example.com/mcp","bearerTokenFrom":"REMOTE_TOKEN"}
        }))
        .unwrap();
        assert_eq!(http.timeout_seconds, DEFAULT_MCP_TIMEOUT_SECONDS);
        assert!(http.validate().is_ok());
        assert!(
            serde_json::from_value::<McpServerDraft>(serde_json::json!({
                "name":"x","enabled":true,"transport":{"kind":"http","url":"https://a.b","token":"secret"}
            }))
            .is_err(),
            "an unknown field could carry a secret"
        );

        let stdio_with = |args: Vec<String>, cwd: Option<&str>, env: Vec<McpEnvRef>| McpTransport::Stdio {
            command: "npx".into(),
            args,
            cwd: cwd.map(str::to_string),
            env,
        };
        let mut bad = vec![
            McpServerDraft {
                timeout_seconds: 0,
                ..stdio()
            },
            McpServerDraft {
                name: " ".into(),
                ..stdio()
            },
            with(McpTransport::Stdio {
                command: " npx".into(),
                args: vec![],
                cwd: None,
                env: vec![],
            }),
            with(stdio_with(vec![], Some("relative"), vec![])),
            with(stdio_with(vec!["a\0b".into()], None, vec![])),
            with(stdio_with(vec![], None, vec![reference("A", "B"), reference("a", "C")])),
            with(stdio_with(vec![], None, vec![reference("A", "secret value")])),
        ];
        for url in ["ftp://a.b", "https://user:pass@a.b/mcp", "not a url"] {
            bad.push(with(McpTransport::Http {
                url: url.into(),
                bearer_token_from: None,
            }));
        }
        bad.push(with(McpTransport::Http {
            url: "https://a.b/mcp".into(),
            bearer_token_from: Some("sk-123 ".into()),
        }));
        for draft in bad {
            assert!(draft.validate().is_err(), "accepted {draft:?}");
        }
        for id in ["files", "gh-2", "a_b"] {
            assert!(validate_mcp_server_id(id).is_ok());
        }
        for id in ["", "Files", "-x", "a.b", &"x".repeat(33)] {
            assert!(validate_mcp_server_id(id).is_err(), "accepted id {id}");
        }
    }
}
