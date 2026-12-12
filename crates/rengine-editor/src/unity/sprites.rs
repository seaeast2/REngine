//! Unity's TextureImporter YAML subset. A sprite rectangle uses a bottom-left
//! origin. Keep that convention until selecting pixels from the source image.
use crate::Result;
use image::ImageFormat;
use std::io::Cursor;
use std::{fs, path::Path};

/// Frame ids are filenames, never paths. The manifest uses top-left pixel coordinates,
/// unlike TextureImporter metadata. Grouping by atlas avoids decoding for every pose.
pub(super) fn export(source: &Path, out: &Path, manifest: &Path) -> Result<serde_json::Value> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Frame {
        id: String,
        crop: Option<[u32; 4]>,
        #[serde(default)]
        flip: bool,
    }
    if fs::metadata(source)?.len() > super::MAX_FILE || fs::metadata(manifest)?.len() > 1024 * 1024
    {
        return Err("sprite input size limit exceeded".into());
    }
    let frames: Vec<Frame> = serde_json::from_slice(&fs::read(manifest)?)?;
    let bytes = fs::read(source)?;
    crate::assets::inspect_bytes(&bytes, "png")?;
    let image = image::load_from_memory_with_format(&bytes, ImageFormat::Png)?;
    let mut paths = std::collections::BTreeSet::new();
    let mut total = 0u64;
    let mut jobs = vec![];
    for frame in frames {
        let [x, y, w, h] = frame.crop.unwrap_or([0, 0, image.width(), image.height()]);
        let path = out.join(format!("{}.png", frame.id));
        if frame.id.is_empty()
            || frame.id.len() > 128
            || !frame
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            || !paths.insert(frame.id.to_ascii_lowercase())
            || path.try_exists()?
            || path.is_symlink()
            || w == 0
            || h == 0
            || x.saturating_add(w) > image.width()
            || y.saturating_add(h) > image.height()
        {
            return Err(format!("invalid or existing sprite {}", frame.id).into());
        }
        total += u64::from(w) * u64::from(h);
        if total > 128_000_000 {
            return Err("sprite output size limit exceeded".into());
        }
        jobs.push((path, x, y, w, h, frame.flip));
    }
    fs::create_dir_all(out)?;
    for (path, x, y, w, h, flip) in jobs {
        let mut sprite = image.crop_imm(x, y, w, h);
        if flip {
            sprite = sprite.fliph();
        }
        sprite.write_to(
            &mut std::io::BufWriter::new(fs::File::create_new(path)?),
            ImageFormat::Png,
        )?;
    }
    Ok(serde_json::json!({"sprites":paths.len()}))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Slice {
    /// Display name supplied by the asset. Never use it directly as a path.
    pub name: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Slice {
    fn bounds(&self) -> Result<(u32, u32)> {
        if self.width > 0
            && self.height > 0
            && let Some(right) = self.x.checked_add(self.width)
            && let Some(top) = self.y.checked_add(self.height)
        {
            return Ok((right, top));
        }
        Err(format!("sprite {:?}: empty or overflowing rectangle", self.name).into())
    }
}

#[derive(Clone, Copy)]
struct Row<'a> {
    depth: usize,
    text: &'a str,
}

fn item(text: &str) -> Option<&str> {
    let tail = text.strip_prefix('-')?;
    (tail.is_empty() || tail.starts_with(' ')).then(|| tail.trim_start())
}

