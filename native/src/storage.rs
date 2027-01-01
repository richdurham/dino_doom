#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::constants::{BEHIND_BACK, BEHIND_BACK_MAX, BEHIND_BACK_MIN, SENS};
use crate::levels::{clean_level, LevelDef};
use crate::math::clamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindAction {
    MoveForward,
    MoveBack,
    StrafeLeft,
    StrafeRight,
    TurnLeft,
    TurnRight,
    Claw,
    Bite,
    Roar,
    ToggleView,
    Pause,
    ToggleMusic,
}

impl BindAction {
    pub const ALL: [BindAction; 12] = [
        BindAction::MoveForward,
        BindAction::MoveBack,
        BindAction::StrafeLeft,
        BindAction::StrafeRight,
        BindAction::TurnLeft,
        BindAction::TurnRight,
        BindAction::Claw,
        BindAction::Bite,
        BindAction::Roar,
        BindAction::ToggleView,
        BindAction::Pause,
        BindAction::ToggleMusic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BindAction::MoveForward => "Move Forward",
            BindAction::MoveBack => "Move Back",
            BindAction::StrafeLeft => "Strafe Left",
            BindAction::StrafeRight => "Strafe Right",
            BindAction::TurnLeft => "Turn Left",
            BindAction::TurnRight => "Turn Right",
            BindAction::Claw => "Claw (fast)",
            BindAction::Bite => "Bite (heavy)",
            BindAction::Roar => "Roar",
            BindAction::ToggleView => "Change View",
            BindAction::Pause => "Pause",
            BindAction::ToggleMusic => "Toggle Music",
        }
    }

    pub fn default_key(self) -> &'static str {
        match self {
            BindAction::MoveForward => "W",
            BindAction::MoveBack => "S",
            BindAction::StrafeLeft => "A",
            BindAction::StrafeRight => "D",
            BindAction::TurnLeft => "Q",
            BindAction::TurnRight => "E",
            BindAction::Claw => "Shift",
            BindAction::Bite => "Space",
            BindAction::Roar => "R",
            BindAction::ToggleView => "V",
            BindAction::Pause => "P",
            BindAction::ToggleMusic => "M",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyBindings {
    pub move_forward: String,
    pub move_back: String,
    pub strafe_left: String,
    pub strafe_right: String,
    pub turn_left: String,
    pub turn_right: String,
    pub claw: String,
    pub bite: String,
    pub roar: String,
    pub toggle_view: String,
    pub pause: String,
    pub toggle_music: String,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            move_forward: BindAction::MoveForward.default_key().to_string(),
            move_back: BindAction::MoveBack.default_key().to_string(),
            strafe_left: BindAction::StrafeLeft.default_key().to_string(),
            strafe_right: BindAction::StrafeRight.default_key().to_string(),
            turn_left: BindAction::TurnLeft.default_key().to_string(),
            turn_right: BindAction::TurnRight.default_key().to_string(),
            claw: BindAction::Claw.default_key().to_string(),
            bite: BindAction::Bite.default_key().to_string(),
            roar: BindAction::Roar.default_key().to_string(),
            toggle_view: BindAction::ToggleView.default_key().to_string(),
            pause: BindAction::Pause.default_key().to_string(),
            toggle_music: BindAction::ToggleMusic.default_key().to_string(),
        }
    }
}

impl KeyBindings {
    pub fn get(&self, a: BindAction) -> &str {
        match a {
            BindAction::MoveForward => &self.move_forward,
            BindAction::MoveBack => &self.move_back,
            BindAction::StrafeLeft => &self.strafe_left,
            BindAction::StrafeRight => &self.strafe_right,
            BindAction::TurnLeft => &self.turn_left,
            BindAction::TurnRight => &self.turn_right,
            BindAction::Claw => &self.claw,
            BindAction::Bite => &self.bite,
            BindAction::Roar => &self.roar,
            BindAction::ToggleView => &self.toggle_view,
            BindAction::Pause => &self.pause,
            BindAction::ToggleMusic => &self.toggle_music,
        }
    }

