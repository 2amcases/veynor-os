//! Settings shared with the Python version: ~/.config/veynor-hand/settings.json.
//! Unknown keys are ignored and missing keys take these defaults.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vhand_proto::Side;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DeskProfile {
    pub pinch_on: f32,
    pub pinch_off: f32,
    pub wrist_y: f32,
}

impl DeskProfile {
    fn valid(self) -> bool {
        (0.06..=0.62).contains(&self.pinch_on)
            && self.pinch_off > self.pinch_on
            && self.pinch_off <= 0.85
            && (0.0..=1.0).contains(&self.wrist_y)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hand: String,
    pub one_hand: bool,
    pub short_reach: bool,
    pub sensitivity: f32,
    pub deadzone_px: f32,
    pub smooth_min_cutoff: f32,
    pub smooth_beta: f32,
    pub calibration: [f32; 4],
    pub pinch_on: f32,
    pub pinch_off: f32,
    pub left_desk: Option<DeskProfile>,
    pub right_desk: Option<DeskProfile>,
    pub volume_gesture: bool,
    pub media_gestures: bool,
    pub relative_pointer: bool,
    pub feedback_sounds: bool,
    pub window_snapping: bool,
    /// Opt-in: the pointer is pulled gently onto a nearby button or link (AT-SPI positions).
    pub target_snapping: bool,
    pub three_finger_workspace: bool,
    /// Phase 3 Holo desk: floating panels moved by hand. Off unless turned on.
    pub holo_mode: bool,
    /// Opt-in: a fast pinch-scroll keeps going briefly after release (bounded, stops on any input).
    pub momentum_scroll: bool,
    /// Opt-in: an open palm held above or below a middle band scrolls. Fights the pointer, so off.
    pub zone_scroll: bool,
    /// One learned hand shape and its allow-listed action (None = none recorded).
    pub custom_pose: Option<crate::custom::CustomPose>,
    /// Remapped system gestures: key (BIND_KEYS) -> action id (BIND_ACTIONS). Missing = default.
    pub bindings: std::collections::BTreeMap<String, String>,
    /// Per-app overrides, by lower-case X11 WM_CLASS: key (BIND_KEYS) -> action id, or "default"
    /// for the built-in gesture. Keys missing here fall back to `bindings`.
    pub app_profiles: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// Gestures switched off in Gesture Control (only names in SWITCHABLE count).
    pub disabled_gestures: Vec<String>,
    /// Pause by itself after this long with no hand in view (seconds).
    pub idle_pause_s: f64,
    /// Suggest a rest after the wrist has been raised this long (seconds).
    pub fatigue_s: f64,
    pub click_max_ms: f64,
    pub drag_start_px: f32,
    pub scroll_hold_ms: f64,
    pub scroll_px_per_tick: f32,
    pub palm_hold_ms: f64,
    pub fist_hold_ms: f64,
    pub swipe_min_speed: f32,
    pub swipe_min_dist: f32,
    pub zoom_step: f32,
    pub cooldown_ms: f64,
    pub direct_touch: bool,
    pub air_tap_depth: f32,
    pub air_tap_max_ms: f64,
    pub launcher_command: Vec<String>,
    pub workspace_next_keys: String,
    pub workspace_prev_keys: String,
    pub zoom_in_keys: String,
    pub zoom_out_keys: String,
    pub start_active: bool,
    /// UDP address the daemon listens on, and the only sender address it accepts.
    pub link_listen: String,
    pub link_sender: String,
}

impl Default for Settings {
    fn default() -> Self {
        let home = std::env::var("HOME").unwrap_or_default();
        Self {
            hand: "right".into(),
            one_hand: false,
            short_reach: false,
            // Steady by default: a small hand wobble should not jump the cursor or miss a click.
            // Gesture Control's slider calls set_pointer_sensitivity, which keeps these three in step.
            sensitivity: 0.55,
            deadzone_px: 4.11,
            smooth_min_cutoff: 2.17,
            smooth_beta: 0.041,
            calibration: [0.2, 0.15, 0.8, 0.75],
            pinch_on: 0.30,
            pinch_off: 0.45,
            left_desk: None,
            right_desk: None,
            volume_gesture: false,
            media_gestures: false,
            relative_pointer: false,
            feedback_sounds: false,
            window_snapping: false,
            target_snapping: false,
            three_finger_workspace: false,
            holo_mode: false,
            momentum_scroll: false,
            zone_scroll: false,
            custom_pose: None,
            bindings: Default::default(),
            app_profiles: Default::default(),
            disabled_gestures: Vec::new(),
            idle_pause_s: 300.0,
            fatigue_s: 120.0,
            click_max_ms: 350.0,
            drag_start_px: 28.0,
            scroll_hold_ms: 450.0,
            scroll_px_per_tick: 24.0,
            palm_hold_ms: 1000.0,
            fist_hold_ms: 1200.0,
            swipe_min_speed: 2.2,
            swipe_min_dist: 0.9,
            zoom_step: 0.12,
            cooldown_ms: 800.0,
            direct_touch: false,
            air_tap_depth: 0.35,
            air_tap_max_ms: 350.0,
            launcher_command: vec![format!("{home}/.local/bin/veynor-workspace"), "search".into()],
            workspace_next_keys: "ctrl+alt+Right".into(),
            workspace_prev_keys: "ctrl+alt+Left".into(),
            zoom_in_keys: "ctrl+plus".into(),
            zoom_out_keys: "ctrl+minus".into(),
            start_active: false,
            link_listen: "0.0.0.0:5005".into(),
            link_sender: "192.168.64.1".into(),
        }
    }
}

pub fn dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config"))
        .join("veynor-hand")
}

