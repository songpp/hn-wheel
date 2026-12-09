#[derive(Debug, Clone, uniffi::Record)]
pub struct Story {
    pub id: String,
    pub title: String,
    pub url: Option<String>,
    pub author: String,
    pub points: i32,
    pub num_comments: i32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FlatComment {
    pub id: String,
    pub author: Option<String>,
    /// A small Markdown subset: links survive as `[text](<url>)`, everything
    /// else is escaped plain text. Render with `AttributedString(markdown:)`
    /// on the Swift side rather than displaying raw.
    pub text: Option<String>,
    pub depth: u32,
    pub created_at: i64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct StoryDetail {
    pub story: Story,
    /// The submitter's own text (Ask HN, text-only Show HN), in the same
    /// Markdown subset as `FlatComment::text`. `None` for link posts.
    pub text: Option<String>,
    pub comments: Vec<FlatComment>,
}

/// Models the summary feature can run on. A closed enum rather than a free
/// string so a typo can't reach the API and the UI can list the choices.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum,
)]
pub enum SummaryModel {
    Fable51,
    Opus55,
    Sonnet55,
    Haiku55,
}

impl SummaryModel {
    pub(crate) fn api_id(self) -> &'static str {
        match self {
            Self::Fable51 => "claude-fable-5-1",
            Self::Opus55 => "claude-opus-5-5",
            Self::Sonnet55 => "claude-sonnet-5-5",
            Self::Haiku55 => "claude-haiku-5-5",
        }
    }

    /// Whether the request may carry `fallbacks: "default"` (re-run a
    /// classifier-declined request on another model server-side). Haiku 5.5
    /// has no server-side refusal fallback, so it must be left out.
    pub(crate) fn supports_server_fallback(self) -> bool {
        !matches!(self, Self::Haiku55)
    }
}

/// One stance taken in a discussion. Serde derives because the whole
/// `ThreadSummary` is cached as JSON.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct Position {
    pub label: String,
    pub summary: String,
    /// Usernames of commenters who argue this position.
    pub authors: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct ThreadSummary {
    pub overview: String,
    pub positions: Vec<Position>,
    pub objections: Vec<String>,
    /// Large threads are trimmed (deepest replies first) to bound cost. The
    /// UI shows these so a partial summary never passes as a full one.
    pub comments_included: u32,
    pub comments_total: u32,
    pub generated_at: i64,
    /// Which model wrote it, so a cached summary is never mistaken for
    /// another model's when comparing.
    pub model: SummaryModel,
}

/// Internal only — never crosses the FFI boundary. `api::algolia` builds
/// this from the recursive Algolia item response; `flatten_comments` turns
/// it into the flat, depth-tagged shape UniFFI is allowed to export.
pub(crate) struct CommentNode {
    pub id: String,
    pub author: Option<String>,
    pub text: Option<String>,
    pub created_at: i64,
    pub children: Vec<CommentNode>,
}

pub(crate) fn flatten_comments(nodes: Vec<CommentNode>) -> Vec<FlatComment> {
    let mut out = Vec::new();
    for node in nodes {
        flatten_into(node, 0, &mut out);
    }
    out
}

fn flatten_into(node: CommentNode, depth: u32, out: &mut Vec<FlatComment>) {
    out.push(FlatComment {
        id: node.id,
        author: node.author,
        text: node.text,
        depth,
        created_at: node.created_at,
    });
    for child in node.children {
        flatten_into(child, depth + 1, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(id: &str) -> CommentNode {
        CommentNode {
            id: id.to_string(),
            author: Some("someone".to_string()),
            text: Some("text".to_string()),
            created_at: 0,
            children: Vec::new(),
        }
    }

    #[test]
    fn flattens_depth_first_preserving_order_and_depth() {
        // 1
        // ├─ 2
        // │  └─ 3
        // └─ 4
        let tree = vec![
            CommentNode {
                children: vec![CommentNode {
                    children: vec![leaf("3")],
                    ..leaf("2")
                }],
                ..leaf("1")
            },
            leaf("4"),
        ];

        let flat = flatten_comments(tree);

        let ids_and_depths: Vec<(&str, u32)> =
            flat.iter().map(|c| (c.id.as_str(), c.depth)).collect();
        assert_eq!(
            ids_and_depths,
            vec![("1", 0), ("2", 1), ("3", 2), ("4", 0)]
        );
    }

    #[test]
    fn preserves_deleted_comments_as_placeholders() {
        let deleted = CommentNode {
            author: None,
            text: None,
            ..leaf("5")
        };
        let flat = flatten_comments(vec![deleted]);

        assert_eq!(flat.len(), 1);
        assert!(flat[0].author.is_none());
        assert!(flat[0].text.is_none());
    }
}
