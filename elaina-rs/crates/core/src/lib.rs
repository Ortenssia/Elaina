pub mod domain;
pub mod engine;
pub mod infra;
pub mod interface;
pub mod renderer;
pub mod runtime;
pub mod service;

use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Database error: {0}")]
    Database(String),

    #[error("Config error: {0}")]
    Config(String),

    #[error("API error: {0}")]
    Api(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Parse error: {0}")]
    Parse(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Unsupported: {0}")]
    Unsupported(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("{message}")]
    Conflict {
        code: String,
        message: String,
        details: serde_json::Value,
    },

    #[error("{0}")]
    Other(String),
}

impl From<serde_yaml::Error> for AppError {
    fn from(e: serde_yaml::Error) -> Self {
        AppError::Config(e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Parse(e.to_string())
    }
}

pub(crate) fn format_reqwest_error(e: &reqwest::Error) -> String {
    let mut tags: Vec<&str> = Vec::new();
    if e.is_timeout() {
        tags.push("timeout");
    }
    if e.is_connect() {
        tags.push("connect");
    }
    if e.is_body() {
        tags.push("body");
    }
    if e.is_decode() {
        tags.push("decode");
    }
    let mut causes = Vec::new();
    let mut current = std::error::Error::source(e);
    while let Some(source) = current {
        let text = source.to_string();
        if !text.is_empty() && causes.last().map(String::as_str) != Some(text.as_str()) {
            causes.push(text);
        }
        current = source.source();
    }
    let base = e.to_string();
    let tag_prefix = if tags.is_empty() {
        String::new()
    } else {
        format!("[{}] ", tags.join(","))
    };
    if causes.is_empty() {
        format!("{tag_prefix}{base}")
    } else {
        format!("{tag_prefix}{base} (cause: {})", causes.join(" -> "))
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Api(format_reqwest_error(&e))
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Other(e.to_string())
    }
}

#[cfg(feature = "postgres")]
impl From<tokio_postgres::Error> for AppError {
    fn from(error: tokio_postgres::Error) -> Self {
        // A server error displays only as "db error"; keep its SQLSTATE and
        // message so failures can be diagnosed.
        match error.as_db_error() {
            Some(db) => AppError::Database(format!(
                "{} {}: {}",
                db.severity(),
                db.code().code(),
                db.message()
            )),
            None => AppError::Database(error.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
