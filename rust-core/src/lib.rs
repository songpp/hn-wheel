mod api;
mod model;
mod store;

use std::sync::Arc;

pub use model::{FlatComment, Story, StoryDetail};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum HnError {
    #[error("network error: {0}")]
    Network(String),
    #[error("failed to parse response: {0}")]
    Decode(String),
    #[error("storage error: {0}")]
    Storage(String),
}

#[derive(uniffi::Object)]
pub struct HnClient {
    http: reqwest::Client,
    store: Arc<store::Store>,
}

#[uniffi::export(async_runtime = "tokio")]
impl HnClient {
    /// `db_path` is where SQLite persists the offline cache. Rust has no
    /// notion of the iOS sandbox's Application Support directory, so the
    /// path must come from Swift.
    #[uniffi::constructor]
    pub fn new(db_path: String) -> Result<Self, HnError> {
        let store =
            store::Store::open(&db_path).map_err(|err| HnError::Storage(err.to_string()))?;
        Ok(Self {
            http: reqwest::Client::new(),
            store: Arc::new(store),
        })
    }

    pub async fn cached_top_stories(&self, page: u32) -> Result<Vec<Story>, HnError> {
        let store = Arc::clone(&self.store);
        run_blocking(move || store.load_story_page(page)).await
    }

    pub async fn refresh_top_stories(&self, page: u32) -> Result<Vec<Story>, HnError> {
        let stories = api::algolia::fetch_top_stories(&self.http, page).await?;

        let store = Arc::clone(&self.store);
        let to_save = stories.clone();
        run_blocking(move || store.save_story_page(page, &to_save)).await?;

        Ok(stories)
    }

    pub async fn cached_story_detail(&self, id: String) -> Result<Option<StoryDetail>, HnError> {
        let store = Arc::clone(&self.store);
        run_blocking(move || {
            let Some(story) = store.load_story(&id)? else {
                return Ok(None);
            };
            let comments = store.load_comments(&id)?;
            Ok(Some(StoryDetail { story, comments }))
        })
        .await
    }

    pub async fn refresh_story_detail(&self, id: String) -> Result<StoryDetail, HnError> {
        let (mut story, comment_nodes) = api::algolia::fetch_item(&self.http, &id).await?;
        let comments = model::flatten_comments(comment_nodes);
        story.num_comments = comments.len() as i32;

        let store = Arc::clone(&self.store);
        let to_save_story = story.clone();
        let to_save_comments = comments.clone();
        run_blocking(move || {
            store.save_story(&to_save_story)?;
            store.save_comments(&id, &to_save_comments)
        })
        .await?;

        Ok(StoryDetail { story, comments })
    }
}

/// `rusqlite` is synchronous; running it inline in an async fn would block
/// the tokio worker thread, which the Swift side is relying on never
/// happening. `spawn_blocking` moves it to a thread meant for exactly this.
async fn run_blocking<T, F>(f: F) -> Result<T, HnError>
where
    F: FnOnce() -> rusqlite::Result<T> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|err| HnError::Storage(err.to_string()))?
        .map_err(|err| HnError::Storage(err.to_string()))
}