// Search direct children only. Unity serializes the list marker at the
// indentation of its key; outlines and polygons can themselves contain lists.
fn field<'a, 'b>(rows: &'b [Row<'a>], key: &str) -> Option<(&'a str, &'b [Row<'a>])> {
    let depth = rows.first()?.depth;
    for (i, row) in rows.iter().enumerate() {
        if row.depth != depth {
            continue;
        }
        let Some((name, value)) = row.text.split_once(':') else {
            continue;
        };
        if name.trim() != key {
            continue;
        }
        let tail = &rows[i + 1..];
        let end = tail
            .iter()
            .position(|r| r.depth < depth || (r.depth == depth && item(r.text).is_none()))
            .unwrap_or(tail.len());
        return Some((value.trim(), &tail[..end]));
    }
    None
}

fn plain(value: &str) -> &str {
    value
        .split_once(" #")
        .map_or(value, |(head, _)| head)
        .trim()
}

fn display_name(value: &str) -> Result<String> {
    if value.starts_with('"') {
        let end = value
            .rfind('"')
            .filter(|&i| i > 0)
            .ok_or("unterminated sprite name")?;
        return Ok(serde_json::from_str(&value[..=end])?);
    }
    if value.starts_with('\'') {
        let end = value
            .rfind('\'')
            .filter(|&i| i > 0)
            .ok_or("unterminated sprite name")?;
        return Ok(value[1..end].replace("''", "'"));
    }
    Ok(plain(value).to_owned())
}

fn rectangle(name: String, inline: &str, body: &[Row<'_>]) -> Result<Slice> {
    let mut pixels = [None; 4];
    let mut read = |text: &str| -> Result<()> {
        let Some((k, value)) = text.split_once(':') else {
            return Ok(());
        };
        let key = k.trim();
        let Some(i) = ["x", "y", "width", "height"].iter().position(|&s| s == key) else {
            return Ok(());
        };
        let n = plain(value).parse::<f64>().unwrap_or(f64::NAN);
        if pixels[i].is_some() || !(0.0..=u32::MAX as f64).contains(&n) || n.fract() != 0.0 {
            return Err(format!("sprite {name:?}: invalid or duplicate rect.{key}").into());
        }
        pixels[i] = Some(n as u32);
        Ok(())
    };
    if inline.is_empty() || inline.starts_with('#') {
        if let Some(first) = body.first() {
            for row in body.iter().filter(|r| r.depth == first.depth) {
                read(row.text)?;
            }
        }
    } else {
        let parts = plain(inline)
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .ok_or_else(|| format!("sprite {name:?}: expected rect mapping"))?;
        for part in parts.split(',') {
            read(part)?;
        }
    }
    let [Some(x), Some(y), Some(width), Some(height)] = pixels else {
        return Err(format!("sprite {name:?}: rect requires x, y, width and height").into());
    };
    let slice = Slice {
        name,
        x,
        y,
        width,
        height,
    };
    slice.bounds()?;
    Ok(slice)
}

pub(super) fn slices(meta: &str) -> Result<Vec<Slice>> {
    let rows: Vec<_> = meta
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let text = line.trim_start_matches(' ');
            if text.is_empty() || text.starts_with('#') {
                return None;
            }
            Some(Row {
                depth: line.len() - text.len(),
                text: text.trim_end(),
            })
        })
        .collect();
    let Some((_, importer)) = field(&rows, "TextureImporter") else {
        return Ok(vec![]);
    };
    if field(importer, "spriteMode").is_some_and(|(mode, _)| plain(mode) != "2") {
        return Ok(vec![]);
    }
    let Some((_, sheet)) = field(importer, "spriteSheet") else {
        return Ok(vec![]);
    };
    let Some((value, mut list)) = field(sheet, "sprites") else {
        return Ok(vec![]);
    };
    if !value.is_empty() && !value.starts_with('#') {
        return Ok(vec![]);
    }
    let Some(first) = list.first() else {
        return Ok(vec![]);
    };
    let depth = first.depth;
    let mut result = Vec::new();
    while let Some((row, tail)) = list.split_first() {
        let Some(head) = item(row.text) else {
            return Ok(vec![]);
        };
        let len = tail
            .iter()
            .position(|r| r.depth <= depth)
            .unwrap_or(tail.len());
        let mut entry = Vec::with_capacity(1 + len);
        if !head.is_empty() {
            entry.push(Row {
                depth: depth + row.text.len() - head.len(),
                text: head,
            });
        }
        entry.extend_from_slice(&tail[..len]);
        list = &tail[len..];
        let Some((raw, _)) = field(&entry, "name") else {
            return Ok(vec![]);
        };
        let name = display_name(raw)?;
        if name.trim().is_empty() {
            return Ok(vec![]);
        }
        let Some((inline, body)) = field(&entry, "rect") else {
            return Err(format!("sprite {name:?}: missing rect").into());
        };
        result.push(rectangle(name, inline, body)?);
    }
    Ok(result)
}

