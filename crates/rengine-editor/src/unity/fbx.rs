//! Bake FBX instances at their authored rest transforms. Rig weights, clips,
//! blend shapes, shaders and FBX texture references do not enter this static GLB.
use crate::Result;
use bevy::math::Vec3;
use serde_json::{Value, json};
use std::io::Cursor;

const MIB: usize = 1024 * 1024;
const MAX_TRIANGLES: usize = 500_000;
const STRIDE: usize = 36; // 3f position, 3f normal, 2f UV, 4 normalized color bytes

fn atlas(bytes: &[u8], mime: &str) -> Result<()> {
    if bytes.len() > 32 * MIB {
        return Err("FBX atlas exceeds 32 MiB".into());
    }
    let format = match mime {
        "image/png" => image::ImageFormat::Png,
        "image/jpeg" => image::ImageFormat::Jpeg,
        _ => return Err("expected a PNG or JPEG atlas".into()),
    };
    if image::guess_format(bytes)? != format {
        return Err("atlas MIME mismatch".into());
    }
    let (w, h) = image::ImageReader::with_format(Cursor::new(bytes), format).into_dimensions()?;
    if u64::from(w) * u64::from(h) > 32_000_000 || w.max(h) > 16_384 {
        return Err("atlas exceeds texture dimensions".into());
    }
    // Don't package a truncated image that only passed header inspection.
    image::load_from_memory_with_format(bytes, format)?;
    Ok(())
}

fn rgb(v: ufbx::Vec4) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32)
}
fn xyz(v: ufbx::Vec3) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32)
}

fn base_color(node: &ufbx::Node, mesh: &ufbx::Mesh, face: usize) -> Vec3 {
    let slot = mesh.face_material.get(face).copied().unwrap_or(0) as usize;
    let Some(material) = node
        .materials
        .get(slot)
        .or_else(|| mesh.materials.get(slot))
    else {
        return Vec3::ONE;
    };
    for map in [&material.pbr.base_color, &material.fbx.diffuse_color] {
        if map.has_value {
            return rgb(map.value_vec4);
        }
    }
    Vec3::ONE
}

struct Batch {
    data: Vec<u8>,
    lo: Vec3,
    hi: Vec3,
}

