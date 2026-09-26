//! Bounded HTTP for auxiliary model APIs. Never include remote error bodies or
//! signed download URLs in errors that enter dialogue history.
use crate::{AppError, Result};
use futures::StreamExt;
use reqwest::{Client, Response, Url};
use std::time::Duration;

pub(super) fn client(timeout: u64) -> Result<Client> {
    Ok(Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(timeout.clamp(10, 180)))
        .build()?)
}

pub(super) fn http_url(raw: &str) -> Result<Url> {
    let url = Url::parse(raw).map_err(|_| AppError::Config("Invalid HTTP endpoint".into()))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(AppError::Config(
            "Expected an HTTP(S) URL without embedded credentials or fragment".into(),
        ));
    }
    Ok(url)
}

pub(super) async fn bounded_body(response: Response, limit: usize) -> Result<Vec<u8>> {
    if !response.status().is_success() {
        return Err(AppError::Api(format!(
            "Model API returned HTTP {}",
            response.status().as_u16()
        )));
    }
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err(AppError::Api("Model response exceeds size limit".into()));
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| AppError::Api("Unable to read model response".into()))?;
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(AppError::Api("Model response exceeds size limit".into()));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
