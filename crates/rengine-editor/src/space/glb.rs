use crate::{
    model::{Actor, Asset as CatalogAsset, Game},
    motion,
};
use std::collections::{BTreeMap, BTreeSet};
pub(crate) fn scene(model: &CatalogAsset) -> usize {
    model.metadata["details"]["default_scene"]
        .as_u64()
        .unwrap_or(0) as usize
}

pub(crate) fn source<'a>(
    game: &'a Game,
    actor: &Actor,
) -> Option<(&'a CatalogAsset, &'a motion::Rig)> {
    if actor.asset.is_empty() || actor.rig.is_empty() {
        return None;
    }
    let asset = game
        .assets
        .iter()
        .find(|a| a.id == actor.asset && a.kind == "model")?;
    let rig = game.rigs.iter().find(|r| r.id == actor.rig)?;
    rig.bones
        .iter()
        .any(|b| b.source_node.is_some())
        .then_some((asset, rig))
}

fn scene_nodes(model: &CatalogAsset) -> Option<BTreeSet<usize>> {
    let metadata = &model.metadata["details"];
    let mut stack: Vec<_> = metadata["scenes"][scene(model)]["roots"]
        .as_array()?
        .iter()
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(node) = stack.pop() {
        let index = node.as_u64()? as usize;
        if !seen.insert(index) {
            return None;
        }
        stack.extend(metadata["nodes"][index]["children"].as_array()?.iter());
    }
    Some(seen)
}

fn compatible(model: &CatalogAsset, rig: &motion::Rig) -> bool {
    let Some(reachable) = scene_nodes(model) else {
        return false;
    };
    let nodes = &model.metadata["details"]["nodes"];
    let ids: BTreeMap<_, _> = rig
        .bones
        .iter()
        .filter_map(|b| Some((b.source_node?, b.id.as_str())))
        .collect();
    let mut seen = BTreeSet::new();
    for b in &rig.bones {
        let Some(i) = b.source_node else { continue };
        let Some(node) = nodes.get(i) else {
            return false;
        };
        let name = node["name"].as_str().unwrap_or("joint");
        if !reachable.contains(&i) || !seen.insert(i) || b.id != format!("{i}_{name}") {
            return false;
        }
        match node["parent"].as_u64() {
            Some(p) if ids.get(&(p as usize)).copied() != Some(b.parent.as_str()) => return false,
            None if !b.parent.is_empty() => return false,
            _ => {}
        }
    }
    model.metadata["details"]["skins"]
        .as_array()
        .is_some_and(|skins| {
            skins.iter().enumerate().any(|(index, s)| {
                reachable
                    .iter()
                    .any(|&node| nodes[node]["skin"].as_u64() == Some(index as u64))
                    && s["joints"].as_array().is_some_and(|joints| {
                        !joints.is_empty()
                            && joints.iter().all(|j| {
                                j.as_u64().is_some_and(|i| ids.contains_key(&(i as usize)))
                            })
                    })
            })
        })
}

pub fn check_bindings(game: &Game) -> Result<(), String> {
    let assigned: BTreeSet<_> = game
        .actors
        .iter()
        .chain(&game.prefabs)
        .map(|a| a.asset.as_str())
        .collect();
    for asset in &game.assets {
        if asset.kind == "model"
            && assigned.contains(asset.id.as_str())
            && scene_nodes(asset).is_none_or(|nodes| nodes.is_empty())
        {
            return Err(format!("{}: GLB has no usable default scene", asset.id));
        }
    }
    for a in game.actors.iter().chain(&game.prefabs) {
        if let Some((model, rig)) = source(game, a)
            && !compatible(model, rig)
        {
            return Err(format!(
                "{}: rig {} has incompatible GLB nodes for {}",
                a.id, rig.id, model.id
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub(crate) fn sample() -> (CatalogAsset, motion::Rig) {
        let asset = CatalogAsset {
            id: "unit".into(),
            kind: "model".into(),
            metadata: json!({"details":{
                "nodes":[{"name":"arm","parent":null,"children":[1],"skin":0},
                         {"name":"arm","parent":0,"children":[]}],
                "skins":[{"joints":[0,1]}],"scenes":[{"roots":[0]}]}
            }),
            ..Default::default()
        };
        let rig = motion::Rig {
            id: "body".into(),
            bones: vec![
                motion::Bone {
                    id: "0_arm".into(),
                    source_node: Some(0),
                    ..Default::default()
                },
                motion::Bone {
                    id: "1_arm".into(),
                    source_node: Some(1),
                    parent: "0_arm".into(),
                    offset: [1., 2., 3.],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        (asset, rig)
    }

    #[test]
    fn skin_in_different_scene_is_not_a_valid_binding() {
        let (mut asset, rig) = sample();
        asset.metadata["details"]["scenes"] = json!([{"roots":[0]},{"roots":[]}]);
        asset.metadata["details"]["default_scene"] = json!(1);
        assert!(!compatible(&asset, &rig));
    }

    #[test]
    fn matching_uses_source_indices_and_parent_chain() {
        let (asset, mut rig) = sample();
        assert!(compatible(&asset, &rig));
        rig.bones[1].parent.clear();
        assert!(!compatible(&asset, &rig));
        rig.bones[1].parent = "0_arm".into();
        rig.bones[0].source_node = Some(1);
        assert!(!compatible(&asset, &rig));
    }
}
