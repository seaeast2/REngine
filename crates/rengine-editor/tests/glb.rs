//! A generated skinned signal pole. Export a complete project by setting
//! RENGINE_EXPORT_PROBE to a new directory. Ticks 1 and 30 share the same camera.
use bevy::math::{Mat4, Quat, Vec3};
use rengine_editor::{Result, api, project, sim::Step, template};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};

/// Append one aligned accessor. Vertex streams and matrices each occupy a whole view.
#[derive(Default)]
struct Buffer {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    fn push(&mut self, component: u32, shape: &str, count: usize, bytes: impl Iterator<Item = u8>) {
        let start = self.data.len();
        self.data.extend(bytes);
        assert!(self.data.len().is_multiple_of(4));
        self.accessors.push(json!({
            "bufferView":self.views.len(), "componentType":component, "type":shape, "count":count
        }));
        self.views
            .push(json!({"buffer":0,"byteOffset":start,"byteLength":self.data.len()-start}));
    }

    fn floats<const N: usize>(&mut self, shape: &str, items: &[[f32; N]]) {
        self.push(
            5126,
            shape,
            items.len(),
            items.iter().flatten().copied().flat_map(f32::to_le_bytes),
        );
    }
}

fn signal_glb() -> Vec<u8> {
    let mut positions = vec![];
    let mut normals = vec![];
    let mut colors = vec![];
    let mut joints = vec![];
    let mut weights = vec![];
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut block = |center: Vec3, half: Vec3, bone: u16, color: [f32; 4]| {
        lo = lo.min(center - half);
        hi = hi.max(center + half);
        for sign in [-1., 1.] {
            for (a, b) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
                let a = a * sign;
                let normal = a.cross(b);
                for corner in [-a - b, a - b, a + b, -a - b, a + b, -a + b] {
                    positions.push((center + half * (normal + corner)).to_array());
                    normals.push(normal.to_array());
                    colors.push(color);
                    joints.push([bone, 0, 0, 0]);
                    weights.push([1., 0., 0., 0.]);
                }
            }
        }
    };
    // The pedestal and pivot use joint 0. The illuminated arm uses joint 1.
    let cyan = [0.04, 0.86, 0.76, 1.];
    let amber = [1., 0.33, 0.03, 1.];
    block(Vec3::new(0., 0.1, 0.), Vec3::new(0.42, 0.1, 0.36), 0, cyan);
    block(Vec3::new(0., 0.6, 0.), Vec3::new(0.13, 0.4, 0.13), 0, cyan);
    block(Vec3::Y, Vec3::splat(0.22), 0, cyan);
    block(
        Vec3::new(0., 1.68, 0.),
        Vec3::new(0.14, 0.68, 0.14),
        1,
        amber,
    );
    block(
        Vec3::new(0., 2.26, 0.),
        Vec3::new(0.25, 0.14, 0.2),
        1,
        [1., 0.91, 0.17, 1.],
    );

    let mut bin = Buffer::default();
    bin.floats("VEC3", &positions);
    bin.accessors[0]["min"] = json!(lo.to_array());
    bin.accessors[0]["max"] = json!(hi.to_array());
    bin.floats("VEC3", &normals);
    bin.floats("VEC4", &colors);
    bin.push(
        5123,
        "VEC4",
        joints.len(),
        joints.into_iter().flatten().flat_map(u16::to_le_bytes),
    );
    bin.floats("VEC4", &weights);
    bin.floats(
        "MAT4",
        &[
            Mat4::IDENTITY.to_cols_array(),
            Mat4::from_translation(-Vec3::Y).to_cols_array(),
        ],
    );
    bin.floats("SCALAR", &[[0.], [0.5], [1.]]);
    bin.accessors[6]["min"] = json!([0.]);
    bin.accessors[6]["max"] = json!([1.]);
    bin.floats(
        "VEC4",
        &[
            Quat::IDENTITY.to_array(),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array(),
            Quat::IDENTITY.to_array(),
        ],
    );
    let doc = json!({
        "asset":{"version":"2.0","generator":"REngine GLB integration test"},
        "scene":0, "scenes":[{"name":"Signal","nodes":[0]}],
        "nodes":[
            {"name":"Root","children":[1,3]},
            {"name":"Stand","children":[2]},
            {"name":"Pivot","translation":[0,1,0]},
            {"name":"Rotor","mesh":0,"skin":0}
        ],
        "meshes":[{"name":"Signal","primitives":[{
            "attributes":{"POSITION":0,"NORMAL":1,"COLOR_0":2,"JOINTS_0":3,"WEIGHTS_0":4},
            "material":0
        }]}],
        "materials":[{"name":"Enamel","pbrMetallicRoughness":{"metallicFactor":0,"roughnessFactor":0.6}}],
        "skins":[{"name":"Arm","skeleton":1,"joints":[1,2],"inverseBindMatrices":5}],
        "animations":[{"name":"Turn",
            "channels":[{"sampler":0,"target":{"node":2,"path":"rotation"}}],
            "samplers":[{"input":6,"output":7,"interpolation":"LINEAR"}]
        }],
        "buffers":[{"byteLength":bin.data.len()}],
        "bufferViews":bin.views,
        "accessors":bin.accessors,
    });
    gltf::binary::Glb {
        header: gltf::binary::Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: serde_json::to_vec(&doc).unwrap().into(),
        bin: Some(bin.data.into()),
    }
    .to_vec()
    .unwrap()
}

