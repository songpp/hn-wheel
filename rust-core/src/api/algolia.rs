use crate::model::CommentNode;
use crate::ranking::Candidate;
use crate::{HnError, model::Story};

const SEARCH_ENDPOINT: &str = "https://hn.algolia.com/api/v1/search";
const ITEMS_ENDPOINT: &str = "https://hn.algolia.com/api/v1/items";
/// Algolia caps any query at 1000 reachable hits; this is that cap.
const MAX_HITS: u32 = 1000;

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
    created_at_i: Option<i64>,
}

/// One request for the highest-scoring stories created after `since`
/// (`/search` with no query orders by points). The caller re-ranks them.
pub(crate) async fn fetch_story_candidates(
    client: &reqwest::Client,
    since: i64,
) -> Result<Vec<Candidate>, HnError> {
    let response = client
        .get(SEARCH_ENDPOINT)
        .query(&[
            ("tags", "story"),
            ("numericFilters", &format!("created_at_i>{since}")),
            ("hitsPerPage", &MAX_HITS.to_string()),
            (
                "attributesToRetrieve",
                "objectID,title,url,author,points,num_comments,created_at_i",
            ),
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

    Ok(hits_to_candidates(body.hits))
}

/// Hits without a title or timestamp can't be shown or ranked, so they're dropped.
fn hits_to_candidates(hits: Vec<AlgoliaHit>) -> Vec<Candidate> {
    hits.into_iter()
        .filter_map(|hit| {
            Some(Candidate {
                story: Story {
                    id: hit.object_id,
                    title: hit.title?,
                    url: hit.url,
                    author: hit.author.unwrap_or_default(),
                    points: hit.points.unwrap_or(0),
                    num_comments: hit.num_comments.unwrap_or(0),
                },
                created_at: hit.created_at_i?,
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
    /// HTML body of a text post. Null for link posts.
    text: Option<String>,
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
pub(crate) struct Item {
    pub story: Story,
    pub text: Option<String>,
    pub comments: Vec<CommentNode>,
}

pub(crate) async fn fetch_item(client: &reqwest::Client, id: &str) -> Result<Item, HnError> {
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

    Ok(into_item(body))
}

fn into_item(body: AlgoliaItem) -> Item {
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
    let text = body
        .text
        .as_deref()
        .map(html_to_markdown)
        .filter(|text| !text.is_empty());

    Item {
        story,
        text,
        comments: body.children.into_iter().map(comment_to_node).collect(),
    }
}

fn comment_to_node(comment: AlgoliaComment) -> CommentNode {
    CommentNode {
        id: comment.id.to_string(),
        author: comment.author,
        text: comment.text.as_deref().map(html_to_markdown),
        created_at: comment.created_at_i.unwrap_or(0),
        children: comment.children.into_iter().map(comment_to_node).collect(),
    }
}

enum Token<'a> {
    Tag(&'a str),
    Text(&'a str),
}

fn tokenize(html: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        if lt > 0 {
            tokens.push(Token::Text(&rest[..lt]));
        }
        rest = &rest[lt + 1..];
        match rest.find('>') {
            Some(gt) => {
                tokens.push(Token::Tag(&rest[..gt]));
                rest = &rest[gt + 1..];
            }
            // Unterminated '<' — shouldn't happen in well-formed HN markup,
            // but treat it as literal text rather than losing the rest.
            None => {
                tokens.push(Token::Text(rest));
                rest = "";
            }
        }
    }
    if !rest.is_empty() {
        tokens.push(Token::Text(rest));
    }
    tokens
}

/// HN comment bodies only ever contain `<p>`, `<i>`, `<a href>` and
/// `<pre><code>` — a hand-rolled tokenizer is enough, no need for an
/// HTML-parsing dependency for four tags. Output is a small Markdown subset
/// (just links survive as `[text](<url>)`) rather than plain text, so Swift
/// can render it with `AttributedString(markdown:)` — tappable links without
/// any HTML parsing on the client, keeping Swift strictly presentational.
fn html_to_markdown(html: &str) -> String {
    let mut out = String::new();
    let mut open_link_href: Option<String> = None;
    let mut in_pre = false;

    for token in tokenize(html) {
        match token {
            Token::Text(text) => {
                let decoded = decode_entities(text);
                if in_pre {
                    out.push_str(&escape_markdown(&decoded));
                } else {
                    // Browsers show a bare newline in HTML as a space, so
                    // line breaks inside a paragraph are just source wrapping.
                    let collapsed = collapse_whitespace(&decoded);
                    let at_line_start = out.is_empty() || out.ends_with([' ', '\n']);
                    let text = if at_line_start {
                        collapsed.trim_start()
                    } else {
                        &collapsed
                    };
                    out.push_str(&escape_markdown(text));
                }
            }
            Token::Tag(tag) => {
                let lower = tag.trim().to_ascii_lowercase();
                if lower == "p" {
                    out.truncate(out.trim_end_matches(' ').len());
                    out.push_str("\n\n");
                } else if lower == "pre" {
                    in_pre = true;
                } else if lower == "/pre" {
                    in_pre = false;
                } else if lower == "a" || lower.starts_with("a ") {
                    if let Some(href) = extract_href(tag) {
                        out.push('[');
                        open_link_href = Some(decode_entities(&href));
                    }
                } else if lower == "/a"
                    && let Some(href) = open_link_href.take()
                {
                    out.push_str("](<");
                    out.push_str(&href);
                    out.push_str(">)");
                }
                // <i>, <code> and their closing tags are intentionally
                // dropped — only links and paragraph breaks need to survive.
            }
        }
    }

    out.trim().to_string()
}

/// HTML's rule outside `<pre>`: any run of whitespace is one space.
fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(ch);
            in_space = false;
        }
    }
    out
}

fn extract_href(tag: &str) -> Option<String> {
    let marker = "href=\"";
    let start = tag.find(marker)? + marker.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_string())
}

/// Escapes Markdown-active characters in literal comment text so arbitrary
/// user text can't be misread as Markdown syntax by the Swift-side parser.
/// `<`/`>` go out as entities rather than a backslash escape because
/// CommonMark parses bare `<...>` as inline raw HTML — entities are decoded
/// back to the literal character for display without reopening that door.
fn escape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\\' | '`' | '*' | '_' | '[' | ']' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest
            .find(';')
            .and_then(|semi| decode_one_entity(&rest[1..semi]).map(|ch| (ch, semi)));
        match decoded {
            Some((ch, semi)) => {
                out.push(ch);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_one_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            if let Some(hex) = entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
            {
                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
            } else {
                entity
                    .strip_prefix('#')?
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_hits_without_a_title_or_timestamp_and_defaults_missing_fields() {
        let response: AlgoliaResponse = serde_json::from_str(
            r#"{
                "hits": [
                    {"objectID": "1", "title": "Show HN: thing", "url": "https://example.com", "author": "alice", "points": 42, "num_comments": 7, "created_at_i": 1000},
                    {"objectID": "2", "title": null, "url": null, "author": "bob", "points": 1, "num_comments": 0, "created_at_i": 1000},
                    {"objectID": "3", "title": "no metadata", "created_at_i": 2000},
                    {"objectID": "4", "title": "no timestamp"}
                ]
            }"#,
        )
        .unwrap();

        let candidates = hits_to_candidates(response.hits);

        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].story.id, "1");
        assert_eq!(
            candidates[0].story.url.as_deref(),
            Some("https://example.com")
        );
        assert_eq!(candidates[0].created_at, 1000);
        assert_eq!(candidates[1].story.id, "3");
        assert_eq!(candidates[1].story.author, "");
        assert_eq!(candidates[1].story.points, 0);
    }

    #[test]
    fn keeps_a_text_posts_body_as_markdown_and_drops_an_empty_one() {
        let item = |text: &str| -> Item {
            into_item(
                serde_json::from_str(&format!(
                    r#"{{"id": 7, "title": "Ask HN: q", "author": "a", "points": 3, "text": {text}, "children": []}}"#
                ))
                .unwrap(),
            )
        };

        let ask = item(r#""Why?<p>See <a href=\"https://example.com\">this</a>.""#);
        assert_eq!(
            ask.text.as_deref(),
            Some("Why?\n\nSee [this](<https://example.com>).")
        );
        assert!(item("null").text.is_none());
        assert!(item(r#""""#).text.is_none());
        assert!(item(r#""<p>""#).text.is_none());
    }

    #[test]
    fn strips_non_link_tags_and_decodes_entities() {
        let html = "<p>Quoting &quot;Rust&quot; &amp; <i>emphasis</i>.";
        assert_eq!(html_to_markdown(html), "Quoting \"Rust\" & emphasis.");
    }

    #[test]
    fn a_bare_newline_is_a_space_but_paragraph_breaks_survive() {
        assert_eq!(html_to_markdown("so I mostly\napplied  to jobs"), "so I mostly applied to jobs");
        // Whitespace around a paragraph break doesn't leak into the output.
        assert_eq!(html_to_markdown("a \n<p> b\nc"), "a\n\nb c");
        // A newline right before a link still separates the words.
        assert_eq!(
            html_to_markdown("see\n<a href=\"https://e.com\">e</a>"),
            "see [e](<https://e.com>)"
        );
    }

    #[test]
    fn code_blocks_keep_their_newlines_and_indentation() {
        assert_eq!(
            html_to_markdown("<p>run:<p><pre><code>x\n  y</code></pre>"),
            "run:\n\nx\n  y"
        );
    }

    #[test]
    fn decodes_numeric_and_hex_entities() {
        assert_eq!(html_to_markdown("a&#x2F;b&#47;c"), "a/b/c");
    }

    #[test]
    fn turns_anchor_tags_into_markdown_links() {
        let html = "<p>See <a href=\"https://example.com/foo&amp;bar\">this</a>.";
        assert_eq!(
            html_to_markdown(html),
            "See [this](<https://example.com/foo&bar>)."
        );
    }

    #[test]
    fn escapes_markdown_special_characters_in_plain_text() {
        // A raw '<' here would be parsed as an (unrecognized) tag — HN's API
        // always HTML-escapes literal angle brackets in user text, so this
        // is what real input looks like.
        assert_eq!(
            html_to_markdown("a_b [not a link] *bold* &lt;tag-looking&gt;"),
            r"a\_b \[not a link\] \*bold\* &lt;tag-looking&gt;"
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
