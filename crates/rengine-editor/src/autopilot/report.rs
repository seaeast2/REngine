//! Fully offline review. Provider text and game content are always escaped.
use serde_json::Value;
use std::fmt::Write;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn text(v: &Value) -> String {
    esc(v.as_str().unwrap_or("–"))
}
fn rate(v: &Value) -> String {
    v.as_f64()
        .map(|n| format!("{n:.1}%"))
        .unwrap_or_else(|| "—".into())
}

fn picture(view: &Value, label: &str) -> String {
    let Some(file) = view["frame"]
        .as_str()
        .and_then(|v| v.strip_prefix("frames/"))
        .filter(|f| {
            f.strip_suffix(".png").is_some_and(|n| {
                !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        })
    else {
        return String::new();
    };
    format!(
        r#"<figure><a href="frames/{file}"><img loading="lazy" src="frames/{file}" alt="{label}"></a><figcaption>{label} · {}틱 · {}</figcaption></figure>"#,
        view["tick"].as_u64().unwrap_or_default(),
        text(&view["phase"])
    )
}

pub(super) fn html(s: &Value, events: &[Value]) -> String {
    let config = &s["settings"];
    let mut timeline = String::new();
    let mut roles = String::new();
    for (key, label) in [
        ("create", "게임 제작"),
        ("test", "테스트"),
        ("repair", "수정"),
        ("verify", "재검증"),
    ] {
        let name = match config[key].as_str() {
            Some("codex") => "Codex CLI",
            Some("claude") => "Claude Code",
            _ => "—",
        };
        let _ = write!(roles, "<div>{label}<b>{name}</b></div>");
    }
    for e in events {
        let data = &e["data"];
        let stage = match e["stage"].as_str() {
            Some("create") => "제작",
            Some("play") => "Live Play",
            Some("test") => "테스트",
            Some("verify") => "재검증",
            Some("repair") => "수정",
            Some("apply") => "적용",
            _ => "기록",
        };
        let who = match e["provider"].as_str() {
            Some("codex") => "Codex",
            Some("claude") => "Claude Code",
            _ => "REngine",
        };
        let _ = write!(
            timeline,
            "<article><small>{:02} / {stage}　·　{who}</small><p>{}</p>",
            e["round"].as_u64().unwrap_or_default(),
            text(&e["message"])
        );
        if e["stage"] == "play" {
            timeline.push_str(&picture(data, "플레이"));
            if let Some(issues) = data["issues"].as_array() {
                for issue in issues {
                    let _ = write!(timeline, "<p class=issue>관찰 · {}</p>", text(issue));
                }
            }
        }
        if let Some(pairs) = data["pairs"].as_array() {
            for pair in pairs {
                let _ = write!(
                    timeline,
                    "<div class=pair>{}{}</div>",
                    picture(&pair["before"], "수정 전"),
                    picture(&pair["after"], "수정 후보")
                );
            }
        }
        if let Some(replay) = data["replay"].as_str().filter(|v| {
            v.strip_prefix("live-")
                .and_then(|s| s.strip_suffix(".json"))
                .is_some_and(|n| n.parse::<u32>().is_ok())
        }) {
            let _ = write!(
                timeline,
                r#"<a href="{replay}">입력 리플레이 · {}</a>"#,
                text(&data["live"]["outcome"]["phase"])
            );
        }
        if let Some(id) = data["autoplay"]
            .as_str()
            .filter(|s| s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            let _ = write!(
                timeline,
                r#"<a href="../../autoplay/{id}/report.html">AutoPlay 리포트 열기 ↗</a>"#
            );
        }
        if let Some(comparison) = data.get("comparison") {
            let _ = write!(
                timeline,
                "<p>동일 입력 통과율　{} → {}　·　성공에서 실패로 전환 {}건　·　새 이상 징후 {}건</p>",
                rate(&comparison["before"]["rate"]),
                rate(&comparison["after"]["rate"]),
                comparison["regressions"].as_u64().unwrap_or_default(),
                comparison["new_issues"].as_u64().unwrap_or_default()
            );
        }
        let _ = write!(
            timeline,
            "<details><summary>세부 기록</summary><pre>{}</pre></details></article>",
            esc(&serde_json::to_string_pretty(data).unwrap_or_default())
        );
    }
    let result = match s["status"].as_str() {
        Some("failed") => "오류",
        Some("stopped") => "중단",
        Some("running") => "실행 중",
        _ if s["goal_met"] == true => "목표 달성",
        _ => "종료",
    };
    let policy = if config["apply"] == true {
        "검증 후 자동 적용"
    } else {
        "후보만 저장"
    };
    let mode = if config["live"] == true {
        format!("LIVE PLAY　/　{}", text(&config["mode"]).to_uppercase())
    } else {
        "AI PROVIDER MANAGER".into()
    };
    format!(
        r#"<!doctype html><html lang="ko"><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; style-src 'unsafe-inline'">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>REngine 자율 실행 기록</title>
<style>
*{{box-sizing:border-box}}body{{margin:0;background:#0c141f;color:#f3f7ff;font:16px/1.6 'Malgun Gothic',sans-serif}}
main{{max-width:1020px;margin:auto;padding:50px 5vw}}header,small,a{{color:#83efd0;font-weight:bold}}
h1{{font-size:clamp(28px,4vw,40px);margin:12px 0}}section{{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:10px;margin:24px 0}}
article,section div{{background:#162437;border:1px solid #2a425e;border-radius:12px;padding:18px 22px}}section div,footer,summary{{color:#bdcfe4;font-size:14px}}b{{display:block;color:white;font-size:18px;margin-top:4px}}
article{{margin:12px 0;overflow-wrap:anywhere}}article p{{margin:8px 0;white-space:pre-wrap}}details{{margin-top:10px}}summary{{cursor:pointer}}pre{{white-space:pre-wrap;background:#0c1725;padding:16px;border-radius:8px}}footer{{margin-top:24px}}
figure{{margin:14px 0;max-width:640px;min-width:0}}figure img{{display:block;width:100%;border-radius:9px;aspect-ratio:16/9}}figcaption{{margin-top:6px;font-size:13px;color:#b6cde0}}.pair{{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(260px,100%),1fr));gap:15px}}.issue{{color:#ffce81}}
</style><main><header>RENGINE　/　{mode}</header>
<h1>자율 실행 기록 · {result}</h1><p>{}</p>
<section>{roles}</section>
<p>{policy}　·　라운드 {} / {}　·　적용 {}회　·　목표 {}%　·　현재 통과율 {}</p>
{timeline}<footer>시뮬레이션의 변형 입력 통과율입니다. 라운드 간에는 공략 경로가 달라질 수 있습니다. <a href="report.json">JSON 원본</a></footer></main></html>"#,
        text(&s["reason"]),
        s["round"],
        s["rounds"],
        s["applied"],
        config["target"],
        rate(&s["summary"]["rate"])
    )
}

#[test]
fn html_escapes_model_data() {
    let s = html(
        &serde_json::json!({"reason":"<script>bad</script>"}),
        &[serde_json::json!({"message":"<img src=x>","data":{"autoplay":"../escape"}})],
    );
    assert!(
        s.contains("&lt;script&gt;")
            && !s.contains("<img")
            && !s.contains("href=\"../../autoplay/")
    );
}