    pub fn get_mut(&mut self, a: BindAction) -> &mut String {
        match a {
            BindAction::MoveForward => &mut self.move_forward,
            BindAction::MoveBack => &mut self.move_back,
            BindAction::StrafeLeft => &mut self.strafe_left,
            BindAction::StrafeRight => &mut self.strafe_right,
            BindAction::TurnLeft => &mut self.turn_left,
            BindAction::TurnRight => &mut self.turn_right,
            BindAction::Claw => &mut self.claw,
            BindAction::Bite => &mut self.bite,
            BindAction::Roar => &mut self.roar,
            BindAction::ToggleView => &mut self.toggle_view,
            BindAction::Pause => &mut self.pause,
            BindAction::ToggleMusic => &mut self.toggle_music,
        }
    }

    pub fn normalize_key(key: &str) -> String {
        let trimmed = key.trim();
        if trimmed.eq_ignore_ascii_case("LShift")
            || trimmed.eq_ignore_ascii_case("RShift")
            || trimmed.eq_ignore_ascii_case("Shift")
        {
            "Shift".to_string()
        } else {
            trimmed.to_string()
        }
    }

    pub fn matches_key(&self, action: BindAction, key_name: &str) -> bool {
        let bound = Self::normalize_key(self.get(action));
        let pressed = Self::normalize_key(key_name);
        bound.eq_ignore_ascii_case(&pressed)
    }

    pub fn set_or_swap(&mut self, action: BindAction, new_key: String) {
        let normalized = Self::normalize_key(&new_key);
        if normalized.is_empty() {
            return;
        }
        let prev = Self::normalize_key(self.get(action));
        if prev.eq_ignore_ascii_case(&normalized) {
            return;
        }
        let conflict = BindAction::ALL.into_iter().find(|&other| {
            other != action && Self::normalize_key(self.get(other)).eq_ignore_ascii_case(&normalized)
        });
        if let Some(other) = conflict {
            *self.get_mut(other) = prev;
        }
        *self.get_mut(action) = normalized;
    }

    pub fn is_bound(&self, key_name: &str) -> bool {
        let needle = Self::normalize_key(key_name);
        BindAction::ALL
            .into_iter()
            .any(|a| Self::normalize_key(self.get(a)).eq_ignore_ascii_case(&needle))
    }

    pub fn reset_defaults(&mut self) {
        *self = Self::default();
    }

    pub fn sanitize(&mut self) {
        for a in BindAction::ALL {
            let norm = Self::normalize_key(self.get(a));
            if norm.is_empty() {
                *self.get_mut(a) = a.default_key().to_string();
            } else {
                *self.get_mut(a) = norm;
            }
        }
    }

    pub fn display_key(key: &str) -> String {
        match key {
            "Shift" | "LShift" | "RShift" => "Shift".to_string(),
            "LCtrl" => "L Ctrl".to_string(),
            "RCtrl" => "R Ctrl".to_string(),
            "LAlt" => "L Alt".to_string(),
            "RAlt" => "R Alt".to_string(),
            "Return" => "Enter".to_string(),
            "PageUp" => "PgUp".to_string(),
            "PageDown" => "PgDn".to_string(),
            "Backquote" => "`".to_string(),
            "LeftBracket" => "[".to_string(),
            "RightBracket" => "]".to_string(),
            "Backslash" => "\\".to_string(),
            "Semicolon" => ";".to_string(),
            "Quote" => "'".to_string(),
            "Comma" => ",".to_string(),
            "Period" => ".".to_string(),
            "Slash" => "/".to_string(),
            "Minus" => "-".to_string(),
            "Equals" => "=".to_string(),
            other => other.to_string(),
        }
    }
}

