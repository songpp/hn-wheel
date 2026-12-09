use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension, params};

use crate::model::{FlatComment, Story};

pub(crate) struct Store(Mutex<Connection>);

impl Store {
    pub(crate) fn open(path: &str) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS story_page_items (
                page INTEGER NOT NULL,
                rank INTEGER NOT NULL,
                id TEXT NOT NULL,
                title TEXT NOT NULL,
                url TEXT,
                author TEXT NOT NULL,
                points INTEGER NOT NULL,
                num_comments INTEGER NOT NULL,
                PRIMARY KEY (page, rank)
            );
            CREATE TABLE IF NOT EXISTS story_details (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                url TEXT,
                author TEXT NOT NULL,
                points INTEGER NOT NULL,
                num_comments INTEGER NOT NULL
            );
            -- The submitter's own text (Ask HN etc.). Its own table so existing
            -- story_details rows need no migration; no row means a link post.
            CREATE TABLE IF NOT EXISTS story_texts (
                story_id TEXT PRIMARY KEY,
                text TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS comments (
                story_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                id TEXT NOT NULL,
                author TEXT,
                text TEXT,
                depth INTEGER NOT NULL,
                created_at INTEGER NOT NULL,
                PRIMARY KEY (story_id, position)
            );
            -- Summaries cost money to regenerate, so they're cached per
            -- (story, language, model): one row per model keeps models
            -- comparable side by side. `json` is a serialized ThreadSummary.
            -- The old (story, language) table is only a cache; drop it.
            DROP TABLE IF EXISTS thread_summaries;
            CREATE TABLE IF NOT EXISTS thread_summaries_by_model (
                story_id TEXT NOT NULL,
                language TEXT NOT NULL,
                model TEXT NOT NULL,
                json TEXT NOT NULL,
                PRIMARY KEY (story_id, language, model)
            );",
        )?;
        Ok(Self(Mutex::new(conn)))
    }

    /// Recovers the guard on a poisoned mutex instead of unwrapping — a
    /// panicked-while-locked bug elsewhere shouldn't take down the whole
    /// process across the FFI boundary.
    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn load_story_page(&self, page: u32) -> rusqlite::Result<Vec<Story>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, title, url, author, points, num_comments
             FROM story_page_items WHERE page = ?1 ORDER BY rank ASC",
        )?;
        stmt.query_map(params![page], story_from_row)?.collect()
    }

    /// Replaces the whole cached ranking in one transaction, slicing it into
    /// pages of `page_size`. Pages after the first are cut from this same
    /// snapshot, so they can never overlap or skip as the live ranking moves.
    pub(crate) fn save_ranked_stories(
        &self,
        stories: &[Story],
        page_size: usize,
    ) -> rusqlite::Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM story_page_items", [])?;
        for (index, story) in stories.iter().enumerate() {
            tx.execute(
                "INSERT INTO story_page_items
                    (page, rank, id, title, url, author, points, num_comments)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    (index / page_size) as i64,
                    (index % page_size) as i64,
                    story.id,
                    story.title,
                    story.url,
                    story.author,
                    story.points,
                    story.num_comments,
                ],
            )?;
        }
        tx.commit()
    }

    pub(crate) fn load_story(&self, id: &str) -> rusqlite::Result<Option<Story>> {
        self.conn()
            .query_row(
                "SELECT id, title, url, author, points, num_comments
                 FROM story_details WHERE id = ?1",
                params![id],
                story_from_row,
            )
            .optional()
    }

    pub(crate) fn save_story(&self, story: &Story) -> rusqlite::Result<()> {
        self.conn().execute(
            "INSERT INTO story_details (id, title, url, author, points, num_comments)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                url = excluded.url,
                author = excluded.author,
                points = excluded.points,
                num_comments = excluded.num_comments",
            params![
                story.id,
                story.title,
                story.url,
                story.author,
                story.points,
                story.num_comments,
            ],
        )?;
        Ok(())
    }

    pub(crate) fn load_story_text(&self, id: &str) -> rusqlite::Result<Option<String>> {
        self.conn()
            .query_row(
                "SELECT text FROM story_texts WHERE story_id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
    }

    /// `None` removes any stored text, so a post whose body was deleted
    /// stops showing the stale copy.
    pub(crate) fn save_story_text(&self, id: &str, text: Option<&str>) -> rusqlite::Result<()> {
        let conn = self.conn();
        match text {
            Some(text) => conn.execute(
                "INSERT INTO story_texts (story_id, text) VALUES (?1, ?2)
                 ON CONFLICT(story_id) DO UPDATE SET text = excluded.text",
                params![id, text],
            ),
            None => conn.execute("DELETE FROM story_texts WHERE story_id = ?1", params![id]),
        }?;
        Ok(())
    }

    pub(crate) fn load_comments(&self, story_id: &str) -> rusqlite::Result<Vec<FlatComment>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, author, text, depth, created_at
             FROM comments WHERE story_id = ?1 ORDER BY position ASC",
        )?;
        stmt.query_map(params![story_id], |row| {
            Ok(FlatComment {
                id: row.get(0)?,
                author: row.get(1)?,
                text: row.get(2)?,
                depth: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?
        .collect()
    }

    pub(crate) fn save_comments(
        &self,
        story_id: &str,
        comments: &[FlatComment],
    ) -> rusqlite::Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM comments WHERE story_id = ?1",
            params![story_id],
        )?;
        for (position, comment) in comments.iter().enumerate() {
            tx.execute(
                "INSERT INTO comments (story_id, position, id, author, text, depth, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    story_id,
                    position as i64,
                    comment.id,
                    comment.author,
                    comment.text,
                    comment.depth,
                    comment.created_at,
                ],
            )?;
        }
        tx.commit()
    }

    pub(crate) fn load_summary_json(
        &self,
        story_id: &str,
        language: &str,
        model: &str,
    ) -> rusqlite::Result<Option<String>> {
        self.conn()
            .query_row(
                "SELECT json FROM thread_summaries_by_model
                 WHERE story_id = ?1 AND language = ?2 AND model = ?3",
                params![story_id, language, model],
                |row| row.get(0),
            )
            .optional()
    }

    pub(crate) fn save_summary_json(
        &self,
        story_id: &str,
        language: &str,
        model: &str,
        json: &str,
    ) -> rusqlite::Result<()> {
        self.conn().execute(
            "INSERT INTO thread_summaries_by_model (story_id, language, model, json)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(story_id, language, model) DO UPDATE SET json = excluded.json",
            params![story_id, language, model, json],
        )?;
        Ok(())
    }
}

