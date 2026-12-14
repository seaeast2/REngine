use super::*;
use bevy::asset::{LoadState, RecursiveDependencyLoadState, UntypedHandle};
use bevy::{color::ColorToPacked, light::NotShadowCaster};

#[derive(Resource)]
pub(super) struct Offscreen(pub Handle<Image>);

/// Collected only for project profiling. This measures command generation,
/// not Bevy's later deferred commands, extraction or GPU execution.
#[derive(Resource, Default, Clone, Copy)]
pub(super) struct DrawMetrics {
    pub duration: Duration,
    pub live: usize,
    pub created: usize,
    pub removed: usize,
    pub moved: usize,
    pub recolored: usize,
}

#[derive(Resource, Default)]
pub(super) struct Graphics {
    meshes: BTreeMap<&'static str, Handle<Mesh>>,
    palette: BTreeMap<([u8; 4], bool), Handle<StandardMaterial>>,
    pub(super) loaded: BTreeMap<String, UntypedHandle>,
    live: BTreeMap<String, Body>,
}

struct Body {
    asset: String,
    entity: Entity,
    color: Color,
    surface: Surface,
    pose: Transform,
    unlit: bool,
    shape: &'static str,
    visited: bool,
}

enum Surface {
    Flat(Handle<ColorMaterial>),
    Solid(Handle<StandardMaterial>),
    Shared,
    Model,
}

impl Body {
    fn reusable(&self, item: &Item<'_>, shape: &str, quarter: bool) -> bool {
        if self.asset != item.asset || self.shape != shape {
            return false;
        }
        let blended = self.color.alpha() < 1.;
        if quarter && blended != (item.color.alpha() < 1.) {
            return false;
        }
        // Only a fully opaque instance in the shared quarter-view palette
        // can switch lighting in place. Transparent draws retain their old
        // lifetime and sorting behavior, as do texture and model roots.
        self.unlit == item.unlit || (quarter && !blended && matches!(self.surface, Surface::Shared))
    }
}

impl Graphics {
    // Give equal-coloured, untextured primitives the same material handle.
    // This enables Bevy's automatic instancing while keeping culling per box.
    // A tile becoming a dim memory must not tint every other instance.
    fn shared_material(
        &mut self,
        item: &Item<'_>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        let key = (item.color.to_srgba().to_u8_array(), item.unlit);
        self.palette
            .entry(key)
            .or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: item.color,
                    alpha_mode: if item.color.alpha() < 1. {
                        AlphaMode::Blend
                    } else {
                        AlphaMode::Opaque
                    },
                    perceptual_roughness: 0.89,
                    unlit: item.unlit,
                    ..default()
                })
            })
            .clone()
    }

    pub(super) fn actor(&self, id: &str) -> Option<Entity> {
        self.live
            .get(&format!("actor/{id}"))
            .map(|body| body.entity)
    }

    pub fn ready(&self, assets: &AssetServer) -> Result<bool, String> {
        for (path, handle) in &self.loaded {
            match assets.get_load_states(handle.id()) {
                Some((LoadState::Loaded, _, RecursiveDependencyLoadState::Loaded)) => {}
                Some((LoadState::Failed(e), _, _))
                | Some((_, _, RecursiveDependencyLoadState::Failed(e))) => {
                    return Err(format!("{path}: {e}"));
                }
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
}

pub(super) fn setup(
    mut commands: Commands,
    view: Res<View>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    target: Option<Res<Offscreen>>,
) {
    let mut graphics = Graphics::default();
    let mut lens = commands.spawn((Lens, IsDefaultUiCamera));
    if let Some(image) = target {
        lens.insert(RenderTarget::Image(image.0.clone().into()));
    }
    if view.spatial() {
        let quarter = view.game.mechanic == "survival";
        let projection = if quarter {
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: view.game.view_height,
                },
                near: 0.05,
                ..OrthographicProjection::default_3d()
            })
        } else {
            Projection::Perspective(PerspectiveProjection {
                fov: view.game.fov.to_radians(),
                near: 0.05,
                ..default()
            })
        };
        lens.insert((Camera3d::default(), projection));
        let mut sun = commands.spawn((
            DirectionalLight {
                shadow_maps_enabled: true,
                color: if quarter {
                    color("#ffe6bd")
                } else {
                    Color::WHITE
                },
                illuminance: if quarter { 11500. } else { 14000. },
                ..default()
            },
            if quarter {
                Transform::from_xyz(5., 8., 4.)
            } else {
                Transform::from_xyz(5., 10., 3.)
            }
            .looking_at(Vec3::ZERO, Vec3::Y),
        ));
        if quarter {
            // Orthographic pixels have a constant world size. One cascade
            // covering the actual play volume is enough even at widest zoom.
            sun.insert(
                bevy::light::CascadeShadowConfigBuilder {
                    num_cascades: 1,
                    minimum_distance: 16.,
                    maximum_distance: 80.,
                    ..default()
                }
                .build(),
            );
        }
        commands.insert_resource(GlobalAmbientLight {
            color: color(if quarter { "#bfddff" } else { "#dcecff" }),
            brightness: if quarter { 640. } else { 450. },
            ..default()
        });
        graphics.meshes.insert("box", meshes.add(Cuboid::default()));
        graphics
            .meshes
            .insert("sphere", meshes.add(Sphere::new(0.5).mesh().uv(28, 16)));
        graphics
            .meshes
            .insert("cylinder", meshes.add(Cylinder::new(0.5, 1.)));
    } else {
        lens.insert((
            Camera2d,
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: view.game.view_height,
                },
                ..OrthographicProjection::default_2d()
            }),
        ));
        graphics
            .meshes
            .insert("box", meshes.add(Rectangle::new(1., 1.)));
        let round = meshes.add(Circle::new(0.5));
        graphics.meshes.insert("sphere", round.clone());
        graphics.meshes.insert("cylinder", round);
    }
    if !view.capture
        && let Some(asset) = view
            .game
            .assets
            .iter()
            .find(|a| a.id == view.game.music && a.kind == "audio")
    {
        commands.spawn((
            AudioPlayer::new(server.load(asset.path.clone())),
            PlaybackSettings::LOOP,
        ));
    }
    commands.insert_resource(graphics);
}

