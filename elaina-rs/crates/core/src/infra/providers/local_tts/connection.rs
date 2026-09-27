use crate::{AppError, Result};
use std::{sync::OnceLock, time::Duration};

static CLIENT: OnceLock<std::result::Result<reqwest::Client, String>> = OnceLock::new();

/// Transport settings supplied by the service profile, independent of orchestration.
#[derive(Clone, Debug)]
pub struct TtsConnection {
    base_url: String,
    timeout: Duration,
    client: reqwest::Client,
}

impl TtsConnection {
    pub fn new(base_url: &str, timeout: Duration) -> Result<Self> {
        let url = reqwest::Url::parse(base_url)
            .map_err(|error| AppError::Config(format!("Invalid TTS endpoint: {error}")))?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || timeout.is_zero()
        {
            return Err(AppError::Config("TTS requires an HTTP(S) endpoint without credentials, query or fragment and a positive timeout".into()));
        }
        let client = CLIENT
            .get_or_init(|| {
                reqwest::Client::builder()
                    .build()
                    .map_err(|error| error.to_string())
            })
            .as_ref()
            .map_err(|error| {
                AppError::Api(format!("Failed to initialize TTS HTTP client: {error}"))
            })?
            .clone();
        Ok(Self {
            base_url: url.as_str().trim_end_matches('/').to_string(),
            timeout,
            client,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub(super) fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.request(reqwest::Method::GET, path)
    }

    pub(super) fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.request(reqwest::Method::POST, path)
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.client
            .request(
                method,
                format!("{}/{}", self.base_url, path.trim_start_matches('/')),
            )
            .timeout(self.timeout)
    }
}
