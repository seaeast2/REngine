//! Self-contained GLB 2.0 assets. Import never resolves a URI from user data.
use super::{Bone, Clip, Key, Point, Rig, in_range, interpolate, rotation};
use bevy::math::{EulerRot, Quat, Vec3};
use gltf::{
    Gltf,
    accessor::{DataType, Dimensions},
    animation::{Interpolation, Property, util::ReadOutputs},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};

struct Scene {
    file: Gltf,
    parents: Vec<Option<usize>>,
    order: Vec<usize>,
}

fn parse(bytes: &[u8]) -> Result<Scene, String> {
    if bytes.len() < 20
        || !bytes.starts_with(b"glTF\x02\0\0\0")
        || u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize != bytes.len()
        || !bytes.len().is_multiple_of(4)
    {
        return Err("expected GLB 2.0 with matching file size".into());
    }
    // gltf-json 1.4's mesh validation hook dereferences POSITION before
    // returning index errors. Check references first, then run full validation.
    let raw =
        Gltf::from_slice_without_validation(bytes).map_err(|e| format!("invalid GLB: {e}"))?;
    let doc = raw.document.into_json();
    if doc
        .meshes
        .iter()
        .flat_map(|m| &m.primitives)
        .flat_map(|p| p.attributes.values())
        .any(|idx| idx.value() >= doc.accessors.len())
    {
        return Err("GLB primitive references missing accessor".into());
    }
    let file = Gltf {
        document: gltf::Document::from_json(doc).map_err(|e| format!("invalid GLB: {e}"))?,
        blob: raw.blob,
    };
    if file.as_json().asset.version != "2.0"
        || file.buffers().len() > 1
        || file.buffers().any(|b| {
            !matches!(b.source(), gltf::buffer::Source::Bin)
                || file
                    .blob
                    .as_ref()
                    .is_none_or(|bin| bin.len() < b.length() || bin.len() - b.length() > 3)
        })
        || file
            .as_json()
            .images
            .iter()
            .any(|img| img.uri.is_some() || img.buffer_view.is_none() || img.mime_type.is_none())
    {
        return Err("expected GLB with embedded buffer and images".into());
    }
    for view in file.views() {
        if view.length() == 0
            || view
                .offset()
                .checked_add(view.length())
                .is_none_or(|end| end > view.buffer().length())
        {
            return Err(format!("GLB buffer view {} is out of bounds", view.index()));
        }
    }
    for a in file.accessors() {
        let view = a.view().ok_or("GLB accessor missing buffer view")?;
        let stride = view.stride().unwrap_or(a.size());
        if a.sparse().is_some()
            || a.count() == 0
            || stride < a.size()
            || (a.count() - 1)
                .checked_mul(stride)
                .and_then(|v| v.checked_add(a.size()))
                .and_then(|v| v.checked_add(a.offset()))
                .is_none_or(|end| end > view.length())
        {
            return Err(format!(
                "GLB accessor {} out of bounds or sparse",
                a.index()
            ));
        }
    }
    // gltf-json 1.4 checks channel sampler indices but skips channel targets.
    for animation in &file.as_json().animations {
        for channel in &animation.channels {
            if channel.target.node.value() >= file.nodes().len()
                || matches!(
                    channel.target.path,
                    gltf::json::validation::Checked::Invalid
                )
            {
                return Err("GLB invalid animation target".into());
            }
        }
    }
    let nodes: Vec<_> = file.nodes().collect();
    let mut parents = vec![None; nodes.len()];
    for node in &nodes {
        for child in node.children() {
            if parents[child.index()].replace(node.index()).is_some() {
                return Err(format!("GLB node {} has multiple parents", child.index()));
            }
        }
    }
    let mut order: Vec<_> = (0..nodes.len()).filter(|&i| parents[i].is_none()).collect();
    let mut current = 0;
    while current < order.len() {
        order.extend(nodes[order[current]].children().map(|node| node.index()));
        current += 1;
    }
    if order.len() != nodes.len() {
        return Err("GLB node cycle".into());
    }
    for skin in file.skins() {
        let unique = skin.joints().map(|n| n.index()).collect::<HashSet<_>>();
        if unique.is_empty() || unique.len() != skin.joints().len() {
            return Err(format!("GLB skin {}: expected unique joints", skin.index()));
        }
    }
    Ok(Scene {
        file,
        parents,
        order,
    })
}