enum ItemKey<'a> {
    Actor(&'a str),
    Generated(String),
}

impl ItemKey<'_> {
    fn lookup<'a>(&'a self, scratch: &'a mut String) -> &'a str {
        match self {
            Self::Actor(id) => {
                scratch.clear();
                scratch.push_str("actor/");
                scratch.push_str(id);
                scratch.as_str()
            }
            Self::Generated(key) => key,
        }
    }
}

struct Item<'a> {
    key: ItemKey<'a>,
    pose: Transform,
    color: Color,
    shape: &'a str,
    asset: &'a str,
    unlit: bool,
}

fn part(prefix: &str, p: motion::Part, spatial: bool) -> Item<'static> {
    let mut pos = Vec3::from_array(p.pos);
    if !spatial {
        pos.z += 0.01;
    }
    Item {
        key: ItemKey::Generated(format!("{prefix}/{}", p.id)),
        shape: "box",
        asset: "",
        color: color(&p.color),
        pose: Transform {
            translation: pos,
            rotation: Quat::from_array(p.rotation),
            scale: Vec3::from_array(p.size),
        },
        unlit: !p.id.starts_with("bone/"),
    }
}

// Keep snapshot order, including generated rig parts and burst particles.
// Emit directly instead of allocating a second full scene each frame.
fn items<'a>(view: &'a View, mut visit: impl FnMut(Item<'a>)) {
    let spatial = view.spatial();
    let tick = u64::from(view.snapshot.tick);
    for actor in view.actors() {
        if view.review.is_none() && crate::space::camera_hidden(&view.game, actor) {
            continue;
        }
        let angle = actor.yaw.to_radians();
        let rotation = if spatial {
            Quat::from_rotation_y(-angle)
        } else {
            Quat::from_rotation_z(angle)
        };
        let mut translation = Vec3::from_array(actor.pos);
        if !spatial && actor.kind == "player" {
            translation.z += 0.005;
        }
        visit(Item {
            key: ItemKey::Actor(&actor.id),
            shape: &actor.shape,
            asset: &actor.asset,
            color: if view.game.mechanic == "survival" && view.review.is_none() {
                view.access.actor_color(actor)
            } else {
                color(&actor.color)
            },
            unlit: actor.tags.iter().any(|tag| tag == "unlit"),
            pose: Transform {
                translation,
                rotation,
                scale: Vec3::from_array(actor.size),
            },
        });
        if !actor.rig.is_empty() || !actor.effect.is_empty() {
            let prefix = format!("part/{}", actor.id);
            let skinned = skin::source(&view.game, actor).is_some();
            for p in motion::draw(&view.game, actor, tick) {
                if skinned && p.id.starts_with("bone/") {
                    continue;
                }
                visit(part(&prefix, p, spatial));
            }
        }
    }
    for (i, burst) in view.snapshot.effects.iter().enumerate() {
        if let Some(emitter) = view.game.effects.iter().find(|e| e.id == burst.id) {
            let prefix = format!("burst/{i}");
            for p in motion::particles(
                emitter,
                burst.pos,
                tick.saturating_sub(u64::from(burst.tick)),
            ) {
                visit(part(&prefix, p, spatial));
            }
        }
    }
}