impl Batch {
    fn new() -> Self {
        Self {
            data: vec![],
            lo: Vec3::splat(f32::INFINITY),
            hi: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    fn vertex(&mut self, pos: Vec3, normal: Vec3, uv: [f32; 2], color: Vec3) -> Result<()> {
        if !pos.is_finite()
            || !normal.is_finite()
            || !color.is_finite()
            || !uv.into_iter().all(f32::is_finite)
        {
            return Err("non-finite FBX vertex attribute".into());
        }
        self.lo = self.lo.min(pos);
        self.hi = self.hi.max(pos);
        for value in pos
            .to_array()
            .into_iter()
            .chain(normal.to_array())
            .chain(uv)
        {
            self.data.extend_from_slice(&value.to_le_bytes());
        }
        self.data.extend(
            color
                .to_array()
                .map(|v| (v.clamp(0., 1.) * 255.).round() as u8),
        );
        self.data.push(255);
        Ok(())
    }

    fn mesh(&mut self, node: &ufbx::Node, mesh: &ufbx::Mesh, textured: bool) -> Result<()> {
        let transform = &node.geometry_to_world;
        let normal_matrix = ufbx::matrix_for_normals(transform);
        let mirrored = ufbx::matrix_determinant(transform) < 0.;
        let mut indices = Vec::new();
        for (face_id, &face) in mesh.faces.iter().enumerate() {
            if face.num_indices < 3 || mesh.face_hole.get(face_id) == Some(&true) {
                continue;
            }
            if face.num_indices > 4096 {
                return Err("FBX polygon exceeds 4096 corners".into());
            }
            indices.resize((face.num_indices as usize - 2) * 3, 0);
            let triangles = ufbx::triangulate_face(&mut indices, mesh, face) as usize;
            // An explicitly chosen palette replaces Unity shader inputs. Without
            // it preserve per-face diffuse material and per-corner vertex colors.
            let base = if textured {
                Vec3::ONE
            } else {
                base_color(node, mesh, face_id)
            };
            for tri in indices[..triangles * 3].as_chunks::<3>().0 {
                let mut corners = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                if mirrored {
                    corners.swap(1, 2);
                }
                let [a, b, c] = corners
                    .map(|i| xyz(ufbx::transform_position(transform, mesh.vertex_position[i])));
                if !a.is_finite() || !b.is_finite() || !c.is_finite() {
                    return Err("non-finite FBX position".into());
                }
                let Some(flat) = (b - a).cross(c - a).try_normalize() else {
                    continue;
                };
                for (i, pos) in corners.into_iter().zip([a, b, c]) {
                    let normal = if mesh.vertex_normal.exists {
                        xyz(ufbx::transform_direction(
                            &normal_matrix,
                            mesh.vertex_normal[i],
                        ))
                        .try_normalize()
                        .unwrap_or(flat)
                    } else {
                        flat
                    };
                    let uv = if mesh.vertex_uv.exists {
                        let uv = mesh.vertex_uv[i];
                        [uv.x as f32, 1. - uv.y as f32]
                    } else {
                        [0.; 2]
                    };
                    let color = if !textured && mesh.vertex_color.exists {
                        base * rgb(mesh.vertex_color[i])
                    } else {
                        base
                    };
                    self.vertex(pos, normal, uv, color)?;
                }
            }
        }
        Ok(())
    }
}

fn bake(data: &[u8], textured: bool) -> Result<[Batch; 2]> {
    if data.is_empty() || data.len() > 128 * MIB {
        return Err("expected nonempty FBX up to 128 MiB".into());
    }
    let allocator = || ufbx::AllocatorOpts {
        memory_limit: 256 * MIB,
        ..Default::default()
    };
    let scene = ufbx::load_memory(
        data,
        ufbx::LoadOpts {
            file_format: ufbx::FileFormat::Fbx,
            load_external_files: false,
            ignore_embedded: true,
            ignore_animation: true,
            skip_skin_vertices: true,
            skip_mesh_parts: true,
            index_error_handling: ufbx::IndexErrorHandling::AbortLoading,
            node_depth_limit: 128,
            temp_allocator: allocator(),
            result_allocator: allocator(),
            target_axes: ufbx::axes_right_handed_y_up(),
            target_unit_meters: 1.,
            generate_missing_normals: true,
            ..Default::default()
        },
    )
    .map_err(|e| format!("FBX load failed: {:?}", e.type_))?;
    let mut batches = [Batch::new(), Batch::new()];
    let mut remaining = MAX_TRIANGLES;
    let mut faces = 1_000_000usize;
    for node in &scene.nodes {
        let Some(mesh) = node.mesh.as_ref() else {
            continue;
        };
        if !node.visible || mesh.num_triangles == 0 {
            continue;
        }
        // Repeated instances count separately because their transforms are baked.
        remaining = remaining
            .checked_sub(mesh.num_triangles)
            .ok_or("FBX exceeds 500000 triangles")?;
        faces = faces
            .checked_sub(mesh.num_faces)
            .ok_or("FBX exceeds 1000000 faces")?;
        let use_atlas = textured && mesh.vertex_uv.exists;
        batches[usize::from(use_atlas)].mesh(node, mesh, use_atlas)?;
    }
    if batches.iter().all(|b| b.data.is_empty()) {
        return Err("FBX has no visible, nondegenerate triangles".into());
    }
    if textured && batches[1].data.is_empty() {
        return Err("FBX has no UVs for selected atlas".into());
    }
    Ok(batches)
}

/// Single-file output. The only texture bytes accepted are explicitly supplied
/// by the caller. No external or embedded FBX resources are resolved.
pub(super) fn convert(data: &[u8], texture: Option<(&[u8], &str)>, pivot: &str) -> Result<Vec<u8>> {
    if let Some((bytes, mime)) = texture {
        atlas(bytes, mime)?;
    }
    let batches = bake(data, texture.is_some())?;
    // Some asset packs export every object at its position in a shared layout.
    // Use a single root correction for all primitives so the relative transforms survive.
    let lo = batches[0].lo.min(batches[1].lo);
    let hi = batches[0].hi.max(batches[1].hi);
    let center = (lo + hi) * 0.5;
    let (anchor, scale) = match pivot {
        "fit" => (center, 1.0 / (hi - lo).max_element()),
        "center" => (center, 1.0),
        "ground" => (Vec3::new(center.x, lo.y, center.z), 1.0),
        "source" => (Vec3::ZERO, 1.0),
        _ => return Err("invalid FBX pivot".into()),
    };
    let translation = -anchor * scale;
    if !translation.is_finite() || !scale.is_finite() || scale <= 0. {
        return Err("invalid FBX scene bounds".into());
    }
    let mut bin = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut materials = Vec::new();
    let mut primitives = Vec::new();
    for (mode, batch) in batches.into_iter().enumerate() {
        if batch.data.is_empty() {
            continue;
        }
        let view = views.len();
        let count = batch.data.len() / STRIDE;
        views.push(json!({"buffer":0,"target":34962,"byteOffset":bin.len(),"byteLength":batch.data.len(),"byteStride":STRIDE}));
        bin.extend_from_slice(&batch.data);
        let start = accessors.len();
        accessors.push(
            json!({"bufferView":view,"componentType":5126,"type":"VEC3","count":count,
            "min":batch.lo.to_array(),"max":batch.hi.to_array()}),
        );
        accessors.push(json!({"bufferView":view,"byteOffset":12,"componentType":5126,"type":"VEC3","count":count}));
        accessors.push(json!({"bufferView":view,"byteOffset":24,"componentType":5126,"type":"VEC2","count":count}));
        accessors.push(json!({"bufferView":view,"byteOffset":32,"componentType":5121,"normalized":true,"type":"VEC4","count":count}));
        let mut pbr = json!({"metallicFactor":0,"roughnessFactor":0.85});
        if mode == 1 {
            pbr["baseColorTexture"] = json!({"index":0});
        }
        primitives.push(json!({"material":materials.len(),"attributes":{
            "POSITION":start,"NORMAL":start+1,"TEXCOORD_0":start+2,"COLOR_0":start+3
        }}));
        materials.push(json!({"pbrMetallicRoughness":pbr}));
    }
    let mut doc = json!({
        "asset":{"version":"2.0","generator":"REngine FBX static bake"},
        "scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"name":"Model","mesh":0,
            "translation":translation.to_array(),"scale":[scale,scale,scale]}],
        "meshes":[{"primitives":primitives}],"materials":materials,"accessors":accessors
    });
    if let Some((bytes, mime)) = texture {
        doc["images"] = json!([{"bufferView":views.len(),"mimeType":mime}]);
        doc["textures"] = json!([{"source":0}]);
        views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":bytes.len()}));
        bin.extend_from_slice(bytes);
    }
    doc["bufferViews"] = Value::Array(views);
    doc["buffers"] = json!([{"byteLength":bin.len()}]);
    let glb = gltf::binary::Glb {
        header: gltf::binary::Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: serde_json::to_vec(&doc)?.into(),
        bin: Some(bin.into()),
    };
    Ok(glb.to_vec()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hand-authored centimeters, one non-triangulated face and separate UV indices.
    const QUAD: &[u8] = br#"; FBX 7.4.0 project file
FBXHeaderExtension: {
    FBXHeaderVersion: 1003
    FBXVersion: 7400
}
GlobalSettings: {
    Version: 1000
    Properties70: {
        P: "UpAxis", "int", "Integer", "",1
        P: "UpAxisSign", "int", "Integer", "",1
        P: "FrontAxis", "int", "Integer", "",2
        P: "FrontAxisSign", "int", "Integer", "",1
        P: "CoordAxis", "int", "Integer", "",0
        P: "CoordAxisSign", "int", "Integer", "",1
        P: "UnitScaleFactor", "double", "Number", "",1
    }
}
Objects: {
    Geometry: 1, "Geometry::Banner", "Mesh" {
        Vertices: *12 {
            a: 0,0,0,100,0,0,100,100,0,0,100,0
        }
        PolygonVertexIndex: *4 {
            a: 0,1,2,-4
        }
        LayerElementUV: 0 {
            Version: 101
            Name: "UV0"
            MappingInformationType: "ByPolygonVertex"
            ReferenceInformationType: "IndexToDirect"
            UV: *8 {
                a: 0,0,1,0,1,1,0,1
            }
            UVIndex: *4 {
                a: 0,1,2,3
            }
        }
        LayerElementColor: 0 {
            Version: 101
            Name: "Color"
            MappingInformationType: "ByPolygonVertex"
            ReferenceInformationType: "Direct"
            Colors: *16 {
                a: 1,0.5,0,1,1,0.5,0,1,1,0.5,0,1,1,0.5,0,1
            }
        }
        Layer: 0 {
            Version: 100
            LayerElement: {
                Type: "LayerElementUV"
                TypedIndex: 0
            }
            LayerElement: {
                Type: "LayerElementColor"
                TypedIndex: 0
            }
        }
    }
    Model: 2, "Model::Banner", "Mesh" {
        Version: 232
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A",200,0,0
        }
    }
}
Connections: {
    C: "OO",1,2
    C: "OO",2,0
}
"#;

