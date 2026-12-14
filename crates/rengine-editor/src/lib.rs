pub mod api;
pub mod assets;
pub mod autopilot;
pub mod autoplay;
pub mod design;
pub mod edit;
pub mod evidence;
pub mod jobs;
#[cfg(feature = "render")]
pub mod launcher;
pub mod live_frame;
pub mod mcp;
pub mod model;
pub mod motion;
pub mod navigation;
pub mod package;
pub mod preview;
pub mod project;
pub mod provider;
pub mod saves;
pub mod sim;
pub mod space;
pub mod template;
pub mod terrain;
pub mod unity;
pub mod validate;
#[cfg(feature = "render")]
pub mod view;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn required<'a>(item: &'a serde_json::Value, key: &str) -> Result<&'a str> {
    item.get(key)
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("expected nonempty {key}").into())
}
pub fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}
