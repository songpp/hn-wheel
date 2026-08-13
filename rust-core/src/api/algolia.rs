use crate::{HnError, model::Story};

const SEARCH_ENDPOINT: &str = "https://hn.algolia.com/api/v1/search";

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

pub(crate) async fn fetch_top_stories(client: &reqwest::Client) -> Result<Vec<Story>, HnError> {
    let response = client
        .get(SEARCH_ENDPOINT)
        .query(&[("tags", "front_page")])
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
}