    #[test]
    fn quad_becomes_two_triangles_with_world_transform_normals_and_uvs() -> Result<()> {
        let bytes = convert(QUAD, None, "source")?;
        let info = crate::motion::inspect_glb(&bytes)?;
        assert_eq!(info["meshes"][0]["primitives"][0]["vertices"], 6);
        assert_eq!(info["textures"], 0);
        let file = gltf::Gltf::from_slice(&bytes)?;
        let mesh = file.meshes().next().unwrap();
        let primitive = mesh.primitives().next().unwrap();
        let reader = primitive.reader(|_| file.blob.as_deref());
        let positions = reader
            .read_positions()
            .unwrap()
            .map(Vec3::from)
            .collect::<Vec<_>>();
        let normals = reader
            .read_normals()
            .unwrap()
            .map(Vec3::from)
            .collect::<Vec<_>>();
        for (tri, n) in positions
            .as_chunks::<3>()
            .0
            .iter()
            .zip(normals.as_chunks::<3>().0)
        {
            let face = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
            assert!(n.iter().all(|normal| face.dot(*normal) > 0.99));
        }
        let uv = reader.read_tex_coords(0).unwrap().into_f32();
        for (p, [u, v]) in positions.iter().zip(uv) {
            assert!(p.abs_diff_eq(Vec3::new(2. + u, 1. - v, 0.), 0.0001));
        }
        let colors = reader.read_colors(0).unwrap().into_rgba_u8();
        assert!(colors.into_iter().all(|c| c == [255, 128, 0, 255]));
        Ok(())
    }

