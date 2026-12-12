use super::*;
use bevy::asset::{LoadState, RecursiveDependencyLoadState, UntypedHandle};

#[derive(Resource)]
pub(super) struct Offscreen(pub Handle<Image>);

#[derive(Resource, Default)]
pub(super) struct Graphics {
    meshes: BTreeMap<&'static str, Handle<Mesh>>,
    pub(super) loaded: BTreeMap<String, UntypedHandle>,
    live: BTreeMap<String, Body>,
}

struct Body {
    asset: String,
    entity: Entity,
    color: Color,
    surface: Surface,
}

enum Surface {
    Flat(Handle<ColorMaterial>),
    Solid(Handle<StandardMaterial>),
    Model,
}

impl Graphics {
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
        lens.insert((
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: view.game.fov.to_radians(),
                near: 0.05,
                ..default()
            }),
        ));
        commands.spawn((
            DirectionalLight {
                shadow_maps_enabled: true,
                illuminance: 14000.,
                ..default()
            },
            Transform::from_xyz(5., 10., 3.).looking_at(Vec3::ZERO, Vec3::Y),
        ));
        commands.insert_resource(GlobalAmbientLight {
            color: color("#dcecff"),
            brightness: 450.,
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

struct Item<'a> {
    key: String,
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
        key: format!("{prefix}/{}", p.id),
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

fn items(view: &View) -> Vec<Item<'_>> {
    let spatial = view.spatial();
    let mut items = Vec::with_capacity(view.actors().len());
    let tick = u64::from(view.snapshot.tick);
    for actor in view.actors() {
        if view.review.is_none() && view.game.mode == "first_person" && actor.kind == "player" {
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
        items.push(Item {
            key: format!("actor/{}", actor.id),
            shape: &actor.shape,
            asset: &actor.asset,
            color: color(&actor.color),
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
                items.push(part(&prefix, p, spatial));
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
                items.push(part(&prefix, p, spatial));
            }
        }
    }
    items
}

// Preserve GLB scene roots and mesh/material handles as transforms and particle colors change.
pub(super) fn refresh(
    view: Res<View>,
    mut graphics: ResMut<Graphics>,
    mut commands: Commands,
    server: Res<AssetServer>,
    mut flat: ResMut<Assets<ColorMaterial>>,
    mut solid: ResMut<Assets<StandardMaterial>>,
) {
    if !view.is_changed() {
        return;
    }
    let mut old = std::mem::take(&mut graphics.live);
    for item in items(&view) {
        if old.get(&item.key).is_some_and(|b| b.asset != item.asset)
            && let Some(body) = old.remove(&item.key)
        {
            commands.entity(body.entity).despawn();
        }
        if let Some(mut body) = old.remove(&item.key) {
            commands.entity(body.entity).insert(item.pose);
            if body.color != item.color {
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
                    Surface::Model => {}
                }
            }
            graphics.live.insert(item.key, body);
            continue;
        }
        let asset = view.game.assets.iter().find(|a| a.id == item.asset);
        let mesh = graphics
            .meshes
            .get(item.shape)
            .unwrap_or(&graphics.meshes["box"])
            .clone();
        let mut entity = commands.spawn(item.pose);
        let surface = if let Some(model) = asset.filter(|a| a.kind == "model" && view.spatial()) {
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
        };
        graphics.live.insert(item.key, body);
    }
    for body in old.into_values() {
        commands.entity(body.entity).despawn();
    }
}