pub(super) fn crop(data: &[u8], slice: &Slice) -> Result<Vec<u8>> {
    let (right, top) = slice.bounds()?;
    let format = image::guess_format(data)?;
    let (width, height) =
        image::ImageReader::with_format(Cursor::new(data), format).into_dimensions()?;
    if right > width || top > height {
        return Err(format!(
            "sprite {:?}: rectangle exceeds source {width}x{height}",
            slice.name
        )
        .into());
    }
    // Match the asset catalog's decoded pixel budget before allocating the atlas.
    if u64::from(width) * u64::from(height) > 32_000_000 {
        return Err("image too large".into());
    }
    let atlas = image::load_from_memory_with_format(data, format)?;
    let image = atlas.crop_imm(slice.x, height - top, slice.width, slice.height);
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    const LEGACY: &str = r#"fileFormatVersion: 2
TextureImporter:
  spriteMode: 2
  spriteSheet:
    sprites:
    - name: walks_0
      rect:
        serializedVersion: 2
        x: 0
        y: 2
        width: 2
        height: 2
      pivot: {x: .5, y: .5}
    - name: walks_1
      rect:
        serializedVersion: 2
        x: 2
        y: 0
        width: 2
        height: 2
    outline: []
  spritePackingTag:
"#;

    #[test]
    fn unity_indentation_bom_and_crlf() {
        let parts = slices(&format!("\u{feff}{}", LEGACY.replace('\n', "\r\n"))).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[0],
            Slice {
                name: "walks_0".into(),
                x: 0,
                y: 2,
                width: 2,
                height: 2
            }
        );
        assert_eq!(parts[1].name, "walks_1");
    }

    #[test]
    fn scope_names_and_nested_outlines() {
        let meta = r#"TextureImporter:
  internalIDToNameTable:
  - first: 123
    second: ignored
  spriteMode: 2
  spriteSheet:
    serializedVersion: 2
    sprites:
      - serializedVersion: 2
        name: "\uB2EC: #1"
        rect: {serializedVersion: 2, x: 1.0, y: 2, width: 3, height: 4}
        outline:
        - - {x: 30, y: 40}
          - {x: 50, y: 60}
      - name: 'pilot''s #2'
        rect: {x: 4, y: 0, width: 2, height: 1}
    nameFileIdTable:
      name: tail
"#;
        let result = slices(meta).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].name, "달: #1");
        assert_eq!(result[0].x, 1);
        assert_eq!(result[1].name, "pilot's #2");
    }

    #[test]
    fn no_automatic_guess_without_sheet_metadata() {
        for text in [
            "",
            "TextureImporter:\n  spriteSheet:\n    sprites: []",
            &LEGACY.replace("spriteMode: 2", "spriteMode: 1"),
            &LEGACY.replace("TextureImporter", "OtherImporter"),
        ] {
            assert!(slices(text).unwrap().is_empty());
        }
    }

    #[test]
    fn invalid_pixel_bounds_are_not_rounded_or_clamped() {
        for value in ["-1", "1.5", "NaN", "4294967295", "0\n        x: 1"] {
            assert!(slices(&LEGACY.replace("x: 0", &format!("x: {value}"))).is_err());
        }
        assert!(slices(&LEGACY.replace("width: 2", "width: 0")).is_err());
        assert!(slices(&LEGACY.replace("height: 2", "")).is_err());
    }

    #[test]
    fn png_preserves_pixels_and_bottom_origin() {
        let atlas =
            image::RgbaImage::from_fn(4, 4, |x, y| image::Rgba([x as u8, y as u8, 75, 120]));
        let mut bytes = Cursor::new(Vec::new());
        atlas.write_to(&mut bytes, ImageFormat::Png).unwrap();
        let parts = slices(LEGACY).unwrap();
        for (i, (x, y)) in [(0, 0), (2, 2)].into_iter().enumerate() {
            let output = crop(bytes.get_ref(), &parts[i]).unwrap();
            assert_eq!(image::guess_format(&output).unwrap(), ImageFormat::Png);
            let rgba = image::load_from_memory(&output).unwrap().into_rgba8();
            assert_eq!(rgba.dimensions(), (2, 2));
            assert_eq!(rgba.get_pixel(0, 0), atlas.get_pixel(x, y));
            assert_eq!(rgba.get_pixel(1, 1), atlas.get_pixel(x + 1, y + 1));
        }
        let mut invalid = parts[0].clone();
        invalid.y = 3;
        assert!(crop(bytes.get_ref(), &invalid).is_err());
        invalid.x = u32::MAX;
        assert!(crop(bytes.get_ref(), &invalid).is_err());
    }
}