pub fn load() -> Settings {
    let mut s: Settings = std::fs::read_to_string(dir().join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    // The slider position is what you chose; the feel always comes from the current curve,
    // so older saved dead-zone and smoothing numbers cannot keep the pointer slow.
    s.set_pointer_sensitivity(s.sensitivity);
    s
}

impl Settings {
    pub fn preferred_hand(&self) -> &'static str {
        match self.hand.as_str() {
            "left" => "left",
            "right" => "right",
            _ => "auto",
        }
    }

    pub fn reach_scale(&self) -> f32 {
        if self.short_reach { 0.75 } else { 1.0 }
    }

    pub fn pointer_gain(&self) -> f32 {
        self.sensitivity / self.reach_scale()
    }

    pub fn scroll_step(&self) -> f32 {
        self.scroll_px_per_tick * self.reach_scale()
    }

    pub fn desk_profile(&self, side: Side) -> Option<DeskProfile> {
        let profile = match side {
            Side::Left => self.left_desk,
            Side::Right => self.right_desk,
        };
        profile.filter(|p| p.valid())
    }

    pub fn pinch_limits(&self, side: Side) -> (f32, f32) {
        self.desk_profile(side).map_or((self.pinch_on, self.pinch_off), |p| (p.pinch_on, p.pinch_off))
    }

    pub fn set_desk_profile(&mut self, side: Side, profile: DeskProfile) {
        match side {
            Side::Left => self.left_desk = Some(profile),
            Side::Right => self.right_desk = Some(profile),
        }
    }

    /// One knob for the pointer. Lower is steadier (less gain, more smoothing, a wider dead zone).
    /// 0.35 is the calm end, 1.25 is the quick end. The slider in Gesture Control sends this.
    pub fn set_pointer_sensitivity(&mut self, value: f32) {
        let s = value.clamp(0.35, 1.25);
        let t = (s - 0.35) / 0.90;
        self.sensitivity = s;
        // Retuned 2026-12-14: the old curve (dead zone up to 14 px, 0.5-1.6 Hz) felt very laggy.
        self.deadzone_px = 5.0 - 4.0 * t;
        self.smooth_min_cutoff = 1.5 + 3.0 * t;
        self.smooth_beta = 0.03 + 0.05 * t;
    }
}

/// Saves only the calibration box, keeping every other key in the file (the Python app shares it).
pub fn save_calibration(cal: [f32; 4]) -> std::io::Result<()> {
    let path = dir().join("settings.json");
    let mut value: serde_json::Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::json!({}));
    value["calibration"] = serde_json::json!(cal);
    std::fs::create_dir_all(dir())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&value).unwrap())?;
    std::fs::rename(tmp, path)
}

/// Saves the pointer-feel keys the slider owns. Calibration and every other key stay as they are.
pub fn save_pointer(settings: &Settings) -> std::io::Result<()> {
    let path = dir().join("settings.json");
    let mut value: serde_json::Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::json!({}));
    value["sensitivity"] = serde_json::json!(settings.sensitivity);
    value["deadzone_px"] = serde_json::json!(settings.deadzone_px);
    value["smooth_min_cutoff"] = serde_json::json!(settings.smooth_min_cutoff);
    std::fs::create_dir_all(dir())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&value).unwrap())?;
    std::fs::rename(tmp, path)
}


