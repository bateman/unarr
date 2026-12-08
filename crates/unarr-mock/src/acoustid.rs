//! AcoustID's lookup, as Lidarr's `FingerprintingService` asks it: a form,
//! gzip compressed, of `fingerprint.<i>` and `duration.<i>`, answered from
//! `tests/fixtures/metadata/api.acoustid.org/fingerprints.json`, hand-made
//! in AcoustID's shape (docs/phase-6-lidarr.md, decision 12). The twin of
//! `scripts/mock-servarr.py`'s `acoustid`.

use std::io::Read;
use std::path::Path;

use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::{json, Value};

use crate::clients::{percent_decode, Reply};

pub const HOST: &str = "api.acoustid.org";

/// The answer to `POST /api.acoustid.org/v2/lookup`, or `None` for any
/// other request.
pub fn handle(
    fixtures: &Path,
    method: &Method,
    path: &str,
    headers: &HeaderMap,
    body: &[u8],
) -> Option<Reply> {
    if path != format!("/{HOST}/v2/lookup") || method != Method::POST {
        return None;
    }
    let gzip = headers
        .get("content-encoding")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("gzip"));
    let mut text = String::new();
    if gzip {
        flate2::read::GzDecoder::new(body)
            .read_to_string(&mut text)
            .ok()?;
    } else {
        text = String::from_utf8_lossy(body).into_owned();
    }
    let form: Vec<(String, String)> = text
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (percent_decode(k), percent_decode(v)))
        .collect();
    let get = |k: &str| form.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    let known: Value = std::fs::read(fixtures.join("metadata").join(HOST).join("fingerprints.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}));
    let mut answers = Vec::new();
    let mut i = 0;
    while let Some(fp) = get(&format!("fingerprint.{i}")) {
        if get(&format!("duration.{i}")).is_none() {
            let body = json!({"error": {"code": 2, "message": format!("missing required parameter \"duration.{i}\"")}, "status": "error"});
            return Some(
                (
                    StatusCode::OK,
                    body.to_string().into_bytes(),
                    "application/json",
                    "acoustid error".into(),
                )
                    .into(),
            );
        }
        let results = known.get(&fp).map(|e| vec![e.clone()]).unwrap_or_default();
        answers.push(json!({"index": i, "results": results}));
        i += 1;
    }
    let body = json!({"fingerprints": answers, "status": "ok"});
    Some(
        (
            StatusCode::OK,
            body.to_string().into_bytes(),
            "application/json",
            format!("acoustid {i} fingerprints"),
        )
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_clips_fingerprint_is_answered_with_its_recording() {
        let fixtures = crate::fixtures_dir();
        let known: Value = serde_json::from_slice(
            &std::fs::read(fixtures.join("metadata/api.acoustid.org/fingerprints.json")).unwrap(),
        )
        .unwrap();
        let (fp, entry) = known
            .as_object()
            .unwrap()
            .iter()
            .find(|(k, _)| !k.starts_with('_'))
            .unwrap();
        let form = format!("client=x&format=json&meta=recordingids&batch=1&duration.0=6&fingerprint.0={fp}&duration.1=6&fingerprint.1=AQAAunknown");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(form.as_bytes()).unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("content-encoding", "gzip".parse().unwrap());
        let reply = handle(
            &fixtures,
            &Method::POST,
            "/api.acoustid.org/v2/lookup",
            &headers,
            &gz.finish().unwrap(),
        )
        .unwrap();
        let v: Value = serde_json::from_slice(&reply.body).unwrap();
        assert_eq!(v["status"], "ok");
        assert_eq!(v["fingerprints"][0]["results"][0], *entry);
        assert_eq!(v["fingerprints"][1]["results"], json!([]));
        assert!(handle(
            &fixtures,
            &Method::GET,
            "/api.acoustid.org/v2/lookup",
            &headers,
            b""
        )
        .is_none());
    }
}