fn story_from_row(row: &rusqlite::Row) -> rusqlite::Result<Story> {
    Ok(Story {
        id: row.get(0)?,
        title: row.get(1)?,
        url: row.get(2)?,
        author: row.get(3)?,
        points: row.get(4)?,
        num_comments: row.get(5)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn story(id: &str) -> Story {
        Story {
            id: id.to_string(),
            title: format!("title {id}"),
            url: Some(format!("https://example.com/{id}")),
            author: "alice".to_string(),
            points: 10,
            num_comments: 2,
        }
    }

    fn comment(id: &str, depth: u32) -> FlatComment {
        FlatComment {
            id: id.to_string(),
            author: Some("bob".to_string()),
            text: Some("hello".to_string()),
            depth,
            created_at: 1_700_000_000,
        }
    }

    #[test]
    fn slices_a_ranked_list_into_pages() {
        let store = Store::from_connection(Connection::open_in_memory().unwrap()).unwrap();

        let stories: Vec<Story> = ["1", "2", "3", "4", "5"].map(story).into();
        store.save_ranked_stories(&stories, 2).unwrap();

        let ids = |page| -> Vec<String> {
            store
                .load_story_page(page)
                .unwrap()
                .into_iter()
                .map(|s| s.id)
                .collect()
        };
        assert_eq!(ids(0), ["1", "2"]);
        assert_eq!(ids(1), ["3", "4"]);
        assert_eq!(ids(2), ["5"]);
        assert!(ids(3).is_empty());
    }

    #[test]
    fn saving_a_new_ranking_replaces_every_page() {
        let store = Store::from_connection(Connection::open_in_memory().unwrap()).unwrap();

        store
            .save_ranked_stories(&[story("1"), story("2"), story("3")], 2)
            .unwrap();
        store.save_ranked_stories(&[story("9")], 2).unwrap();

        assert_eq!(store.load_story_page(0).unwrap().len(), 1);
        assert_eq!(store.load_story_page(0).unwrap()[0].id, "9");
        assert!(store.load_story_page(1).unwrap().is_empty());
    }

    #[test]
    fn round_trips_story_details() {
        let store = Store::from_connection(Connection::open_in_memory().unwrap()).unwrap();

        assert!(store.load_story("1").unwrap().is_none());

        store.save_story(&story("1")).unwrap();
        assert_eq!(store.load_story("1").unwrap().unwrap().title, "title 1");

        let mut updated = story("1");
        updated.points = 999;
        store.save_story(&updated).unwrap();
        assert_eq!(store.load_story("1").unwrap().unwrap().points, 999);
    }

    #[test]
    fn story_text_round_trips_and_none_clears_it() {
        let store = Store::from_connection(Connection::open_in_memory().unwrap()).unwrap();

        assert!(store.load_story_text("1").unwrap().is_none());

        store.save_story_text("1", Some("body")).unwrap();
        store.save_story_text("1", Some("edited")).unwrap();
        assert_eq!(store.load_story_text("1").unwrap().as_deref(), Some("edited"));
        assert!(store.load_story_text("2").unwrap().is_none());

        store.save_story_text("1", None).unwrap();
        assert!(store.load_story_text("1").unwrap().is_none());
    }

    #[test]
    fn round_trips_comments_preserving_order_and_depth() {
        let store = Store::from_connection(Connection::open_in_memory().unwrap()).unwrap();

        let comments = vec![comment("1", 0), comment("2", 1), comment("3", 0)];
        store.save_comments("story-a", &comments).unwrap();

        let loaded = store.load_comments("story-a").unwrap();
        let ids_and_depths: Vec<(&str, u32)> =
            loaded.iter().map(|c| (c.id.as_str(), c.depth)).collect();
        assert_eq!(ids_and_depths, vec![("1", 0), ("2", 1), ("3", 0)]);
        assert!(store.load_comments("story-b").unwrap().is_empty());
    }

    #[test]
    fn summaries_are_keyed_by_story_language_and_model() {
        let store = Store::from_connection(Connection::open_in_memory().unwrap()).unwrap();
        let load = |lang, model| store.load_summary_json("1", lang, model).unwrap();

        assert!(load("en", "opus").is_none());

        store
            .save_summary_json("1", "en", "opus", "{\"v\":1}")
            .unwrap();
        store
            .save_summary_json("1", "zh-Hant", "opus", "{\"v\":2}")
            .unwrap();
        store
            .save_summary_json("1", "en", "haiku", "{\"v\":3}")
            .unwrap();
        assert_eq!(load("en", "opus").unwrap(), "{\"v\":1}");
        assert_eq!(load("zh-Hant", "opus").unwrap(), "{\"v\":2}");
        assert_eq!(load("en", "haiku").unwrap(), "{\"v\":3}");

        // Regenerating replaces only that model's row.
        store
            .save_summary_json("1", "en", "opus", "{\"v\":4}")
            .unwrap();
        assert_eq!(load("en", "opus").unwrap(), "{\"v\":4}");
        assert_eq!(load("en", "haiku").unwrap(), "{\"v\":3}");
    }
}
