//! Bind extracted source nodes to live GLB scene instances. The imported vertex
//! weights stay on the original meshes. REngine drives only local joint poses.
use super::*;
use crate::model::Asset as CatalogAsset;

type Mapping = BTreeMap<usize, Entity>;

#[derive(Resource, Default)]
pub(super) struct Skins {
    instances: BTreeMap<Entity, Mapping>,
    pub pending: BTreeSet<String>,
}

pub(super) use crate::space::glb::{scene, source};
// The GLB loader creates an extra world root and a mesh entity per primitive.
// Walk only node children in GLB order. Names alone do not identify duplicate joints.
fn map_nodes(
    model: &CatalogAsset,
    root: Entity,
    children: &Query<&Children>,
    names: &Query<&Name, Without<Mesh3d>>,
) -> Option<Mapping> {
    let world_root = *children.get(root).ok()?.first()?;
    let records = &model.metadata["details"]["nodes"];
    let roots = &model.metadata["details"]["scenes"][scene(model)]["roots"];
    let mut stack = vec![(world_root, roots)];
    let mut mapping = Mapping::new();
    while let Some((parent, indices)) = stack.pop() {
        let indices = indices.as_array()?;
        if indices.is_empty() {
            continue;
        }
        let mut visible = children
            .get(parent)
            .ok()?
            .iter()
            .filter_map(|entity| Some((entity, names.get(entity).ok()?)));
        for index in indices {
            let i = index.as_u64()? as usize;
            let record = records.get(i)?;
            let (entity, name) = visible.next()?;
            let expected = record["name"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("GltfNode{i}"));
            if name.as_str() != expected || mapping.insert(i, entity).is_some() {
                return None;
            }
            stack.push((entity, &record["children"]));
        }
        if visible.next().is_some() {
            return None;
        }
    }
    Some(mapping)
}

pub(super) fn drive(
    view: Res<View>,
    graphics: Res<draw::Graphics>,
    mut skins: ResMut<Skins>,
    children: Query<&Children>,
    names: Query<&Name, Without<Mesh3d>>,
    mut transforms: Query<&mut Transform>,
) {
    if !view.spatial() {
        return;
    }
    let mut active = BTreeSet::new();
    skins.pending.clear();
    for actor in view.actors() {
        let Some((model, _)) = source(&view.game, actor) else {
            continue;
        };
        let Some(root) = graphics.actor(&actor.id) else {
            continue;
        };
        active.insert(root);
        if let std::collections::btree_map::Entry::Vacant(entry) = skins.instances.entry(root) {
            if let Some(mapping) = map_nodes(model, root, &children, &names) {
                entry.insert(mapping);
            } else {
                skins.pending.insert(actor.id.clone());
                continue;
            }
        }
        let map = &skins.instances[&root];
        let pose = motion::skin_pose(&view.game, actor, u64::from(view.snapshot.tick));
        if !pose.keys().all(|i| map.contains_key(i)) {
            skins.pending.insert(actor.id.clone());
            continue;
        }
        for (i, (pos, rot)) in pose {
            if let Ok(mut t) = transforms.get_mut(map[&i]) {
                t.translation = Vec3::from_array(pos);
                t.rotation = Quat::from_array(rot);
            }
        }
    }
    skins.instances.retain(|root, _| active.contains(root));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::glb::tests::sample;
    #[test]
    fn node_map_skips_primitives_and_disambiguates_duplicate_names() {
        let (asset, _) = sample();
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let scene = world.spawn(ChildOf(root)).id();
        let arm = world.spawn((ChildOf(scene), Name::new("arm"))).id();
        world.spawn((ChildOf(arm), Name::new("arm"), Mesh3d::default()));
        let tip = world.spawn((ChildOf(arm), Name::new("arm"))).id();
        let mut state = bevy::ecs::system::SystemState::<(
            Query<&Children>,
            Query<&Name, Without<Mesh3d>>,
        )>::new(&mut world);
        let (children, names) = state.get(&world).unwrap();
        let found = map_nodes(&asset, root, &children, &names).unwrap();
        assert_eq!(found[&0], arm);
        assert_eq!(found[&1], tip);
    }
}
