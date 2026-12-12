//! Self-contained, read-only project review. Only the compiled-in template supplies executable code.
use crate::{Result, assets::local_file, model::Game};
use base64::prelude::*;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, html};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn documents(root: &Path) -> Result<Vec<String>> {
    let mut docs = Vec::new();
    let mut stack = vec![root.join("docs")];
    let canonical = root.canonicalize()?;
    while let Some(dir) = stack.pop() {
        if !dir.exists() || dir.is_symlink() || !dir.canonicalize()?.starts_with(&canonical) {
            continue;
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                stack.push(entry.path());
            } else if entry.file_type()?.is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            {
                docs.push(
                    entry
                        .path()
                        .strip_prefix(root)?
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    docs.sort();
    Ok(docs)
}

fn local_reference(doc: &str, link: &str) -> Option<String> {
    if link.contains([':', '\\', '?']) || link.starts_with('/') {
        return None;
    }
    if link.is_empty() {
        return Some(doc.to_owned());
    }
    let mut path = doc.split('/').collect::<Vec<_>>();
    path.pop();
    for part in link.split('/') {
        match part {
            ".." => {
                path.pop()?;
            }
            "." | "" => (),
            _ => path.push(part),
        }
    }
    Some(path.join("/"))
}

fn inline_image(root: &Path, relative: &str, remaining: &mut u64) -> Option<String> {
    let folder = relative.split('/').next()?;
    if !matches!(folder, "docs" | "assets") {
        return None;
    }
    let file = local_file(root, relative, folder).ok()?;
    let len = file.metadata().ok()?.len();
    if len > *remaining || len > 4_194_304 {
        return None;
    }
    let bytes = fs::read(file).ok()?;
    let format = image::guess_format(&bytes).ok()?;
    let mime = match format {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpeg",
        _ => return None,
    };
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(&bytes), format)
        .into_dimensions()
        .ok()?;
    if u64::from(w) * u64::from(h) > 16_000_000 {
        return None;
    }
    *remaining -= len;
    Some(format!(
        "data:image/{mime};base64,{}",
        BASE64_STANDARD.encode(bytes)
    ))
}

fn render(root: &Path, paths: &[String], doc: &str, text: &str, remaining: &mut u64) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut output = String::new();
    let events = Parser::new_ext(text, options).map(|mut event| {
        match &mut event {
            Event::Html(raw) | Event::InlineHtml(raw) => return Event::Text(raw.clone()),
            Event::Start(Tag::Link {
                dest_url,
                link_type,
                ..
            }) => {
                let (path, fragment) = dest_url.split_once('#').unwrap_or((&*dest_url, ""));
                let target = local_reference(doc, path)
                    .and_then(|p| paths.iter().position(|d| d == &p))
                    .map(|index| {
                        format!("#doc-{index}:{}", BASE64_URL_SAFE_NO_PAD.encode(fragment))
                    })
                    .unwrap_or_else(|| "#unavailable".into());
                *link_type = LinkType::Inline;
                *dest_url = target.into();
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                *dest_url = local_reference(doc, dest_url)
                    .and_then(|p| inline_image(root, &p, remaining))
                    .unwrap_or_else(|| "data:,".into())
                    .into();
            }
            _ => (),
        }
        event
    });
    html::push_html(&mut output, events);
    output
}

pub fn write(root: &Path, game: &Game, diagnostics: &[String]) -> Result<PathBuf> {
    let paths = documents(root)?;
    let mut docs = Vec::new();
    let mut budget = 32 * 1024 * 1024;
    for doc in &paths {
        let path = local_file(root, doc, "docs")?;
        let len = path.metadata()?.len();
        let content = if len > budget || len > 4 * 1024 * 1024 {
            "문서가 미리보기 용량을 초과했습니다.".into()
        } else {
            budget -= len;
            let text = fs::read_to_string(path)?;
            render(root, &paths, doc, &text, &mut budget)
        };
        docs.push(json!({"path":doc,"content":content}));
    }
    // Keep user text inside a JSON data block, including literal </script> and comment tokens.
    let data = json!({"game":game,"diagnostics":diagnostics,"docs":docs})
        .to_string()
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e");
    let dest = crate::project::safe_dir(root, ".rengine")?.join("preview.html");
    let html = include_str!("preview.html").replacen("{{DATA}}", &data, 1);
    crate::project::write(&dest, html.as_bytes())?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_links_stay_in_project_and_html_is_text() {
        let paths = vec!["docs/design.md".to_string(), "docs/chapter/part.md".into()];
        let text = r#"## Intro

[go](../design.md#section) [external](https://example.invalid) [run](javascript:danger)
![remote](https://example.invalid/data.png)

<script>bad()</script>
<img onerror="bad()">
"#;
        let html = render(Path::new("."), &paths, &paths[1], text, &mut 0);
        assert!(html.contains("<h2>Intro</h2>") && html.contains("href=\"#doc-0:"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(
            !html.contains("<script>") && !html.contains("https:") && !html.contains("javascript:")
        );
        assert_eq!(local_reference(&paths[1], "../../../private"), None);
    }

    #[test]
    fn review_payload_is_inert_and_refreshable() {
        let root = std::env::temp_dir().join(format!("rengine-review-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join(".rengine")).unwrap();
        let game = Game {
            title: "</script><script>alert(1)</script>".into(),
            ..Default::default()
        };
        let output = write(&root, &game, &[]).unwrap();
        assert!(!fs::read_to_string(&output).unwrap().contains(&game.title));
        write(&root, &game, &["new issue".into()]).unwrap();
        assert!(fs::read_to_string(&output).unwrap().contains("new issue"));
        fs::remove_file(output).unwrap();
        fs::remove_dir(root.join(".rengine")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