// Preserve GLB scene roots and mesh/material handles as transforms and particle colors change.
pub(super) fn refresh(
    view: Res<View>,
    mut graphics: ResMut<Graphics>,
    mut commands: Commands,
    server: Res<AssetServer>,
    mut flat: ResMut<Assets<ColorMaterial>>,
    mut solid: ResMut<Assets<StandardMaterial>>,
    metrics: Option<ResMut<DrawMetrics>>,
) {
    if !view.is_changed() {
        if let Some(mut metrics) = metrics {
            *metrics = default();
        }
        return;
    }
    let started = metrics.as_ref().map(|_| Instant::now());
    let mut counts = DrawMetrics::default();
    // Temporarily detach the tree for independent material access. Reuse its
    // keys and nodes in place, even if every frame supplies a new snapshot.
    let mut live = std::mem::take(&mut graphics.live);
    let previous = live.len();
    let mut scratch = String::new();
    let quarter = view.game.mechanic == "survival";
    items(&view, |item| {
        let key = item.key.lookup(&mut scratch);
        let shape = graphics
            .meshes
            .get_key_value(item.shape)
            .map_or("box", |(&name, _)| name);
        if let Some(body) = live.get_mut(key)
            && body.reusable(&item, shape, quarter)
        {
            body.visited = true;
            if item.pose != body.pose {
                counts.moved += 1;
                body.pose = item.pose;
                commands.entity(body.entity).insert(item.pose);
            }
            if body.color != item.color || body.unlit != item.unlit {
                counts.recolored += 1;
                body.color = item.color;
                match &body.surface {
                    Surface::Flat(h) => {
                        if let Some(mut m) = flat.get_mut(h) {
                            m.color = item.color;
                        }
                    }
                    Surface::Solid(h) => {
                        if let Some(mut m) = solid.get_mut(h) {
                            m.base_color = item.color;
                        }
                    }
                    Surface::Shared => {
                        let material = graphics.shared_material(&item, &mut solid);
                        let mut entity = commands.entity(body.entity);
                        entity.insert(MeshMaterial3d(material));
                        if body.unlit != item.unlit {
                            if item.unlit {
                                entity.insert(NotShadowCaster);
                            } else {
                                entity.remove::<NotShadowCaster>();
                            }
                            body.unlit = item.unlit;
                        }
                    }
                    Surface::Model => {}
                }
            }
            return;
        }
        if let Some(previous) = live.remove(key) {
            commands.entity(previous.entity).despawn();
        }
        counts.created += 1;
        let shared = quarter && item.asset.is_empty() && view.spatial();
        let asset = if shared {
            None
        } else {
            view.game.assets.iter().find(|a| a.id == item.asset)
        };
        let mesh = graphics.meshes[shape].clone();
        let mut entity = commands.spawn(item.pose);
        let surface = if shared {
            let material = graphics.shared_material(&item, &mut solid);
            entity.insert((Mesh3d(mesh), MeshMaterial3d(material)));
            if item.unlit || item.color.alpha() < 1. {
                // Fog, remembered surfaces and glass do not cast real shadows.
                entity.insert(NotShadowCaster);
            }
            Surface::Shared
        } else if let Some(model) = asset.filter(|a| a.kind == "model" && view.spatial()) {
            let scene = GltfAssetLabel::Scene(skin::scene(model)).from_asset(model.path.clone());
            let root = WorldAssetRoot(
                server
                    .load_builder()
                    .with_settings(|settings: &mut bevy::gltf::GltfLoaderSettings| {
                        settings.load_cameras = false;
                        settings.load_lights = false;
                        settings.load_animations = false;
                    })
                    .load(scene),
            );
            graphics
                .loaded
                .insert(model.path.clone(), root.0.clone().untyped());
            entity.insert(root);
            Surface::Model
        } else {
            let texture = asset.filter(|a| a.kind == "image").map(|a| {
                let image: Handle<Image> = if !view.spatial() && !view.game.mechanic.is_empty() {
                    server
                        .load_builder()
                        .with_settings(|settings: &mut bevy::image::ImageLoaderSettings| {
                            settings.sampler = bevy::image::ImageSampler::nearest();
                        })
                        .load(a.path.clone())
                } else {
                    server.load(a.path.clone())
                };
                graphics
                    .loaded
                    .insert(a.path.clone(), image.clone().untyped());
                image
            });
            if view.spatial() {
                let material = solid.add(StandardMaterial {
                    base_color: item.color,
                    alpha_mode: if texture.is_some() || item.color.alpha() < 1. {
                        AlphaMode::Blend
                    } else {
                        AlphaMode::Opaque
                    },
                    base_color_texture: texture,
                    perceptual_roughness: 0.72,
                    unlit: item.unlit,
                    ..default()
                });
                entity.insert((Mesh3d(mesh), MeshMaterial3d(material.clone())));
                Surface::Solid(material)
            } else {
                let material = flat.add(ColorMaterial {
                    color: item.color,
                    texture,
                    ..default()
                });
                entity.insert((Mesh2d(mesh), MeshMaterial2d(material.clone())));
                Surface::Flat(material)
            }
        };
        let body = Body {
            asset: item.asset.to_owned(),
            entity: entity.id(),
            color: item.color,
            surface,
            pose: item.pose,
            unlit: item.unlit,
            shape,
            visited: true,
        };
        live.insert(key.to_owned(), body);
    });
    // BTreeMap visits missing entities in the same key order as the previous
    // drain. No unseen object, including its shadow, survives this frame.
    live.retain(|_, body| {
        if std::mem::take(&mut body.visited) {
            true
        } else {
            commands.entity(body.entity).despawn();
            false
        }
    });
    graphics.live = live;
    if let (Some(mut metrics), Some(start)) = (metrics, started) {
        counts.live = graphics.live.len();
        counts.removed = previous + counts.created - counts.live;
        counts.duration = start.elapsed();
        *metrics = counts;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lighting_switch_only_reuses_an_opaque_shared_primitive() {
        let mut body = Body {
            asset: String::new(),
            entity: Entity::PLACEHOLDER,
            color: Color::WHITE,
            surface: Surface::Shared,
            pose: Transform::IDENTITY,
            unlit: false,
            shape: "box",
            visited: false,
        };
        let mut item = Item {
            key: ItemKey::Actor("tile"),
            pose: body.pose,
            color: body.color,
            shape: "box",
            asset: "",
            unlit: true,
        };
        assert!(body.reusable(&item, "box", true));
        assert!(!body.reusable(&item, "box", false));
        assert!(!body.reusable(&item, "sphere", true));
        item.color = Color::srgba(1., 1., 1., 0.5);
        assert!(!body.reusable(&item, "box", true));
        body.color = item.color;
        assert!(!body.reusable(&item, "box", true));
        item.unlit = false;
        assert!(body.reusable(&item, "box", true));
        body.surface = Surface::Model;
        body.color = Color::WHITE;
        item.color = Color::WHITE;
        item.unlit = true;
        assert!(!body.reusable(&item, "box", true));
    }

    #[test]
    fn actor_lookup_keeps_the_existing_key_namespace() {
        let mut buffer = String::new();
        assert_eq!(
            ItemKey::Actor("ground/1/72/65").lookup(&mut buffer),
            "actor/ground/1/72/65"
        );
        assert_eq!(ItemKey::Actor("arm").lookup(&mut buffer), "actor/arm");
        assert_eq!(
            ItemKey::Generated("part/arm".into()).lookup(&mut buffer),
            "part/arm"
        );
    }
}
