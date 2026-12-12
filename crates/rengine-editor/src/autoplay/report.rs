//! Offline AutoPlay report. Project text is data in an inert JSON script element.
//! Never interpolate a project title, an actor id, or a CLI message as markup.
use serde_json::Value;

const TEMPLATE: &str = include_str!("report.html");
const PAYLOAD: &str = "__AUTOPLAY_PAYLOAD__";

pub(super) fn html(report: &Value) -> crate::Result<String> {
    let mut data = report.clone();
    if !data.is_object() {
        return Err("AutoPlay report must be an object".into());
    }
    // JavaScript numbers cannot preserve every u64 seed.
    if let Some(seed) = data["seed"].as_u64() {
        data["seed"] = Value::String(seed.to_string());
    }
    // Only the executable that made this report is used in copied commands.
    data["program"] = Value::String(std::env::current_exe()?.to_string_lossy().into_owned());
    let json = serde_json::to_string(&data)?
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    Ok(TEMPLATE.replacen(PAYLOAD, &json, 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn untrusted_game_text_cannot_end_the_data_block() {
        let title = "</script><img src=https://example.invalid onerror=alert(1)>&\u{2028}돌";
        let page =
            html(&json!({"title":title,"seed":u64::MAX,"failures":[{"actor":title}]})).unwrap();
        assert_eq!(TEMPLATE.matches(PAYLOAD).count(), 1);
        let (before, after) = TEMPLATE.split_once(PAYLOAD).unwrap();
        let payload = page
            .strip_prefix(before)
            .unwrap()
            .strip_suffix(after)
            .unwrap();
        assert!(!payload.contains(['<', '>', '&', '\u{2028}', '\u{2029}']));
        let data: Value = serde_json::from_str(payload).unwrap();
        assert_eq!(data["title"], title);
        assert_eq!(data["failures"][0]["actor"], title);
        assert_eq!(data["seed"], u64::MAX.to_string());
    }

    #[test]
    fn no_remote_dependencies_or_html_sinks() {
        let page = html(&json!({"runs":0,"failures":[]})).unwrap();
        assert!(page.contains("default-src 'none'"));
        assert!(page.contains("connect-src 'none'"));
        for forbidden in [
            "innerHTML",
            "insertAdjacentHTML",
            "document.write",
            "fetch(",
            "eval(",
            "<script src",
        ] {
            assert!(!page.contains(forbidden), "{forbidden}");
        }
    }
}