#[test]
fn skinned_glb_round_trip_through_editor() -> Result<()> {
    let export = env::var_os("RENGINE_EXPORT_PROBE").map(PathBuf::from);
    let tmp = env::temp_dir().canonicalize()?;
    let name = format!(
        "rengine-glb-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    );
    let root = export.clone().unwrap_or_else(|| tmp.join(&name));
    if let Some(parent) = root.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(&root)?;
    fs::create_dir(root.join("assets"))?;
    let bytes = signal_glb();
    fs::write(root.join("assets/signal.glb"), &bytes)?;

    let mut game = template::create("first_person", 1)?;
    game.replay.steps.insert(
        1,
        Step {
            ticks: 60,
            ..Step::default()
        },
    );
    let base = project::init(&root, game)?;
    let call = |tool: &str, args: Value| api::call(&root, tool, &args);
    let plan = call(
        "plan_changes",
        json!({
            "base_revision":base,"operations":[
                {"op":"import_asset","value":{"id":"signal","path":"assets/signal.glb","license":"project"}},
                {"op":"extract_rig","asset":"signal","skin":0,"id":"turntable"},
                {"op":"set","collection":"rigs","id":"turntable","path":"/clips/0/looping","value":true},
                {"op":"append","collection":"rigs","id":"turntable","path":"/sockets",
                    "value":{"id":"tip","bone":"2_Pivot","offset":[0,1.25,0]}},
                {"op":"add","collection":"actors","value":{"id":"probe","kind":"prop","asset":"signal",
                    "pos":[0.75,0,-3.4],"rig":"turntable","clip":"0_Turn"}}
            ]
        }),
    )?;
    assert_eq!(plan["valid"], true, "{}", plan["diagnostics"]);
    let candidate = &plan["candidate"];
    assert_eq!(call("query_assets", json!({}))?["result"]["total"], 0);
    let inspect = call(
        "inspect_asset",
        json!({"candidate":candidate,"id":"signal"}),
    )?;
    let asset = &inspect["result"]["asset"];
    assert_eq!(asset["hash"], rengine_editor::hash(&bytes));
    assert_eq!(asset["kind"], "model");
    assert_eq!(inspect["result"]["ready"], true);
    assert_eq!(inspect["result"]["references"]["actors"], json!(["probe"]));
    let details = &asset["metadata"]["details"];
    assert_eq!(details["nodes"][0]["children"], json!([1, 3]));
    assert_eq!(details["nodes"][3]["skin"], 0);
    assert_eq!(details["skins"][0]["joints"], json!([1, 2]));
    assert_eq!(details["meshes"][0]["primitives"][0]["vertices"], 180);
    assert_eq!(details["animations"][0]["channels"][0]["keys"], 3);
    let before = call(
        "sample_motion",
        json!({"candidate":candidate,"actor":"probe","tick":30}),
    )?;
    assert_eq!(call("apply_changes", plan.clone())?["revision"], *candidate);
    let after = call("sample_motion", json!({"actor":"probe","tick":30}))?;
    assert_eq!(before, after);
    let tip = |result: &Value| -> Result<Vec3> {
        let xyz: [f32; 3] =
            serde_json::from_value(result["result"]["sockets"]["tip"]["pos"].clone())?;
        Ok(Vec3::from(xyz))
    };
    let rest = call("sample_motion", json!({"actor":"probe","tick":0}))?;
    assert!(tip(&rest)?.abs_diff_eq(Vec3::new(0.75, 2.25, -3.4), 0.0001));
    assert!(tip(&after)?.abs_diff_eq(Vec3::new(-0.5, 1., -3.4), 0.0001));
    assert_eq!(call("run_playtest", json!({}))?["result"]["phase"], "won");

    if export.is_some() {
        println!("Exported GLB motion test project to {}", root.display());
    } else {
        assert_eq!(root.canonicalize()?, tmp.join(name));
        fs::remove_dir_all(root)?;
    }
    Ok(())
}