pub fn inspect_glb(bytes: &[u8]) -> Result<Value, String> {
    let Scene { file, parents, .. } = parse(bytes)?;
    let scenes = file.scenes().map(|s|json!({
        "index":s.index(),"name":s.name(),"roots":s.nodes().map(|n|n.index()).collect::<Vec<_>>()
    })).collect::<Vec<_>>();
    let nodes = file
        .nodes()
        .map(|n| {
            json!({
                "index":n.index(),"name":n.name(),"parent":parents[n.index()],
                "children":n.children().map(|c|c.index()).collect::<Vec<_>>(),
                "mesh":n.mesh().map(|m|m.index()),"skin":n.skin().map(|s|s.index()),
                "local_matrix":n.transform().matrix()
            })
        })
        .collect::<Vec<_>>();
    let meshes = file.meshes().map(|m|json!({
        "index":m.index(),"name":m.name(),
        "primitives":m.primitives().map(|p|{
            let pos=p.get(&gltf::Semantic::Positions);
            json!({"vertices":pos.as_ref().map(|a|a.count()),"min":pos.as_ref().and_then(|a|a.min()),
                "max":pos.and_then(|a|a.max()),"material":p.material().index(),
                "mode":format!("{:?}",p.mode())})
        }).collect::<Vec<_>>()
    })).collect::<Vec<_>>();
    let skins = file
        .skins()
        .map(|s| {
            json!({
                "index":s.index(),"name":s.name(),"skeleton":s.skeleton().map(|n|n.index()),
                "joints":s.joints().map(|j|j.index()).collect::<Vec<_>>()
            })
        })
        .collect::<Vec<_>>();
    let animations = file.animations().map(|a|json!({
        "index":a.index(),"name":a.name(),
        "channels":a.channels().map(|c|json!({
            "node":c.target().node().index(),"property":format!("{:?}",c.target().property()),
            "interpolation":format!("{:?}",c.sampler().interpolation()),
            "keys":c.sampler().input().count(), "max_time":c.sampler().input().max()
        })).collect::<Vec<_>>()
    })).collect::<Vec<_>>();
    let materials = file
        .materials()
        .map(|m| json!({"index":m.index(),"name":m.name()}))
        .collect::<Vec<_>>();
    Ok(
        json!({"format":"glb","default_scene":file.default_scene().map(|s|s.index()),
        "scenes":scenes,"nodes":nodes,"meshes":meshes,"skins":skins,
        "animations":animations,"materials":materials,"textures":file.textures().len()}),
    )
}

fn degrees(q: Quat) -> Point {
    let (x, y, z) = q.to_euler(EulerRot::XYZ);
    [x, y, z].map(f32::to_degrees)
}
fn norm(q: [f32; 4]) -> Result<Quat, String> {
    let q = Quat::from_array(q);
    if !q.is_finite() || (q.length() - 1.).abs() > 0.005 {
        return Err("invalid GLB rotation".into());
    }
    Ok(q.normalize())
}

#[derive(Default)]
struct Channels {
    movement: Vec<Key>,
    rotation: Vec<Key>,
    hold: Option<bool>,
}

