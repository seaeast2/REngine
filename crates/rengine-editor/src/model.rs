//! The portable game format. Editor-only metadata lives outside the play world.
use crate::{
    motion::{Effect, Rig},
    sim::{Replay, Rule},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Game {
    pub version: u32,
    pub title: String,
    pub mode: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mechanic: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival: Option<crate::sim::survival::Settings>,
    pub speed: f32,
    pub health: i32,
    pub time_limit: f32,
    pub stream_radius: f32,
    pub background: String,
    pub view_height: f32,
    pub fov: f32,
    pub music: String,
    pub assets: Vec<Asset>,
    pub actors: Vec<Actor>,
    pub prefabs: Vec<Actor>,
    pub ui: Vec<Widget>,
    pub rules: Vec<Rule>,
    pub rigs: Vec<Rig>,
    pub effects: Vec<Effect>,
    pub replay: Replay,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scenarios: Vec<crate::evidence::Scenario>,
}

impl Game {
    pub fn is_3d(&self) -> bool {
        matches!(self.mode.as_str(), "first_person" | "third_person")
    }
    pub fn actor(&self, id: &str) -> Option<&Actor> {
        self.actors.iter().find(|a| a.id == id)
    }
}

impl Default for Game {
    fn default() -> Self {
        Self {
            version: 1,
            title: String::new(),
            mode: "topdown".into(),
            mechanic: String::new(),
            survival: None,
            speed: 5.,
            health: 3,
            time_limit: 0.,
            stream_radius: 0.,
            background: "#0e182f".into(),
            view_height: 14.,
            fov: 65.,
            music: String::new(),
            assets: vec![],
            actors: vec![],
            prefabs: vec![],
            ui: vec![],
            rules: vec![],
            rigs: vec![],
            effects: vec![],
            replay: Replay::default(),
            scenarios: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, bevy::prelude::Component)]
#[serde(default, deny_unknown_fields)]
pub struct Actor {
    pub id: String,
    pub parent: String,
    pub prefab: String,
    pub kind: String,
    pub pos: [f32; 3],
    pub size: [f32; 3],
    pub yaw: f32,
    pub shape: String,
    pub color: String,
    pub tags: Vec<String>,
    pub zone: String,
    pub asset: String,
    pub rig: String,
    pub clip: String,
    pub effect: String,
    pub path: Vec<[f32; 3]>,
    pub speed: f32,
}

impl Default for Actor {
    fn default() -> Self {
        Self {
            id: String::new(),
            parent: String::new(),
            prefab: String::new(),
            kind: "prop".into(),
            pos: [0.; 3],
            size: [1.; 3],
            yaw: 0.,
            shape: "box".into(),
            color: "#5ce6cf".into(),
            tags: vec![],
            zone: String::new(),
            asset: String::new(),
            rig: String::new(),
            clip: String::new(),
            effect: String::new(),
            path: vec![],
            speed: 0.,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Asset {
    pub id: String,
    pub path: String,
    pub kind: String,
    pub hash: String,
    pub license: String,
    pub tags: Vec<String>,
    pub metadata: serde_json::Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Widget {
    pub id: String,
    pub text: String,
    pub phase: String,
    pub rect: [f32; 4],
    pub color: String,
    pub background: String,
    pub font_size: f32,
    pub action: String,
}
impl Default for Widget {
    fn default() -> Self {
        Self {
            id: String::new(),
            text: String::new(),
            phase: "playing".into(),
            rect: [0.02, 0.02, 0.34, 0.07],
            color: "#ffffff".into(),
            background: "#0d1f35e0".into(),
            font_size: 23.,
            action: String::new(),
        }
    }
}
