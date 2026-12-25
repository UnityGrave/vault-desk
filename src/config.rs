//! Settings, in %APPDATA%\VaultDesk. Never in the vault, and never a key.
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    pub vault: String,
    /// 0 follows Windows, 1 light, 2 dark
    pub theme: i32,
    /// 0 purple, 1 teal, 2 red, 3 amber
    pub hue: i32,
    /// The drawn background: 0 plain, 1 night train, 2 lake, 3 city
    pub scene: i32,
    pub days: i32,
    pub cutoff: i32,
    pub past: bool,
    pub tasks: bool,
    pub private: bool,
    pub opacity: i32,
    /// 0 on the desktop behind other windows, 1 like a normal window, 2 always on top
    pub place: i32,
    pub locked: bool,
    pub widget: bool,
    /// Widget position and size in screen pixels
    pub geo: Option<(i32, i32, u32, u32)>,
    pub calendars: u8,
    /// Widget sections that are closed: "tasks", or "0" for today, "1" for tomorrow and so on
    pub folded: Vec<String>,
}
impl Default for Config {
    fn default() -> Self { Config { vault: String::new(), theme: 0, hue: 0, scene: 1, days: 2, cutoff: 6, past: false, tasks: true, private: false, opacity: 96, place: 0, locked: true, widget: true, geo: None, calendars: 0, folded: vec![] } }
}
impl Config {
    fn tidy(mut self) -> Self { self.theme = self.theme.clamp(0, 2); self.hue = self.hue.clamp(0, 3); self.scene = self.scene.clamp(0, 3); self.days = self.days.clamp(1, 7); self.cutoff = self.cutoff.clamp(0, 8); self.opacity = self.opacity.clamp(40, 100); self.place = self.place.clamp(0, 2); self.calendars = self.calendars.min(9); self }
    pub fn load() -> Self { fs::read_to_string(dir().join("settings.json")).ok().and_then(|s| serde_json::from_str::<Config>(&s).ok()).unwrap_or_default().tidy() }
    pub fn save(&self) {
        let d = dir(); let _ = fs::create_dir_all(&d);
        // Write beside it, then swap, so a crash never leaves half a file.
        let tmp = d.join("settings.tmp");
        if fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default()).is_ok() { let _ = fs::rename(tmp, d.join("settings.json")); }
    }
}
pub fn dir() -> PathBuf {
    #[cfg(feature = "testkit")]
    if let Some(d) = std::env::var_os("VAULTDESK_CONFIG") { return d.into(); }
    let base = if cfg!(windows) { std::env::var_os("APPDATA") } else { std::env::var_os("XDG_CONFIG_HOME").or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").into())) };
    PathBuf::from(base.unwrap_or_else(|| ".".into())).join("VaultDesk")
}