pub fn rank_tier(rank: &str) -> u8 {
    match rank {
        "S" => 5,
        "A" => 4,
        "B" => 3,
        "C" => 2,
        "D" => 1,
        _ => 0,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloorBest {
    pub score: u32,
    pub rank: String,
}

fn default_saved_max_roars() -> i32 {
    1
}

fn default_saved_max_hp() -> f32 {
    60.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedRun {
    pub floor: usize,
    pub score: u32,
    pub roars: i32,
    #[serde(default = "default_saved_max_roars")]
    pub max_roars: i32,
    #[serde(default = "default_saved_max_hp")]
    pub max_hp: f32,
    pub easy: bool,
    #[serde(default)]
    pub run_floors: Vec<Option<FloorBest>>,
}

fn default_behind_dist() -> f32 {
    BEHIND_BACK
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehindCamMode {
    #[default]
    SpringArm,
    SteadyArm,
    Translucent,
    Peephole,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub music: bool,
    pub sfx: bool,
    pub easy: bool,
    pub sens: f32,
    pub best: u32,
    pub invert: bool,
    #[serde(rename = "musicVol")]
    pub music_vol: f32,
    #[serde(rename = "sfxVol")]
    pub sfx_vol: f32,
    #[serde(rename = "padSens")]
    pub pad_sens: f32,
    pub rumble: bool,
    pub behind: bool,
    #[serde(default = "default_behind_dist", rename = "behindDist")]
    pub behind_dist: f32,
    #[serde(default, rename = "behindCamMode")]
    pub behind_cam_mode: BehindCamMode,
    pub fullscreen: bool,
    #[serde(rename = "checkUpdates")]
    pub check_updates: bool,
    pub keys: KeyBindings,
    #[serde(default, rename = "floorBest")]
    pub floor_best: Vec<FloorBest>,
    #[serde(default, rename = "unlockedFloor")]
    pub unlocked_floor: usize,
    #[serde(default, rename = "campaignCleared")]
    pub campaign_cleared: bool,
    pub run: Option<SavedRun>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            music: true,
            sfx: true,
            easy: false,
            sens: SENS,
            best: 0,
            invert: false,
            music_vol: 1.0,
            sfx_vol: 1.0,
            pad_sens: 1.0,
            rumble: true,
            behind: false,
            behind_dist: BEHIND_BACK,
            behind_cam_mode: BehindCamMode::SpringArm,
            fullscreen: false,
            check_updates: true,
            keys: KeyBindings::default(),
            floor_best: Vec::new(),
            unlocked_floor: 0,
            campaign_cleared: false,
            run: None,
        }
    }
}

const MAX_SAVE_BYTES: usize = 512 * 1024;

#[cfg(not(target_arch = "wasm32"))]
fn write_atomic(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_file_name(format!(
        "{}.tmp.{}",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("save"),
        std::process::id()
    ));
    let mut f = fs::File::create(&tmp)?;
    f.write_all(contents.as_bytes())?;
    let _ = f.sync_all();
    drop(f);
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e
    })
}

fn is_valid_rank(r: &str) -> bool {
    matches!(r, "S" | "A" | "B" | "C" | "D")
}

impl Settings {
    pub fn sanitize(&mut self, level_count: usize, max_roars: i32) {
        self.sens = clamp(self.sens, 0.0008, 0.009);
        self.music_vol = clamp(self.music_vol, 0.0, 1.0);
        self.sfx_vol = clamp(self.sfx_vol, 0.0, 1.0);
        self.pad_sens = clamp(self.pad_sens, 0.3, 2.5);
        self.behind_dist = clamp(self.behind_dist, BEHIND_BACK_MIN, BEHIND_BACK_MAX);
        self.keys.sanitize();
        if self.floor_best.len() < level_count {
            self.floor_best.resize(level_count, FloorBest::default());
        } else if self.floor_best.len() > level_count {
            self.floor_best.truncate(level_count);
        }
        let max_idx = level_count.saturating_sub(1);
        let mut unlocked = self.unlocked_floor.min(max_idx);
        for (i, b) in self.floor_best.iter_mut().enumerate() {
            if is_valid_rank(&b.rank) {
                unlocked = unlocked.max((i + 1).min(max_idx));
            } else {
                b.rank.clear();
            }
        }
        if self
            .floor_best
            .last()
            .is_some_and(|b| is_valid_rank(&b.rank))
        {
            self.campaign_cleared = true;
            unlocked = max_idx;
        }
        if let Some(ref mut g) = self.run {
            if g.floor == 0 || g.floor >= level_count {
                self.run = None;
            } else {
                unlocked = unlocked.max(g.floor);
                g.max_roars = g.max_roars.clamp(1, max_roars);
                g.roars = g.roars.clamp(0, g.max_roars);
                g.max_hp = if g.max_hp.is_finite() { g.max_hp.clamp(10.0, 500.0) } else { 60.0 };
                if g.run_floors.len() < level_count {
                    g.run_floors.resize(level_count, None);
                } else if g.run_floors.len() > level_count {
                    g.run_floors.truncate(level_count);
                }
            }
        }
        self.unlocked_floor = unlocked;
    }

