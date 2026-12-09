mod api;
mod model;
mod ranking;
mod store;
mod summary;

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub use model::{FlatComment, Position, Story, StoryDetail, SummaryModel, ThreadSummary};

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
    /// An AI call was attempted before `set_api_key`.
    #[error("no Anthropic API key configured")]
    NoApiKey,
    /// Anthropic returned 401/403. Swift should send the user back to key entry.
    #[error("Anthropic rejected the API key")]
    ApiKeyRejected,
    /// Anything else the AI path can fail on: refusal, truncation, quota.
    #[error("AI request failed: {0}")]
    Ai(String),
    #[error("not found: {0}")]
    NotFound(String),
}

#[derive(uniffi::Object)]
pub struct HnClient {
    http: reqwest::Client,
    store: Arc<store::Store>,
    /// Lives in memory only. Swift owns persistence (Keychain) and hands the
    /// key over at launch, so Rust never touches secure storage.
    api_key: Mutex<Option<String>>,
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
            api_key: Mutex::new(None),
        })
    }

    /// `None` or a blank string clears the key.
    pub fn set_api_key(&self, key: Option<String>) {
        let key = key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty());
        *self.api_key.lock().unwrap_or_else(|p| p.into_inner()) = key;
    }

    pub fn has_api_key(&self) -> bool {
        self.api_key().is_some()
    }

    pub async fn cached_top_stories(&self, page: u32) -> Result<Vec<Story>, HnError> {
        let store = Arc::clone(&self.store);
        run_blocking(move || store.load_story_page(page)).await
    }

    /// Page 0 fetches recent stories, ranks them (see `ranking`) and replaces
    /// the whole cached ranking. Later pages are slices of that snapshot and
    /// never hit the network, so paging stays consistent; pull-to-refresh
    /// (page 0) is what moves the ranking.
    pub async fn refresh_top_stories(&self, page: u32) -> Result<Vec<Story>, HnError> {
        if page > 0 {
            return self.cached_top_stories(page).await;
        }

        let now = now_unix();
        let candidates =
            api::algolia::fetch_story_candidates(&self.http, now - ranking::CANDIDATE_WINDOW_SECS)
                .await?;
        let ranked = ranking::rank(candidates, now);
        if ranked.is_empty() {
            // Don't let an empty response wipe a good offline cache.
            return Err(HnError::Network("no stories returned".to_owned()));
        }

        let store = Arc::clone(&self.store);
        let to_save = ranked.clone();
        run_blocking(move || store.save_ranked_stories(&to_save, ranking::PAGE_SIZE)).await?;

        Ok(ranked.into_iter().take(ranking::PAGE_SIZE).collect())
    }

    pub async fn cached_story_detail(&self, id: String) -> Result<Option<StoryDetail>, HnError> {
        let store = Arc::clone(&self.store);
        run_blocking(move || {
            let Some(story) = store.load_story(&id)? else {
                return Ok(None);
            };
            let text = store.load_story_text(&id)?;
            let comments = store.load_comments(&id)?;
            Ok(Some(StoryDetail {
                story,
                text,
                comments,
            }))
        })
        .await
    }

    pub async fn refresh_story_detail(&self, id: String) -> Result<StoryDetail, HnError> {
        let api::algolia::Item {
            mut story,
            text,
            comments: comment_nodes,
        } = api::algolia::fetch_item(&self.http, &id).await?;
        let comments = model::flatten_comments(comment_nodes);
        story.num_comments = comments.len() as i32;

        let store = Arc::clone(&self.store);
        let to_save_story = story.clone();
        let to_save_text = text.clone();
        let to_save_comments = comments.clone();
        run_blocking(move || {
            store.save_story(&to_save_story)?;
            store.save_story_text(&id, to_save_text.as_deref())?;
            store.save_comments(&id, &to_save_comments)
        })
        .await?;

        Ok(StoryDetail {
            story,
            text,
            comments,
        })
    }

    /// `language` is a BCP 47 tag (e.g. "zh-Hant"). Language and model are
    /// both part of the cache key, so each model keeps its own summary.
    pub async fn cached_thread_summary(
        &self,
        story_id: String,
        language: String,
        model: SummaryModel,
    ) -> Result<Option<ThreadSummary>, HnError> {
        let store = Arc::clone(&self.store);
        let json =
            run_blocking(move || store.load_summary_json(&story_id, &language, model.api_id()))
                .await?;
        Ok(json.and_then(|json| {
            // A row from an older schema is a cache miss, not an error.
            serde_json::from_str(&json)
                .inspect_err(|err| tracing::warn!("discarding undecodable cached summary: {err}"))
                .ok()
        }))
    }

    /// Summarizes from the comments already in the SQLite cache, so the
    /// thread never crosses the FFI boundary a second time. The story must
    /// have been opened (and so cached) first.
    pub async fn generate_thread_summary(
        &self,
        story_id: String,
        language: String,
        model: SummaryModel,
    ) -> Result<ThreadSummary, HnError> {
        let api_key = self.api_key().ok_or(HnError::NoApiKey)?;

        let store = Arc::clone(&self.store);
        let id = story_id.clone();
        let cached = run_blocking(move || {
            let Some(story) = store.load_story(&id)? else {
                return Ok(None);
            };
            let text = store.load_story_text(&id)?;
            let comments = store.load_comments(&id)?;
            Ok(Some((story, text, comments)))
        })
        .await?;
        let Some((story, text, comments)) = cached else {
            return Err(HnError::NotFound(format!("story {story_id} isn't cached")));
        };

        let prompt = summary::build_prompt(&story, text.as_deref(), &comments, &language)?;
        let text = api::anthropic::complete_json(
            &self.http,
            &api_key,
            model,
            &prompt.system,
            &prompt.user,
            summary::schema(),
        )
        .await?;
        let result = summary::parse_summary(&text, &prompt, model, now_unix())?;

        let json =
            serde_json::to_string(&result).map_err(|err| HnError::Decode(err.to_string()))?;
        let store = Arc::clone(&self.store);
        // The call is already paid for; failing to cache it shouldn't throw
        // the result away.
        if let Err(err) = run_blocking(move || {
            store.save_summary_json(&story_id, &language, model.api_id(), &json)
        })
        .await
        {
            tracing::warn!("couldn't cache thread summary: {err}");
        }

        Ok(result)
    }
}

impl HnClient {
    fn api_key(&self) -> Option<String> {
        self.api_key
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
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
