use super::*;
use crate::sim::Action;

// Mono, signed 16-bit PCM. A short attack and release keep note boundaries quiet.
fn note(hz: f32, duration: u32) -> Vec<u8> {
    const RATE: u32 = 24_000;
    let count = duration * (RATE / sim::HZ);
    let length = count * 2;
    let mut bytes = Vec::with_capacity((length + 44) as usize);
    bytes.extend(b"RIFF");
    bytes.extend((36 + length).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(length.to_le_bytes());
    for i in 0..count {
        let t = i as f32 / RATE as f32;
        let phase = std::f32::consts::TAU * hz * t;
        let fade = (t * 150.).min(1.) * ((count - 1 - i) as f32 / 850.).min(1.);
        let amplitude = fade * (-3.2 * t).exp() * (phase.sin() + 0.22 * (2. * phase).sin());
        bytes.extend(((amplitude * 6600.) as i16).to_le_bytes());
    }
    bytes
}

pub(super) fn play(
    mut commands: Commands,
    mut session: ResMut<Session>,
    mut view: ResMut<View>,
    server: Res<AssetServer>,
    mut sounds: ResMut<Assets<AudioSource>>,
    mut cache: Local<BTreeMap<(u32, u32), Handle<AudioSource>>>,
) {
    for cue in session.simulation.take_audio() {
        let asset = match cue {
            Action::Tone { hz, duration } => {
                view.access.hear("tone");
                let key = (hz.to_bits(), duration);
                if let Some(handle) = cache.get(&key) {
                    handle.clone()
                } else {
                    let handle = sounds.add(AudioSource {
                        bytes: note(hz, duration).into(),
                    });
                    if cache.len() < 64 {
                        cache.insert(key, handle.clone());
                    }
                    handle
                }
            }
            Action::Sound { id } => {
                let Some(asset) = view
                    .game
                    .assets
                    .iter()
                    .find(|a| a.id == id && a.kind == "audio")
                else {
                    continue;
                };
                let handle = server.load(asset.path.clone());
                view.access.hear(&id);
                handle
            }
            _ => continue,
        };
        commands.spawn((AudioPlayer::new(asset), PlaybackSettings::DESPAWN));
    }
}

#[test]
fn generated_note_decodes_to_requested_length() {
    use bevy::audio::Decodable;
    let source = AudioSource {
        bytes: note(440., 30).into(),
    };
    let samples: Vec<_> = source.decoder().collect();
    assert_eq!(samples.len(), 12000);
    assert_eq!(samples[0], 0.);
    assert_eq!(samples.last().copied(), Some(0.));
    assert!(samples.iter().any(|s| *s > 0.1));
}
