//! Рекламные вставки внутри роликов YouTube по открытой базе SponsorBlock.
//! Серверу уходят только первые знаки отпечатка ролика: под них подходят тысячи роликов, и какой смотрят, он не узнаёт.
use crate::http;
use serde_json::Value;
use sha2::{Digest, Sha256};

const API: &str = "https://sponsor.ajay.app/api/skipSegments/";

/// Номер ролика из адреса YouTube.
pub fn video(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    if !matches!(host, "www.youtube.com" | "m.youtube.com" | "youtube.com") {
        return None;
    }
    let q = path.strip_prefix("watch?")?.split('#').next()?;
    let id = q.split('&').find_map(|p| p.strip_prefix("v="))?;
    (id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| id.to_string())
}

pub fn segments(id: &str, more: bool) -> Result<Vec<[f64; 2]>, String> {
    let sum = Sha256::digest(id.as_bytes()).iter().take(2).map(|b| format!("{b:02x}")).collect::<String>();
    let kinds = if more { "%5B%22sponsor%22%2C%22selfpromo%22%2C%22interaction%22%5D" } else { "%5B%22sponsor%22%5D" };
    let (code, body) = http::get_raw(&format!("{API}{sum}?categories={kinds}&actionTypes=%5B%22skip%22%5D"), 12)?;
    match code {
        200 => Ok(pick(&serde_json::from_slice(&body).unwrap_or_default(), id)),
        404 => Ok(vec![]), // для этого ролика ничего не отмечено
        c => Err(format!("SponsorBlock ответил кодом {c}")),
    }
}

/// Отрезки нужного ролика по порядку, без повторов и бессмыслицы.
fn pick(all: &Value, id: &str) -> Vec<[f64; 2]> {
    let mut v: Vec<[f64; 2]> = all
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["videoID"] == id)
        .flat_map(|x| x["segments"].as_array().cloned().unwrap_or_default())
        .filter(|s| s["actionType"].as_str().is_none_or(|a| a == "skip"))
        .filter_map(|s| Some([s["segment"][0].as_f64()?, s["segment"][1].as_f64()?]))
        .filter(|[a, b]| *a >= 0.0 && b.is_finite() && b - a >= 1.0)
        .collect();
    v.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<[f64; 2]> = vec![];
    for s in v {
        match out.last_mut() {
            Some(l) if s[0] <= l[1] + 0.5 => l[1] = l[1].max(s[1]),
            _ => out.push(s),
        }
    }
    out.truncate(100);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn video_is_read_only_from_youtube() {
        for (u, want) in [
            ("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10s", Some("dQw4w9WgXcQ")), ("https://youtube.com/watch?list=x&v=dQw4w9WgXcQ#a", Some("dQw4w9WgXcQ")),
            ("https://www.youtube.com/", None), ("https://evil.com/watch?v=dQw4w9WgXcQ", None), ("https://www.youtube.com/watch?v=короткий", None), ("https://www.youtube.com/watch?v=a", None),
        ] {
            assert_eq!(video(u).as_deref(), want, "{u}");
        }
    }

    #[test]
    fn segments_of_another_video_are_ignored_and_overlaps_join() {
        let s = |a: f64, b: f64, t: &str| json!({"segment": [a, b], "actionType": t});
        let all = json!([
            {"videoID": "other", "segments": [s(0.0, 500.0, "skip")]},
            {"videoID": "mine", "segments": [s(60.0, 90.0, "skip"), s(10.0, 20.0, "skip"), s(85.0, 100.0, "skip"), s(5.0, 5.2, "skip"), s(30.0, 40.0, "mute"), {"segment": ["x"]}]},
        ]);
        assert_eq!(pick(&all, "mine"), [[10.0, 20.0], [60.0, 100.0]]);
        assert!(pick(&Value::Null, "mine").is_empty());
    }
}