    pub fn from_json_str(raw: &str, level_count: usize, max_roars: i32) -> Self {
        if raw.len() > MAX_SAVE_BYTES {
            let mut s = Settings::default();
            s.sanitize(level_count, max_roars);
            return s;
        }
        let mut s: Settings = match serde_json::from_str(raw) {
            Ok(parsed) => parsed,
            Err(_) => {
                let mut salvaged = Settings::default();
                if let Ok(serde_json::Value::Object(obj)) = serde_json::from_str::<serde_json::Value>(raw) {
                    if let Some(v) = obj.get("music").and_then(|v| v.as_bool()) { salvaged.music = v; }
                    if let Some(v) = obj.get("sfx").and_then(|v| v.as_bool()) { salvaged.sfx = v; }
                    if let Some(v) = obj.get("easy").and_then(|v| v.as_bool()) { salvaged.easy = v; }
                    if let Some(v) = obj.get("sens").and_then(|v| v.as_f64()) { salvaged.sens = v as f32; }
                    if let Some(v) = obj.get("best").and_then(|v| v.as_u64()) { salvaged.best = v.min(u32::MAX as u64) as u32; }
                    if let Some(v) = obj.get("invert").and_then(|v| v.as_bool()) { salvaged.invert = v; }
                    if let Some(v) = obj.get("musicVol").and_then(|v| v.as_f64()) { salvaged.music_vol = v as f32; }
                    if let Some(v) = obj.get("sfxVol").and_then(|v| v.as_f64()) { salvaged.sfx_vol = v as f32; }
                    if let Some(v) = obj.get("padSens").and_then(|v| v.as_f64()) { salvaged.pad_sens = v as f32; }
                    if let Some(v) = obj.get("rumble").and_then(|v| v.as_bool()) { salvaged.rumble = v; }
                    if let Some(v) = obj.get("behind").and_then(|v| v.as_bool()) { salvaged.behind = v; }
                    if let Some(v) = obj.get("behindDist").and_then(|v| v.as_f64()) { salvaged.behind_dist = v as f32; }
                    if let Some(v) = obj.get("behindCamMode").and_then(|v| serde_json::from_value(v.clone()).ok()) { salvaged.behind_cam_mode = v; }
                    if let Some(v) = obj.get("fullscreen").and_then(|v| v.as_bool()) { salvaged.fullscreen = v; }
                    if let Some(v) = obj.get("checkUpdates").and_then(|v| v.as_bool()) { salvaged.check_updates = v; }
                    if let Some(v) = obj.get("keys").and_then(|v| serde_json::from_value(v.clone()).ok()) { salvaged.keys = v; }
                    if let Some(v) = obj.get("floorBest").and_then(|v| serde_json::from_value(v.clone()).ok()) { salvaged.floor_best = v; }
                    if let Some(v) = obj.get("unlockedFloor").and_then(|v| v.as_u64()) { salvaged.unlocked_floor = v as usize; }
                    if let Some(v) = obj.get("campaignCleared").and_then(|v| v.as_bool()) { salvaged.campaign_cleared = v; }
                    if let Some(v) = obj.get("run").and_then(|v| serde_json::from_value(v.clone()).ok()) { salvaged.run = v; }
                }
                salvaged
            }
        };
        s.sanitize(level_count, max_roars);
        s
    }
}

