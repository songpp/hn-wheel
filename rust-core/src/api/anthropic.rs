//! Messages API client over raw HTTP — Anthropic ships no Rust SDK.
//!
//! One non-streaming call that returns schema-constrained JSON. The output
//! is a few hundred tokens, so streaming would only add parsing code.

use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::HeaderValue;
use serde_json::{Value, json};

use crate::HnError;
use crate::model::SummaryModel;

const ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
/// Gates `fallbacks: "default"`: a request the safety classifiers decline is
/// re-run server-side on Anthropic's recommended substitute model.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Thinking tokens count against `max_tokens`, so this is far above the size
/// of the JSON we expect back.
const MAX_TOKENS: u32 = 16_000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

/// Sends `user` with `system` and returns the model's text, which the
/// `schema` constraint guarantees is JSON matching it.
pub(crate) async fn complete_json(
    client: &reqwest::Client,
    api_key: &str,
    model: SummaryModel,
    system: &str,
    user: &str,
    schema: Value,
) -> Result<String, HnError> {
    // A key containing characters illegal in a header can't be a real key.
    let mut key = HeaderValue::from_str(api_key).map_err(|_| HnError::ApiKeyRejected)?;
    // Keeps the key out of reqwest's Debug output and any HTTP tracing.
    key.set_sensitive(true);

    let mut request = client
        .post(ENDPOINT)
        .header("x-api-key", key)
        .header("anthropic-version", API_VERSION)
        .timeout(REQUEST_TIMEOUT)
        .json(&build_request(model, system, user, schema));
    // The beta header and the `fallbacks` body field travel together; the
    // API rejects either one without the other.
    if model.supports_server_fallback() {
        request = request.header("anthropic-beta", FALLBACK_BETA);
    }
    let response = request
        .send()
        .await
        .map_err(|err| HnError::Network(err.to_string()))?;

    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|err| HnError::Network(err.to_string()))?;

    if !status.is_success() {
        return Err(status_error(status, &text));
    }

    let body: Value =
        serde_json::from_str(&text).map_err(|err| HnError::Decode(err.to_string()))?;
    extract_text(&body)
}

fn build_request(model: SummaryModel, system: &str, user: &str, schema: Value) -> Value {
    let mut request = json!({
        "model": model.api_id(),
        "max_tokens": MAX_TOKENS,
        // These models think by default and effort is the only dial. Their
        // defaults differ (Sonnet 5.5 is `high`, the others `medium`), so it
        // is pinned: a model comparison should vary the model, not the effort.
        "output_config": {
            "effort": "medium",
            "format": { "type": "json_schema", "schema": schema },
        },
        "system": system,
        "messages": [{ "role": "user", "content": user }],
    });
    if model.supports_server_fallback() {
        request["fallbacks"] = json!("default");
    }
    request
}

fn extract_text(body: &Value) -> Result<String, HnError> {
    // HTTP 200 doesn't mean success: a declined request comes back with
    // `stop_reason: "refusal"` and no usable content.
    match body["stop_reason"].as_str() {
        Some("refusal") => return Err(HnError::Ai("the model declined this request".into())),
        Some("max_tokens") => return Err(HnError::Ai("the response was cut off".into())),
        _ => {}
    }

    body["content"]
        .as_array()
        .and_then(|blocks| blocks.iter().find(|block| block["type"] == "text"))
        .and_then(|block| block["text"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| HnError::Decode("response had no text block".into()))
}

fn status_error(status: StatusCode, body: &str) -> HnError {
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return HnError::ApiKeyRejected;
    }
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "no error detail".into());
    HnError::Ai(format!("{status}: {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_carries_schema_effort_and_fallbacks() {
        let schema = json!({ "type": "object" });
        let req = build_request(SummaryModel::Opus55, "sys", "usr", schema.clone());

        assert_eq!(req["model"], "claude-opus-5-5");
        assert_eq!(req["fallbacks"], "default");
        assert_eq!(req["output_config"]["effort"], "medium");
        assert_eq!(req["output_config"]["format"]["type"], "json_schema");
        assert_eq!(req["output_config"]["format"]["schema"], schema);
        assert_eq!(req["system"], "sys");
        assert_eq!(req["messages"][0]["role"], "user");
        assert_eq!(req["messages"][0]["content"], "usr");
        // Removed on this model family; sending either is a 400.
        assert!(req.get("temperature").is_none());
        assert!(req.get("thinking").is_none());
    }

    #[test]
    fn each_model_maps_to_its_api_id() {
        for (model, id) in [
            (SummaryModel::Fable51, "claude-fable-5-1"),
            (SummaryModel::Opus55, "claude-opus-5-5"),
            (SummaryModel::Sonnet55, "claude-sonnet-5-5"),
            (SummaryModel::Haiku55, "claude-haiku-5-5"),
        ] {
            assert_eq!(build_request(model, "s", "u", json!({}))["model"], id);
        }
    }

    #[test]
    fn haiku_requests_omit_fallbacks() {
        let haiku = build_request(SummaryModel::Haiku55, "s", "u", json!({}));
        assert!(haiku.get("fallbacks").is_none());

        for model in [SummaryModel::Fable51, SummaryModel::Opus55, SummaryModel::Sonnet55] {
            let req = build_request(model, "s", "u", json!({}));
            assert_eq!(req["fallbacks"], "default", "{model:?}");
        }
    }

    #[test]
    fn extracts_the_text_block_after_a_thinking_block() {
        let body = json!({
            "stop_reason": "end_turn",
            "content": [
                { "type": "thinking", "thinking": "" },
                { "type": "text", "text": "{\"ok\":true}" },
            ],
        });
        assert_eq!(extract_text(&body).unwrap(), "{\"ok\":true}");
    }

    #[test]
    fn refusal_and_truncation_are_errors_not_empty_results() {
        for reason in ["refusal", "max_tokens"] {
            let body = json!({ "stop_reason": reason, "content": [] });
            assert!(matches!(extract_text(&body), Err(HnError::Ai(_))));
        }
    }

    #[test]
    fn missing_text_block_is_a_decode_error() {
        let body = json!({ "stop_reason": "end_turn", "content": [] });
        assert!(matches!(extract_text(&body), Err(HnError::Decode(_))));
    }

    #[test]
    fn auth_failures_map_to_api_key_rejected() {
        let body = r#"{"error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
        assert!(matches!(
            status_error(StatusCode::UNAUTHORIZED, body),
            HnError::ApiKeyRejected
        ));
    }

    #[test]
    fn other_failures_surface_the_api_message() {
        let body = r#"{"error":{"type":"rate_limit_error","message":"slow down"}}"#;
        let HnError::Ai(msg) = status_error(StatusCode::TOO_MANY_REQUESTS, body) else {
            panic!("expected HnError::Ai");
        };
        assert!(msg.contains("slow down"), "{msg}");

        // Non-JSON bodies (a gateway's HTML error page) still yield an error.
        assert!(matches!(
            status_error(StatusCode::BAD_GATEWAY, "<html>"),
            HnError::Ai(_)
        ));
    }
}