    #[test]
    fn selected_atlas_is_embedded_without_uri_or_color_tint() -> Result<()> {
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2).write_to(&mut png, image::ImageFormat::Png)?;
        let png = png.into_inner();
        let bytes = convert(QUAD, Some((&png, "image/png")), "fit")?;
        let info = crate::motion::inspect_glb(&bytes)?;
        assert_eq!(info["textures"], 1);
        let file = gltf::Gltf::from_slice(&bytes)?;
        let image = file.images().next().unwrap();
        let gltf::image::Source::View { view, mime_type } = image.source() else {
            panic!("unexpected external texture")
        };
        assert_eq!(mime_type, "image/png");
        assert_eq!(
            &file.blob.as_ref().unwrap()[view.offset()..view.offset() + view.length()],
            png.as_slice()
        );
        let mesh = file.meshes().next().unwrap();
        let primitive = mesh.primitives().next().unwrap();
        assert!(
            primitive
                .material()
                .pbr_metallic_roughness()
                .base_color_texture()
                .is_some()
        );
        let reader = primitive.reader(|_| file.blob.as_deref());
        assert!(
            reader
                .read_colors(0)
                .unwrap()
                .into_rgba_u8()
                .all(|c| c == [255; 4])
        );
        assert!(convert(QUAD, Some((&png, "image/jpeg")), "fit").is_err());
        Ok(())
    }

    #[test]
    fn shared_layout_origin_is_removed_only_as_requested() -> Result<()> {
        for (pivot, expected) in [
            ("fit", [-2.5, -0.5, 0.]),
            ("center", [-2.5, -0.5, 0.]),
            ("ground", [-2.5, 0., 0.]),
            ("source", [0., 0., 0.]),
        ] {
            let bytes = convert(QUAD, None, pivot)?;
            let glb = gltf::Gltf::from_slice(&bytes)?;
            let (translation, _, scale) = glb.nodes().next().unwrap().transform().decomposed();
            assert!(Vec3::from(translation).abs_diff_eq(Vec3::from(expected), 0.0001));
            assert!(Vec3::from(scale).abs_diff_eq(Vec3::ONE, 0.0001));
        }
        Ok(())
    }

    #[test]
    fn malformed_or_empty_inputs_are_rejected() {
        assert!(convert(&[], None, "fit").is_err());
        assert!(convert(b"not an FBX", None, "fit").is_err());
        assert!(convert(QUAD, Some((b"not a PNG", "image/png")), "fit").is_err());
    }
}