impl Channels {
    fn read(
        &mut self,
        file: &Gltf,
        channel: gltf::animation::Channel<'_>,
        bone: &Bone,
    ) -> Result<(), String> {
        let sampler = channel.sampler();
        let hold = match sampler.interpolation() {
            Interpolation::Step => true,
            Interpolation::Linear => false,
            _ => return Err("cubic spline requires baking to linear samples".into()),
        };
        if self.hold.replace(hold).is_some_and(|old| old != hold) {
            return Err(format!(
                "{} uses mixed step and linear interpolation",
                bone.id
            ));
        }
        let prop = channel.target().property();
        let (keys, dimensions) = match prop {
            Property::Translation => (&mut self.movement, Dimensions::Vec3),
            Property::Rotation => (&mut self.rotation, Dimensions::Vec4),
            _ => return Err("extract_rig supports translation and rotation tracks".into()),
        };
        let input = sampler.input();
        let output = sampler.output();
        if !keys.is_empty()
            || input.count() != output.count()
            || input.data_type() != DataType::F32
            || input.dimensions() != Dimensions::Scalar
            || output.data_type() != DataType::F32
            || output.dimensions() != dimensions
        {
            return Err(format!(
                "{} needs one float channel per property with matching key counts",
                bone.id
            ));
        }
        let reader = channel.reader(|_| file.blob.as_deref());
        for time in reader.read_inputs().ok_or("missing GLB animation input")? {
            let tick = (time * 60.).round() as u32;
            if !(0.0..=86400.).contains(&time) || keys.last().is_some_and(|k| tick <= k.tick) {
                return Err(format!("{} invalid time or duplicate 60 Hz key", bone.id));
            }
            keys.push(Key {
                tick,
                hold,
                ..Default::default()
            });
        }
        match reader
            .read_outputs()
            .ok_or("missing GLB animation output")?
        {
            ReadOutputs::Translations(values) => {
                for (key, point) in keys.iter_mut().zip(values) {
                    key.offset = (Vec3::from(point) - Vec3::from(bone.offset)).to_array();
                    if !in_range(key.offset) {
                        return Err("invalid GLB translation".into());
                    }
                }
            }
            ReadOutputs::Rotations(values) => {
                let inverse = rotation(bone.rot).inverse();
                for (key, q) in keys.iter_mut().zip(values.into_f32()) {
                    key.rot = degrees(inverse * norm(q)?);
                }
            }
            _ => return Err("unsupported GLB property".into()),
        }
        Ok(())
    }

    fn merge(self) -> Vec<Key> {
        if self.rotation.is_empty() {
            return self.movement;
        }
        if self.movement.is_empty() {
            return self.rotation;
        }
        let ticks = self
            .movement
            .iter()
            .chain(&self.rotation)
            .map(|k| k.tick)
            .collect::<BTreeSet<_>>();
        ticks
            .into_iter()
            .map(|tick| Key {
                tick,
                hold: self.hold.unwrap_or(false),
                rot: degrees(interpolate(&self.rotation, tick).rot),
                offset: interpolate(&self.movement, tick).pos.to_array(),
            })
            .collect()
    }
}

