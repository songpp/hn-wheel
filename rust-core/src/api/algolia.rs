use crate::model::CommentNode;
use crate::{HnError, model::Story};

const SEARCH_ENDPOINT: &str = "https://hn.algolia.com/api/v1/search";
const ITEMS_ENDPOINT: &str = "https://hn.algolia.com/api/v1/items";
const HITS_PER_PAGE: u32 = 20;

#[derive(serde::Deserialize)]
struct AlgoliaResponse {
    hits: Vec<AlgoliaHit>,
}

#[derive(serde::Deserialize)]
struct AlgoliaHit {
    #[serde(rename = "objectID")]
    object_id: String,
    title: Option<String>,
    url: Option<String>,
    author: Option<String>,
    points: Option<i32>,
    num_comments: Option<i32>,
}

pub(crate) async fn fetch_top_stories(
    client: &reqwest::Client,
    page: u32,
) -> Result<Vec<Story>, HnError> {
    let response = client
        .get(SEARCH_ENDPOINT)
        .query(&[
            ("tags", "front_page"),
            ("page", &page.to_string()),
            ("hitsPerPage", &HITS_PER_PAGE.to_string()),
        ])
        .send()
        .await
        .map_err(|err| HnError::Network(err.to_string()))?;

    if !response.status().is_success() {
        return Err(HnError::Network(format!(
            "unexpected status: {}",
            response.status()
        )));
    }

    let body: AlgoliaResponse = response
        .json()
        .await
        .map_err(|err| HnError::Decode(err.to_string()))?;

    Ok(hits_to_stories(body.hits))
}

fn hits_to_stories(hits: Vec<AlgoliaHit>) -> Vec<Story> {
    hits.into_iter()
        .filter_map(|hit| {
            Some(Story {
                id: hit.object_id,
                title: hit.title?,
                url: hit.url,
                author: hit.author.unwrap_or_default(),
                points: hit.points.unwrap_or(0),
                num_comments: hit.num_comments.unwrap_or(0),
            })
        })
        .collect()
}

#[derive(serde::Deserialize)]
struct AlgoliaItem {
    id: i64,
    title: Option<String>,
    url: Option<String>,
    author: Option<String>,
    points: Option<i32>,
    #[serde(default)]
    children: Vec<AlgoliaComment>,
}

#[derive(serde::Deserialize)]
struct AlgoliaComment {
    id: i64,
    author: Option<String>,
    text: Option<String>,
    created_at_i: Option<i64>,
    #[serde(default)]
    children: Vec<AlgoliaComment>,
}

/// Fetches a story plus its whole comment tree in one request — the reason
/// CLAUDE.md picks Algolia over the official Firebase API here, which would
/// need one request per comment.
pub(crate) async fn fetch_item(
    client: &reqwest::Client,
    id: &str,
) -> Result<(Story, Vec<CommentNode>), HnError> {
    let response = client
        .get(format!("{ITEMS_ENDPOINT}/{id}"))
        .send()
        .await
        .map_err(|err| HnError::Network(err.to_string()))?;

    if !response.status().is_success() {
        return Err(HnError::Network(format!(
            "unexpected status: {}",
            response.status()
        )));
    }

    let body: AlgoliaItem = response
        .json()
        .await
        .map_err(|err| HnError::Decode(err.to_string()))?;

    let comment_nodes: Vec<CommentNode> = body.children.into_iter().map(comment_to_node).collect();

    // num_comments is computed from the flattened tree by the caller rather
    // than trusted off this response — the item endpoint doesn't reliably
    // carry a count field, and a live count from what we just fetched is
    // more accurate anyway.
    let story = Story {
        id: body.id.to_string(),
        title: body.title.unwrap_or_default(),
        url: body.url,
        author: body.author.unwrap_or_default(),
        points: body.points.unwrap_or(0),
        num_comments: 0,
    };

    Ok((story, comment_nodes))
}

fn comment_to_node(comment: AlgoliaComment) -> CommentNode {
    CommentNode {
        id: comment.id.to_string(),
        author: comment.author,
        text: comment.text.as_deref().map(html_to_plain_text),
        created_at: comment.created_at_i.unwrap_or(0),
        children: comment.children.into_iter().map(comment_to_node).collect(),
    }
}

/// HN comment bodies only ever contain `<p>`, `<i>`, `<a href>` and
/// `<pre><code>` — a hand-rolled strip is enough and keeps Swift strictly
/// presentational (no HTML parsing on the client) without pulling in an
/// HTML-parsing dependency for four tags.
fn html_to_plain_text(html: &str) -> String {
    // `<p>` needs to leave a paragraph break behind, so swap it in before
    // the generic tag strip below turns every tag into nothing.
    let with_breaks = html.replace("<p>", "\n\n");

    let mut out = String::with_capacity(with_breaks.len());
    let mut in_tag = false;
    for ch in with_breaks.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if in_tag => {}
            _ => out.push(ch),
        }
    }

    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_hits_without_a_title_and_defaults_missing_fields() {
        let response: AlgoliaResponse = serde_json::from_str(
            r#"{
                "hits": [
                    {"objectID": "1", "title": "Show HN: thing", "url": "https://example.com", "author": "alice", "points": 42, "num_comments": 7},
                    {"objectID": "2", "title": null, "url": null, "author": "bob", "points": 1, "num_comments": 0},
                    {"objectID": "3", "title": "no metadata"}
                ]
            }"#,
        )
        .unwrap();

        let stories = hits_to_stories(response.hits);

        assert_eq!(stories.len(), 2);
        assert_eq!(stories[0].id, "1");
        assert_eq!(stories[0].url.as_deref(), Some("https://example.com"));
        assert_eq!(stories[1].id, "3");
        assert_eq!(stories[1].author, "");
        assert_eq!(stories[1].points, 0);
    }

    #[test]
    fn strips_tags_and_decodes_entities() {
        let html = "<p>Quoting &quot;Rust&quot; &amp; <a href=\"https://example.com\">a link</a>.";
        assert_eq!(
            html_to_plain_text(html),
            "Quoting \"Rust\" & a link."
        );
    }

    #[test]
    fn maps_deleted_comment_with_null_author_and_text() {
        let comment: AlgoliaComment = serde_json::from_str(
            r#"{"id": 5, "author": null, "text": null, "created_at_i": null, "children": []}"#,
        )
        .unwrap();

        let node = comment_to_node(comment);

        assert_eq!(node.id, "5");
        assert!(node.author.is_none());
        assert!(node.text.is_none());
        assert_eq!(node.created_at, 0);
    }
}
