//! A narrow reader for Unity text assets. GameObject fileIDs are local links
//! inside this prefab. Only external mesh, material and texture GUIDs escape it.
use std::collections::BTreeMap;

fn lines(text: &str) -> Vec<&str> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim_end)
        .filter(|line| {
            !line.is_empty() && !line.starts_with('%') && !line.trim_start().starts_with('#')
        })
        .collect()
}

fn depth(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

// Restrict lookups to direct children and reject duplicate fields. Unity's
// sequence markers may have the same indentation as the key introducing them.
fn field<'a, 'b>(body: &'b [&'a str], key: &str) -> Option<(&'a str, &'b [&'a str])> {
    let indent = depth(body.first()?);
    let mut found = body.iter().enumerate().filter_map(|(i, line)| {
        let (name, value) = line.trim_start().split_once(':')?;
        (depth(line) == indent && name == key).then_some((i, value.trim()))
    });
    let (i, value) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let tail = &body[i + 1..];
    let end = tail
        .iter()
        .position(|line| {
            let d = depth(line);
            d < indent || (d == indent && !line.trim_start().starts_with("- "))
        })
        .unwrap_or(tail.len());
    Some((value, &tail[..end]))
}

fn reference(text: &str) -> Option<(i64, Option<String>)> {
    let body = text.trim().strip_prefix('{')?.strip_suffix('}')?;
    if body.contains(['{', '}']) {
        return None;
    }
    let (mut id, mut guid) = (None, None);
    for item in body.split(',') {
        let (k, v) = item.split_once(':')?;
        let value = v.trim();
        match k.trim() {
            "fileID" if id.is_none() => id = Some(value.parse::<i64>().ok()?),
            "guid"
                if guid.is_none()
                    && value.len() == 32
                    && value.bytes().all(|c| c.is_ascii_hexdigit())
                    && !value.bytes().all(|c| c == b'0') =>
            {
                guid = Some(value.to_ascii_lowercase())
            }
            "type" if matches!(value, "2" | "3") => {}
            _ => return None,
        }
    }
    Some((id.filter(|&i| i != 0)?, guid))
}

fn one_material(body: &[&str]) -> Option<String> {
    let (inline, children) = field(body, "m_Materials")?;
    let value = match children {
        [line] if inline.is_empty() => line.trim_start().strip_prefix("- ")?,
        [] => inline.strip_prefix('[')?.strip_suffix(']')?,
        _ => return None,
    };
    reference(value)?.1
}

#[derive(Default)]
struct Object {
    meshes: Vec<Option<String>>,
    materials: Vec<Option<String>>,
}

/// Multiple objects are independent. A shared model GUID with incompatible
/// material assignments cannot be safely reduced to one texture.
pub(super) fn models(text: &str) -> Vec<(String, String)> {
    let rows = lines(text);
    let mut objects = BTreeMap::<i64, Object>::new();
    for doc in rows.split(|line| line.starts_with("---")) {
        let Some((&kind, body)) = doc.split_first() else {
            continue;
        };
        if !matches!(
            kind,
            "MeshFilter:" | "MeshRenderer:" | "SkinnedMeshRenderer:"
        ) {
            continue;
        }
        let Some((id, None)) = field(body, "m_GameObject").and_then(|(v, _)| reference(v)) else {
            continue;
        };
        let object = objects.entry(id).or_default();
        if kind != "MeshRenderer:" {
            object
                .meshes
                .push(field(body, "m_Mesh").and_then(|(v, _)| reference(v)?.1));
        }
        if kind != "MeshFilter:" {
            object.materials.push(one_material(body));
        }
    }
    let mut links = BTreeMap::<String, Option<String>>::new();
    for obj in objects.into_values() {
        let material = match (&obj.meshes[..], &obj.materials[..]) {
            ([Some(_)], [Some(material)]) => Some(material.clone()),
            _ => None,
        };
        for mesh in obj.meshes.into_iter().flatten() {
            links
                .entry(mesh)
                .and_modify(|prev| {
                    if *prev != material {
                        *prev = None
                    }
                })
                .or_insert_with(|| material.clone());
        }
    }
    links
        .into_iter()
        .filter_map(|(mesh, material)| Some((mesh, material?)))
        .collect()
}

/// Only the color texture under m_SavedProperties.m_TexEnvs is meaningful.
/// Multiple populated base slots must agree. Normal, mask and emission maps
/// are never selected as substitutes.
pub(super) fn texture(text: &str) -> Option<String> {
    let rows = lines(text);
    let mut materials = rows
        .split(|line| line.starts_with("---"))
        .filter_map(|doc| doc.strip_prefix(&["Material:"]));
    let body = materials.next()?;
    if materials.next().is_some() {
        return None;
    }
    let (_, properties) = field(body, "m_SavedProperties")?;
    let (_, slots) = field(properties, "m_TexEnvs")?;
    let indent = depth(slots.first()?);
    let mut selected = None;
    for (i, line) in slots.iter().enumerate() {
        if depth(line) != indent
            || !matches!(
                line.trim_start(),
                "- _MainTex:"
                    | "- _BaseMap:"
                    | "- _BaseColorMap:"
                    | "- _AlbedoMap:"
                    | "- _Albedo:"
                    | "- _DiffuseMap:"
            )
        {
            continue;
        }
        let tail = &slots[i + 1..];
        let end = tail
            .iter()
            .position(|line| depth(line) <= indent)
            .unwrap_or(tail.len());
        let Some((_, Some(guid))) =
            field(&tail[..end], "m_Texture").and_then(|(v, _)| reference(v))
        else {
            continue;
        };
        if selected.as_ref().is_some_and(|id| id != &guid) {
            return None;
        }
        selected = Some(guid);
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    const MESH: &str = "AABCDEF0123456789ABCDEF012345678";
    const MAT: &str = "BBBCDEF0123456789ABCDEF012345678";
    const ALT: &str = "CCCCDEF0123456789ABCDEF012345678";
    const OTHER: &str = "DDDCDEF0123456789ABCDEF012345678";

    fn mesh(object: i64, guid: &str) -> String {
        format!(
            "--- !u!33 &123\nMeshFilter:\n  m_GameObject: {{fileID: {object}}}\n  m_Mesh: {{fileID: -12, guid: {guid}, type: 3}}\n"
        )
    }
    fn renderer(object: i64, guid: &str) -> String {
        format!(
            "--- !u!23 &456\nMeshRenderer:\n  m_GameObject: {{fileID: {object}}}\n  m_Materials:\n  - {{fileID: 2100000, guid: {guid}, type: 2}}\n  m_CastShadows: 1\n"
        )
    }
    fn material(base: &str) -> String {
        format!(
            "--- !u!21 &2100000\nMaterial:\n  m_SavedProperties:\n    serializedVersion: 3\n    m_TexEnvs:\n    - _BumpMap:\n        m_Texture: {{fileID: 2800000, guid: {OTHER}, type: 3}}\n    - {base}:\n        m_Texture: {{fileID: 2800000, guid: {MAT}, type: 3}}\n        m_Scale: {{x: 1, y: 1}}\n    m_Floats: []\n"
        )
    }

    #[test]
    fn joins_by_game_object_not_document_order() {
        let prefab = format!(
            "\u{feff}%YAML 1.1\n{}{}{}{}",
            renderer(4, MAT),
            mesh(-2, ALT),
            mesh(4, MESH),
            renderer(-2, OTHER)
        );
        assert_eq!(
            models(&prefab.replace('\n', "\r\n")),
            vec![
                (MESH.to_ascii_lowercase(), MAT.to_ascii_lowercase()),
                (ALT.to_ascii_lowercase(), OTHER.to_ascii_lowercase()),
            ]
        );
        assert!(models(&(mesh(1, MESH) + &renderer(2, MAT))).is_empty());
    }

    #[test]
    fn rejects_ambiguous_renderers_and_shared_model_overrides() {
        let first = mesh(1, MESH) + &renderer(1, MAT);
        let multi = first.replace(
            "  m_CastShadows:",
            &format!("  - {{fileID: 2100000, guid: {ALT}, type: 2}}\n  m_CastShadows:"),
        );
        assert!(models(&multi).is_empty());
        assert!(models(&(first.clone() + &renderer(1, MAT))).is_empty());
        assert!(models(&(first + &mesh(2, MESH) + &renderer(2, ALT))).is_empty());
    }

    #[test]
    fn skinned_mesh_and_invalid_references() {
        let prefab = format!(
            "SkinnedMeshRenderer:\n  m_GameObject: {{fileID: 2}}\n  m_Mesh: {{fileID: 4300000, guid: {MESH}, type: 3}}\n  m_Materials: [{{fileID: 2100000, guid: {MAT}, type: 2}}]\n"
        );
        assert_eq!(
            models(&prefab),
            vec![(MESH.to_ascii_lowercase(), MAT.to_ascii_lowercase())]
        );
        assert!(models(&prefab.replace(MESH, "invalid")).is_empty());
        assert!(models(&prefab.replace("4300000", "0")).is_empty());
        assert!(models(&prefab.replace(MAT, &"0".repeat(32))).is_empty());
    }

    #[test]
    fn base_slots_are_scoped_to_a_single_material() {
        for slot in ["_MainTex", "_BaseMap", "_BaseColorMap"] {
            assert_eq!(texture(&material(slot)), Some(MAT.to_ascii_lowercase()));
        }
        assert!(texture(&material("_EmissionMap")).is_none());
        assert!(texture(&(material("_MainTex") + &material("_BaseMap"))).is_none());
        let conflicting=material("_MainTex").replace("    m_Floats:",&format!("    - _BaseMap:\n        m_Texture: {{fileID: 2800000, guid: {ALT}, type: 3}}\n    m_Floats:"));
        assert!(texture(&conflicting).is_none());
    }
}