/// Extract one skin and its ancestors as editable rigid controls, preserving rest transforms.
/// The original mesh and its vertex weights remain in the GLB.
pub fn extract_rig(bytes: &[u8], skin: usize, id: &str) -> Result<Rig, String> {
    let Scene {
        file,
        parents,
        order,
    } = parse(bytes)?;
    let skin = file.skins().nth(skin).ok_or("missing GLB skin index")?;
    let mut included = HashSet::new();
    for joint in skin.joints() {
        let mut i = Some(joint.index());
        while let Some(index) = i {
            if !included.insert(index) {
                break;
            }
            i = parents[index];
        }
    }
    if id.trim().is_empty() || included.len() > 512 {
        return Err("expected rig ID and at most 512 bones".into());
    }
    let nodes = file.nodes().collect::<Vec<_>>();
    let mut rig = Rig {
        id: id.into(),
        ..Default::default()
    };
    let mut bone_index: BTreeMap<usize, usize> = BTreeMap::new();
    for index in order.into_iter().filter(|i| included.contains(i)) {
        let node = &nodes[index];
        let (offset, rot, scale) = node.transform().decomposed();
        if !in_range(offset) || !Vec3::from(scale).abs_diff_eq(Vec3::ONE, 0.0001) {
            return Err(format!(
                "node {index} requires finite translation and baked unit scale"
            ));
        }
        let name = node.name().unwrap_or("joint");
        let parent = parents[index]
            .map(|i| rig.bones[bone_index[&i]].id.clone())
            .unwrap_or_default();
        bone_index.insert(index, rig.bones.len());
        rig.bones.push(Bone {
            id: format!("{index}_{name}"),
            source_node: Some(index),
            parent,
            offset,
            rot: degrees(norm(rot)?),
            size: [0.055; 3],
            color: "#74E5CF".into(),
            ..Default::default()
        });
    }
    let mut budget = 250_000usize;
    for anim in file.animations() {
        let mut channels: BTreeMap<String, Channels> = BTreeMap::new();
        for channel in anim.channels() {
            let Some(&i) = bone_index.get(&channel.target().node().index()) else {
                continue;
            };
            let bone = &rig.bones[i];
            budget = budget
                .checked_sub(channel.sampler().input().count())
                .ok_or("GLB exceeds 250000 animation keys")?;
            channels
                .entry(bone.id.clone())
                .or_default()
                .read(&file, channel, bone)?;
        }
        if channels.is_empty() {
            continue;
        }
        let tracks: BTreeMap<_, _> = channels
            .into_iter()
            .map(|(id, c)| (id, c.merge()))
            .collect();
        let duration = tracks
            .values()
            .filter_map(|v| v.last().map(|k| k.tick))
            .max()
            .unwrap_or(0)
            .max(1);
        rig.clips.push(Clip {
            id: format!("{}_{}", anim.index(), anim.name().unwrap_or("clip")),
            duration,
            looping: false,
            tracks,
        });
    }
    Ok(rig)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glb(doc: Value) -> Vec<u8> {
        let bytes = serde_json::to_vec(&doc).unwrap();
        let floats = [0_f32, 1., 0., 1., 0., 0., 3., 0.];
        let data = floats
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        gltf::binary::Glb {
            header: gltf::binary::Header {
                magic: *b"glTF",
                version: 2,
                length: 0,
            },
            json: bytes.into(),
            bin: Some(data.into()),
        }
        .to_vec()
        .unwrap()
    }

    fn asset() -> Value {
        json!({
            "asset":{"version":"2.0"},
            "nodes":[{"name":"arm","translation":[0,1,0]},{"name":"body","children":[0]}],
            "skins":[{"name":"suit","joints":[0]}],
            "buffers":[{"byteLength":32}],
            "bufferViews":[{"buffer":0,"byteLength":8},{"buffer":0,"byteOffset":8,"byteLength":24}],
            "accessors":[
                {"bufferView":0,"componentType":5126,"type":"SCALAR","count":2,"min":[0],"max":[1]},
                {"bufferView":1,"componentType":5126,"type":"VEC3","count":2}
            ],
            "animations":[{"name":"raise",
                "channels":[{"target":{"node":0,"path":"translation"},"sampler":0}],
                "samplers":[{"input":0,"output":1,"interpolation":"LINEAR"}]
            }]
        })
    }

    #[test]
    fn extracts_joint_ancestors_and_clip_relative_to_rest() {
        let bytes = glb(asset());
        let metadata = inspect_glb(&bytes).unwrap();
        assert_eq!(metadata["nodes"][0]["parent"], 1);
        assert_eq!(metadata["nodes"][1]["children"], json!([0]));
        assert_eq!(metadata["skins"][0]["joints"], json!([0]));
        let rig = extract_rig(&bytes, 0, "imported").unwrap();
        assert_eq!(rig.bones[1].parent, "1_body");
        assert_eq!(rig.clips[0].duration, 60);
        let skel = super::super::Skeleton::pose(&rig, "0_raise", 30);
        assert_eq!(skel.model[1].pos.y, 2.);
        let actor = crate::model::Actor {
            rig: "imported".into(),
            clip: "0_raise".into(),
            ..Default::default()
        };
        let game = crate::model::Game {
            rigs: vec![rig],
            ..Default::default()
        };
        let pose = super::super::skin_pose(&game, &actor, 30);
        assert_eq!(pose[&0].0, [0., 2., 0.]);
    }

    #[test]
    fn rejects_external_files_bad_bounds_and_cycles() {
        let mut doc = asset();
        doc["buffers"][0]["uri"] = json!("../data.bin");
        assert!(inspect_glb(&glb(doc)).is_err());
        let mut doc = asset();
        doc["nodes"][0]["children"] = json!([1]);
        assert!(inspect_glb(&glb(doc)).is_err());
        let mut doc = asset();
        doc["accessors"][1]["count"] = json!(5);
        assert!(inspect_glb(&glb(doc)).is_err());
        let mut doc = asset();
        doc["animations"][0]["channels"][0]["target"]["node"] = json!(55);
        assert!(inspect_glb(&glb(doc)).is_err());
        let mut doc = asset();
        doc["images"] = json!([{"bufferView":0}]);
        assert!(inspect_glb(&glb(doc)).is_err());
        let mut doc = asset();
        doc["meshes"] = json!([{"primitives":[{"attributes":{"POSITION":77}}]}]);
        assert!(inspect_glb(&glb(doc)).is_err());
        let mut bytes = glb(asset());
        bytes.truncate(12);
        assert!(inspect_glb(&bytes).is_err());
    }
}
