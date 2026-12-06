use serde::Serialize;
use serde::de::DeserializeOwned;

use super::Error;

const USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct HttpClient {
    inner: reqwest::Client,
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

impl HttpClient {
    pub fn new() -> Result<Self, Error> {
        let inner = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .map_err(Error::Build)?;
        Ok(Self { inner })
    }

    pub fn from_reqwest(inner: reqwest::Client) -> Self {
        Self { inner }
    }

    pub fn inner(&self) -> &reqwest::Client {
        &self.inner
    }

    pub async fn head(&self, url: &str, timeout: std::time::Duration) -> Option<u64> {
        let url = super::mirror::rewrite_url(url);
        let response = self.inner.head(&url).timeout(timeout).send().await.ok()?;
        if response.status().as_u16() != 200 {
            return None;
        }
        Some(response.content_length().unwrap_or(0))
    }

    pub async fn get(&self, url: &str, bearer: Option<&str>) -> Result<Response, Error> {
        // Automatic mode tries the currently preferred source first and falls
        // back to the other mirror when the first one is unavailable. This
        // keeps small metadata requests resilient without racing every call.
        let mut candidates = super::mirror::candidates(url, None);
        if candidates.len() > 1 {
            let preferred = super::mirror::preferred();
            candidates.sort_by_key(|candidate| candidate.source != preferred);
        }
        let mut last_response = None;
        let mut last_error = None;
        for (index, candidate) in candidates.iter().enumerate() {
            match self.get_once(&candidate.url, bearer).await {
                Ok(response) => {
                    if response.is_success() || index + 1 == candidates.len() {
                        return Ok(response);
                    }
                    last_response = Some(response);
                }
                Err(error) => last_error = Some(error),
            }
        }
        match last_response {
            Some(response) => Ok(response),
            None => Err(last_error.expect("at least one request candidate")),
        }
    }

    async fn get_once(&self, url: &str, bearer: Option<&str>) -> Result<Response, Error> {
        let mut request = self.inner.get(url).header("Accept", "application/json");
        if let Some(token) = bearer {
            request = request.bearer_auth(token);
        }
        Self::collect(request).await
    }

    pub async fn post_json<B: Serialize + ?Sized>(
        &self,
        url: &str,
        body: &B,
        bearer: Option<&str>,
    ) -> Result<Response, Error> {
        let url = super::mirror::rewrite_url(url);
        let mut request = self
            .inner
            .post(&url)
            .header("Accept", "application/json")
            .json(body);
        if let Some(token) = bearer {
            request = request.bearer_auth(token);
        }
        Self::collect(request).await
    }

    pub async fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<Response, Error> {
        let url = super::mirror::rewrite_url(url);
        let request = self
            .inner
            .post(&url)
            .header("Accept", "application/json")
            .form(form);
        Self::collect(request).await
    }

    async fn collect(request: reqwest::RequestBuilder) -> Result<Response, Error> {
        let response = request.send().await?;
        let status = response.status().as_u16();
        let body = response.text().await?;
        Ok(Response { status, body })
    }
}

impl Response {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn json<T: DeserializeOwned>(&self) -> Result<T, Error> {
        Ok(serde_json::from_str(&self.body)?)
    }
}