// Preserve the settings and any profile already saved for the other hand.
pub fn save_desk_profile(side: Side, profile: DeskProfile) -> std::io::Result<()> {
    let key = match side { Side::Left => "left_desk", Side::Right => "right_desk" };
    save_setting(key, serde_json::json!(profile))
}

pub fn save_volume_gesture(enabled: bool) -> std::io::Result<()> {
    save_setting("volume_gesture", serde_json::json!(enabled))
}

pub fn save_media_gestures(enabled: bool) -> std::io::Result<()> {
    save_setting("media_gestures", serde_json::json!(enabled))
}

/// Gestures that may be switched off. Pointer, fist pause and calibration always stay on.
pub const SWITCHABLE: &[&str] = &["pinch", "zoom", "swipe", "airtap", "search", "media", "zonescroll", "custom"];

pub fn save_disabled_gestures(list: &[String]) -> std::io::Result<()> {
    save_setting("disabled_gestures", serde_json::json!(list))
}

/// System gestures that may be pointed at another action (discrete ones only; never clicks or drags).
/// The first three are the original keys; saved assignments for them keep working.
pub const BIND_KEYS: &[&str] = &[
    "search", "swipe-right", "swipe-left", "workspace-swipe-right", "workspace-swipe-left",
    "media-play-pause", "media-next", "media-previous", "zoom-in", "zoom-out",
];
/// Actions a custom (learned) gesture may run. Unchanged so learned gestures keep their list.
pub const BIND_ACTIONS: &[&str] = &[
    "default", "nothing", "search", "workspace-next", "workspace-prev", "show-desktop", "play-pause", "next-track", "previous-track",
];
/// Every action a remapped gesture may run. Navigation and media only: nothing deletes, sends,
/// buys or confirms, and there are no shell commands or free-form key sequences.
pub const REMAP_ACTIONS: &[&str] = &[
    "default", "nothing", "search", "workspace-next", "workspace-prev", "show-desktop", "play-pause", "next-track", "previous-track",
    "zoom-in", "zoom-out",
];
/// Two-hand zoom repeats while the hands move, so it may only zoom (either way) or do nothing.
const ZOOM_ACTIONS: &[&str] = &["default", "nothing", "zoom-in", "zoom-out"];

/// True if `key` may be pointed at `action`.
pub fn action_allowed(key: &str, action: &str) -> bool {
    if !BIND_KEYS.contains(&key) {
        return false;
    }
    if key.starts_with("zoom-") { ZOOM_ACTIONS.contains(&action) } else { REMAP_ACTIONS.contains(&action) }
}

/// Most apps that may have their own profile.
pub const MAX_APP_PROFILES: usize = 32;

/// A WM_CLASS as profiles store it: lower case, 1 to 64 of a-z 0-9 . _ -. Anything else has no
/// profile (the global bindings apply).
pub fn app_class(raw: &str) -> Option<String> {
    let class = raw.trim().to_ascii_lowercase();
    let ok = !class.is_empty() && class.len() <= 64
        && class.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'));
    ok.then_some(class)
}

pub fn save_app_profiles(
    profiles: &std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
) -> std::io::Result<()> {
    save_setting("app_profiles", serde_json::json!(profiles))
}

pub fn save_bindings(bindings: &std::collections::BTreeMap<String, String>) -> std::io::Result<()> {
    save_setting("bindings", serde_json::json!(bindings))
}

pub fn save_custom_pose(pose: &Option<crate::custom::CustomPose>) -> std::io::Result<()> {
    save_setting("custom_pose", serde_json::json!(pose))
}

pub fn save_preferred_hand(hand: &str) -> std::io::Result<()> {
    save_setting("hand", serde_json::json!(hand))
}

pub fn save_flag(key: &str, enabled: bool) -> std::io::Result<()> {
    save_setting(key, serde_json::json!(enabled))
}

pub fn save_holo_mode(enabled: bool) -> std::io::Result<()> {
    save_setting("holo_mode", serde_json::json!(enabled))
}

pub fn save_relative_pointer(enabled: bool) -> std::io::Result<()> {
    save_setting("relative_pointer", serde_json::json!(enabled))
}

fn save_setting(key: &str, item: serde_json::Value) -> std::io::Result<()> {
    let path = dir().join("settings.json");
    let mut value = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<serde_json::Value>(&text)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
        Err(err) => return Err(err),
    };
    let object = value.as_object_mut()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "expected a settings object"))?;
    object.insert(key.into(), item);
    std::fs::create_dir_all(dir())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&value)?)?;
    std::fs::rename(tmp, path)
}
