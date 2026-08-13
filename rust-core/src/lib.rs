mod api;
mod model;

pub use model::Story;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum HnError {
    #[error("network error: {0}")]
    Network(String),
    #[error("failed to parse response: {0}")]
    Decode(String),
}

#[derive(uniffi::Object)]
pub struct HnClient {
    http: reqwest::Client,
}

#[uniffi::export(async_runtime = "tokio")]
impl HnClient {
    #[uniffi::constructor]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::new(),
        }
    }

    pub async fn top_stories(&self) -> Result<Vec<Story>, HnError> {
        api::algolia::fetch_top_stories(&self.http).await
    }
}