static SETTINGS_DIRTY: AtomicBool = AtomicBool::new(false);
static LEVELS_DIRTY: AtomicBool = AtomicBool::new(false);

pub fn take_settings_dirty() -> bool {
    SETTINGS_DIRTY.swap(false, Ordering::Relaxed)
}

pub fn take_levels_dirty() -> bool {
    LEVELS_DIRTY.swap(false, Ordering::Relaxed)
}

pub fn load_custom_levels_from_str(raw: &str, levels: &mut [LevelDef], factory: &[LevelDef]) {
    if raw.len() > MAX_SAVE_BYTES {
        return;
    }
    let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };
    for (i, val) in arr.iter().enumerate() {
        if i >= levels.len() || i >= factory.len() || val.is_null() {
            continue;
        }
        if let Some(c) = clean_level(val, &factory[i]) {
            if c != factory[i] {
                levels[i] = c;
            }
        }
    }
}

pub fn custom_levels_to_json(levels: &[LevelDef], factory: &[LevelDef]) -> Option<String> {
    let changed: Vec<Option<&LevelDef>> = levels
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if i < factory.len() && l == &factory[i] {
                None
            } else {
                Some(l)
            }
        })
        .collect();
    if changed.iter().all(|c| c.is_none()) {
        return None;
    }
    serde_json::to_string_pretty(&changed).ok()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("rex-rumble"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn exports_dir() -> Option<PathBuf> {
    config_dir().map(|d| d.join("exports"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_settings(level_count: usize, max_roars: i32) -> Settings {
    let Some(dir) = config_dir() else {
        return Settings::default();
    };
    let path = dir.join("settings.json");
    match fs::read_to_string(&path) {
        Ok(raw) => {
            if serde_json::from_str::<Settings>(&raw).is_err() {
                let _ = fs::copy(&path, dir.join("settings.json.corrupt"));
            }
            Settings::from_json_str(&raw, level_count, max_roars)
        }
        Err(_) => {
            let mut s = Settings::default();
            s.sanitize(level_count, max_roars);
            s
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn load_settings(level_count: usize, max_roars: i32) -> Settings {
    let mut s = Settings::default();
    s.sanitize(level_count, max_roars);
    s
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_settings(set: &Settings) {
    SETTINGS_DIRTY.store(true, Ordering::Relaxed);
    let Some(dir) = config_dir() else {
        return;
    };
    let _ = fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(set) {
        let _ = write_atomic(&dir.join("settings.json"), &json);
    }
}

#[cfg(target_arch = "wasm32")]
pub fn save_settings(_set: &Settings) {
    SETTINGS_DIRTY.store(true, Ordering::Relaxed);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_custom_levels(levels: &mut [LevelDef], factory: &[LevelDef]) {
    let Some(dir) = config_dir() else {
        return;
    };
    let path = dir.join("custom_levels.json");
    let Ok(raw) = fs::read_to_string(&path) else {
        return;
    };
    if serde_json::from_str::<serde_json::Value>(&raw).is_err() {
        let _ = fs::copy(&path, dir.join("custom_levels.json.corrupt"));
        return;
    }
    load_custom_levels_from_str(&raw, levels, factory);
}

#[cfg(target_arch = "wasm32")]
pub fn load_custom_levels(_levels: &mut [LevelDef], _factory: &[LevelDef]) {}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_custom_levels(levels: &[LevelDef], factory: &[LevelDef]) {
    LEVELS_DIRTY.store(true, Ordering::Relaxed);
    let Some(dir) = config_dir() else {
        return;
    };
    let path = dir.join("custom_levels.json");
    let Some(json) = custom_levels_to_json(levels, factory) else {
        let _ = fs::remove_file(path);
        return;
    };
    let _ = fs::create_dir_all(&dir);
    let _ = write_atomic(&path, &json);
}

#[cfg(target_arch = "wasm32")]
pub fn save_custom_levels(_levels: &[LevelDef], _factory: &[LevelDef]) {
    LEVELS_DIRTY.store(true, Ordering::Relaxed);
}
