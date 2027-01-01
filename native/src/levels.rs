use serde::{Deserialize, Serialize};

use crate::assets::FACTORY_LEVELS_JSON;
use crate::constants::{
    floor_char_to_key, is_boss_tile, CEIL_TEXS, FLOOR_TEXS, MAX_MAP, MIN_MAP, MOOD_IDS, MW,
    TRACK_IDS,
};
use crate::math::clamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TriggerCond {
    #[default]
    ClearDinos,
    KillEnemy,
    AfterTrigger,
}

impl TriggerCond {
    pub const ALL: [TriggerCond; 3] = [
        TriggerCond::ClearDinos,
        TriggerCond::KillEnemy,
        TriggerCond::AfterTrigger,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            TriggerCond::ClearDinos => "Clear dinos",
            TriggerCond::KillEnemy => "Kill enemy",
            TriggerCond::AfterTrigger => "After trigger",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpawnAt {
    #[default]
    Tile,
    OnEnemy,
    NearPlayer,
}

impl SpawnAt {
    pub const ALL: [SpawnAt; 3] = [SpawnAt::Tile, SpawnAt::OnEnemy, SpawnAt::NearPlayer];

    pub const fn label(self) -> &'static str {
        match self {
            SpawnAt::Tile => "At tile",
            SpawnAt::OnEnemy => "On enemy",
            SpawnAt::NearPlayer => "Near player",
        }
    }
}

fn default_one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpawnTrigger {
    pub id: u32,
    pub cond: TriggerCond,
    #[serde(default)]
    pub target_x: usize,
    #[serde(default)]
    pub target_y: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_ch: Option<char>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_id: Option<u32>,
    #[serde(default)]
    pub delay: f32,
    pub spawn_ch: char,
    #[serde(default = "default_one")]
    pub count: u32,
    #[serde(default)]
    pub at: SpawnAt,
    #[serde(default)]
    pub spawn_x: usize,
    #[serde(default)]
    pub spawn_y: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub msg: String,
}

impl SpawnTrigger {
    pub fn default_new(id: u32, x: usize, y: usize) -> Self {
        Self {
            id,
            cond: TriggerCond::ClearDinos,
            target_x: x,
            target_y: y,
            target_ch: None,
            after_id: None,
            delay: 0.5,
            spawn_ch: 'r',
            count: 1,
            at: SpawnAt::Tile,
            spawn_x: x,
            spawn_y: y,
            msg: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ExitGoal {
    #[default]
    None,
    Boss,
    Dinos,
    Eggs,
}

impl ExitGoal {
    pub const ALL: [ExitGoal; 4] = [ExitGoal::None, ExitGoal::Boss, ExitGoal::Dinos, ExitGoal::Eggs];

    pub const fn as_str(self) -> &'static str {
        match self {
            ExitGoal::None => "none",
            ExitGoal::Boss => "boss",
            ExitGoal::Dinos => "dinos",
            ExitGoal::Eggs => "eggs",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            ExitGoal::None => "Always open",
            ExitGoal::Boss => "Defeat boss",
            ExitGoal::Dinos => "All dinos",
            ExitGoal::Eggs => "All eggs",
        }
    }

    pub const fn hint_text(self) -> &'static str {
        match self {
            ExitGoal::None => "",
            ExitGoal::Boss => "Defeat the boss to open the exit.",
            ExitGoal::Dinos => "Scare off every dino to open the exit.",
            ExitGoal::Eggs => "Find every egg to open the exit.",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<ExitGoal> {
        match s {
            "none" => Some(ExitGoal::None),
            "boss" => Some(ExitGoal::Boss),
            "dinos" => Some(ExitGoal::Dinos),
            "eggs" => Some(ExitGoal::Eggs),
            _ => None,
        }
    }
}

fn default_mood() -> String {
    "auto".to_string()
}

const MAX_LEVEL_IMPORT_BYTES: usize = 65_536;

fn strip_control(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

fn sanitize_grid_ch(ch: char) -> char {
    if crate::constants::ed_tile_info(ch).is_some() {
        ch
    } else {
        '.'
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelDef {
    pub name: String,
    #[serde(rename = "ceilH")]
    pub ceil_h: f32,
    #[serde(default)]
    pub sub: String,
    pub floor: String,
    pub ceil: String,
    #[serde(default = "default_mood")]
    pub mood: String,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub boss: Option<bool>,
    #[serde(rename = "bossKey", default)]
    pub boss_key: bool,
    pub music: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<SpawnTrigger>,
    pub grid: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub floors: Vec<String>,
}

impl LevelDef {
    pub fn goal_enum(&self) -> ExitGoal {
        goal_of(self)
    }

    pub fn dims(&self) -> (usize, usize) {
        grid_dims(&self.grid)
    }

    pub fn level_key(&self) -> String {
        let tr_json = serde_json::to_string(&self.triggers).unwrap_or_default();
        format!(
            "{}~{}~{}~{}~{}~{}~{}~{}~{}~{}~{}~{}",
            self.name,
            self.ceil_h,
            self.sub,
            self.floor,
            self.ceil,
            self.mood,
            self.goal_enum().as_str(),
            self.boss_key,
            self.music,
            tr_json,
            self.grid.join("|"),
            self.floors.join("|")
        )
    }
}

/// Resolve a level's effective biome mood preset strictly from explicit `lvl.mood` or
/// `lvl.floor` / `lvl.ceil` / water presence (never from floor index).
pub fn resolved_mood(lvl: &LevelDef) -> &'static str {
    let m = lvl.mood.as_str();
    if m != "auto" {
        if let Some(&preset) = MOOD_IDS.iter().find(|&&id| id == m) {
            return preset;
        }
    }
    if lvl.floor == "ash" {
        "magma"
    } else if lvl.floor == "plate" {
        "forge"
    } else if lvl.floor == "tile" || lvl.ceil == "temple" {
        "temple"
    } else if lvl.floor == "water" && lvl.ceil != "sky" {
        "bayou"
    } else if lvl.ceil == "sky"
        && (lvl.floor == "water" || lvl.grid.iter().any(|r| r.contains('D')))
    {
        "lake"
    } else if lvl.ceil == "cave" {
        "magma"
    } else {
        "canopy"
    }
}

pub fn load_factory_levels() -> Vec<LevelDef> {
    serde_json::from_str(FACTORY_LEVELS_JSON).expect("embedded levels.json must be valid")
}

pub fn track_ok(id: &str) -> bool {
    TRACK_IDS.contains(&id)
}

pub fn goal_of(lvl: &LevelDef) -> ExitGoal {
    if let Some(ref g) = lvl.goal {
        if let Some(parsed) = ExitGoal::from_str_opt(g) {
            return parsed;
        }
    }
    let has_boss = lvl.boss == Some(true)
        || lvl.grid.iter().any(|r| r.chars().any(is_boss_tile))
        || lvl.triggers.iter().any(|tr| is_boss_tile(tr.spawn_ch));
    if has_boss {
        ExitGoal::Boss
    } else {
        ExitGoal::None
    }
}

pub fn grid_dims(grid: &[String]) -> (usize, usize) {
    let h = grid.len().clamp(MIN_MAP, MAX_MAP);
    let max_w = grid.iter().map(|r| r.chars().count()).max().unwrap_or(MW);
    let w = max_w.clamp(MIN_MAP, MAX_MAP);
    (w, h)
}

pub fn pad_grid_to(grid: &[String], w: usize, h: usize) -> Vec<String> {
    let w = w.clamp(MIN_MAP, MAX_MAP);
    let h = h.clamp(MIN_MAP, MAX_MAP);
    let mut rows = Vec::with_capacity(h);
    for y in 0..h {
        let src = grid.get(y).map(|s| s.as_str()).unwrap_or("");
        let mut chars: Vec<char> = src.chars().take(w).collect();
        while chars.len() < w {
            chars.push('.');
        }
        rows.push(chars.into_iter().collect());
    }
    rows
}

pub fn pad_grid(grid: &[String]) -> Vec<String> {
    let (w, h) = grid_dims(grid);
    pad_grid_to(grid, w, h)
}

/// Normalize an optional per-tile floor surface override grid to `(w, h)`.
/// Returns an empty `Vec` if every cell is `'.'` (so unchanged levels stay compact).
pub fn normalize_floors(floors: &[String], w: usize, h: usize) -> Vec<String> {
    if floors.is_empty() {
        return Vec::new();
    }
    let w = w.clamp(MIN_MAP, MAX_MAP);
    let h = h.clamp(MIN_MAP, MAX_MAP);
    let mut any_override = false;
    let mut rows = Vec::with_capacity(h);
    for y in 0..h {
        let src = floors.get(y).map(|s| s.as_str()).unwrap_or("");
        let mut row = String::with_capacity(w);
        for ch in src.chars().take(w) {
            if floor_char_to_key(ch).is_some() {
                any_override = true;
                row.push(ch);
            } else {
                row.push('.');
            }
        }
        while row.chars().count() < w {
            row.push('.');
        }
        rows.push(row);
    }
    if any_override { rows } else { Vec::new() }
}

fn sanitize_triggers(val: Option<&serde_json::Value>, w: usize, h: usize) -> Vec<SpawnTrigger> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut used_ids = std::collections::HashSet::new();
    for item in arr.iter().take(16) {
        if let Ok(mut tr) = serde_json::from_value::<SpawnTrigger>(item.clone()) {
            if tr.id == 0 || !used_ids.insert(tr.id) {
                let mut next = 1u32;
                while used_ids.contains(&next) {
                    next += 1;
                }
                tr.id = next;
                used_ids.insert(next);
            }
            tr.target_x = tr.target_x.min(w.saturating_sub(1));
            tr.target_y = tr.target_y.min(h.saturating_sub(1));
            tr.spawn_x = tr.spawn_x.min(w.saturating_sub(1));
            tr.spawn_y = tr.spawn_y.min(h.saturating_sub(1));
            tr.delay = if tr.delay.is_finite() { clamp(tr.delay, 0.0, 15.0) } else { 0.5 };
            tr.count = tr.count.clamp(1, 8);
            tr.msg = strip_control(&tr.msg).chars().take(80).collect();
            if tr.cond != TriggerCond::AfterTrigger {
                tr.after_id = None;
            }
            if !matches!(
                tr.spawn_ch,
                'r' | 't' | 'p' | 'c' | 'b' | 'v' | 'C' | 'X' | 'S' | '$' | 'm' | 'k' | 's' | 'U' | 'H'
            ) {
                tr.spawn_ch = 'r';
            }
            out.push(tr);
        }
    }
    out
}

/// A safe copy of a level definition (fields from `base` fill any gaps), or None if unusable.
pub fn clean_level(raw: &serde_json::Value, base: &LevelDef) -> Option<LevelDef> {
    let obj = raw.as_object()?;
    let grid_arr = obj.get("grid")?.as_array()?;
    if grid_arr.len() < MIN_MAP || grid_arr.len() > MAX_MAP {
        return None;
    }
    let grid_raw: Vec<String> = grid_arr
        .iter()
        .map(|v| match v {
            serde_json::Value::String(s) => s.chars().map(sanitize_grid_ch).collect(),
            _ => String::new(),
        })
        .collect();
    let grid = pad_grid(&grid_raw);
    let (gw, gh) = grid_dims(&grid);
    let triggers = sanitize_triggers(obj.get("triggers"), gw, gh);
    let floors = obj
        .get("floors")
        .and_then(|v| v.as_array())
        .map(|arr| {
            let raw_rows: Vec<String> = arr
                .iter()
                .take(gh)
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect();
            normalize_floors(&raw_rows, gw, gh)
        })
        .unwrap_or_default();

    let name = match obj.get("name").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => {
            let cleaned: String = strip_control(s).chars().take(40).collect();
            if cleaned.trim().is_empty() { base.name.clone() } else { cleaned }
        }
        _ => base.name.clone(),
    };
    let ceil_h = obj
        .get("ceilH")
        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .map(|h| h as f32)
        .filter(|h| h.is_finite())
        .map(|h| clamp(h, 1.0, 4.0))
        .unwrap_or(base.ceil_h);
    let sub = match obj.get("sub").and_then(|v| v.as_str()) {
        Some(s) => strip_control(s).chars().take(80).collect(),
        None => base.sub.clone(),
    };
    let floor = obj
        .get("floor")
        .and_then(|v| v.as_str())
        .filter(|s| FLOOR_TEXS.contains(s))
        .map(|s| s.to_string())
        .unwrap_or_else(|| base.floor.clone());
    let ceil = obj
        .get("ceil")
        .and_then(|v| v.as_str())
        .filter(|s| CEIL_TEXS.contains(s))
        .map(|s| s.to_string())
        .unwrap_or_else(|| base.ceil.clone());
    let mood = obj
        .get("mood")
        .and_then(|v| v.as_str())
        .filter(|s| MOOD_IDS.contains(s))
        .map(|s| s.to_string())
        .unwrap_or_else(|| "auto".to_string());
    let goal = obj
        .get("goal")
        .and_then(|v| v.as_str())
        .and_then(ExitGoal::from_str_opt)
        .unwrap_or_else(|| {
            let legacy_boss = obj.get("boss").and_then(|v| v.as_bool()).or(base.boss);
            let tmp = LevelDef {
                name: String::new(),
                ceil_h: 1.0,
                sub: String::new(),
                floor: String::new(),
                ceil: String::new(),
                mood: default_mood(),
                goal: None,
                boss: legacy_boss,
                boss_key: false,
                music: String::new(),
                triggers: triggers.clone(),
                grid: grid.clone(),
                floors: Vec::new(),
            };
            goal_of(&tmp)
        });
    let boss_key = obj
        .get("bossKey")
        .and_then(|v| v.as_bool())
        .unwrap_or(base.boss_key);
    let music = obj
        .get("music")
        .and_then(|v| v.as_str())
        .filter(|s| track_ok(s))
        .map(|s| s.to_string())
        .unwrap_or_else(|| base.music.clone());

    Some(LevelDef {
        name,
        ceil_h,
        sub,
        floor,
        ceil,
        mood,
        goal: Some(goal.as_str().to_string()),
        boss: None,
        boss_key,
        music,
        triggers,
        grid,
        floors,
    })
}

pub const WEB_SHARE_BASE_URL: &str = "https://richdurham.github.io/dino_doom/";
const B64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i] as u32;
        let b1 = if i + 1 < input.len() { input[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64URL_ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64URL_ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if i + 1 < input.len() {
            out.push(B64URL_ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        }
        if i + 2 < input.len() {
            out.push(B64URL_ALPHABET[(triple & 0x3f) as usize] as char);
        }
        i += 3;
    }
    out
}

fn b64url_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'-' | b'+' => Some(62),
        b'_' | b'/' => Some(63),
        _ => None,
    }
}

fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    if input.len() > MAX_LEVEL_IMPORT_BYTES * 2 {
        return None;
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    if clean.is_empty() || clean.len() > MAX_LEVEL_IMPORT_BYTES || clean.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity((clean.len() * 3) / 4);
    let mut i = 0;
    while i < clean.len() {
        let v0 = b64url_val(clean[i])?;
        let v1 = b64url_val(clean[i + 1])?;
        let v2 = if i + 2 < clean.len() { b64url_val(clean[i + 2])? } else { 0 };
        let v3 = if i + 3 < clean.len() { b64url_val(clean[i + 3])? } else { 0 };
        let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((triple >> 16) & 0xff) as u8);
        if i + 2 < clean.len() {
            out.push(((triple >> 8) & 0xff) as u8);
        }
        if i + 3 < clean.len() {
            out.push((triple & 0xff) as u8);
        }
        i += 4;
    }
    Some(out)
}

fn rle_encode_grid(grid: &[String]) -> String {
    let mut out = String::new();
    for (ri, row) in grid.iter().enumerate() {
        if ri > 0 {
            out.push('/');
        }
        let chars: Vec<char> = row.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let ch = chars[i];
            let mut run = 1usize;
            if !ch.is_ascii_digit() && ch != '/' {
                while i + run < chars.len() && chars[i + run] == ch {
                    run += 1;
                }
            }
            if run >= 2 {
                out.push_str(&run.to_string());
                out.push(ch);
            } else {
                out.push(ch);
            }
            i += run;
        }
    }
    out
}

fn rle_decode_grid(encoded: &str, w: usize, h: usize) -> Option<Vec<String>> {
    if !(MIN_MAP..=MAX_MAP).contains(&w) || !(MIN_MAP..=MAX_MAP).contains(&h) {
        return None;
    }
    let parts: Vec<&str> = encoded.split('/').collect();
    if !(MIN_MAP..=MAX_MAP).contains(&parts.len()) {
        return None;
    }
    let mut rows = Vec::with_capacity(h);
    for row_str in parts.iter().take(h) {
        let mut row = String::with_capacity(w);
        let mut count = 0usize;
        for ch in row_str.chars() {
            if ch.is_ascii_digit() {
                count = (count * 10 + (ch as u8 - b'0') as usize).min(MAX_MAP);
            } else {
                let n = if count == 0 { 1 } else { count.min(MAX_MAP) };
                for _ in 0..n {
                    if row.chars().count() >= w {
                        break;
                    }
                    row.push(ch);
                }
                count = 0;
            }
        }
        while row.chars().count() < w {
            row.push('.');
        }
        rows.push(row);
    }
    while rows.len() < h {
        rows.push(".".repeat(w));
    }
    Some(rows)
}

/// Encode a level into a compact, URL-safe `REX1:...` share code.
pub fn encode_share_code(lvl: &LevelDef) -> String {
    let padded = pad_grid(&lvl.grid);
    let (w, h) = grid_dims(&padded);
    let mut map = serde_json::Map::new();
    map.insert("v".to_string(), serde_json::json!(1));
    map.insert("n".to_string(), serde_json::json!(lvl.name));
    if !lvl.sub.is_empty() {
        map.insert("s".to_string(), serde_json::json!(lvl.sub));
    }
    map.insert("f".to_string(), serde_json::json!(lvl.floor));
    map.insert("c".to_string(), serde_json::json!(lvl.ceil));
    let rounded_h = (lvl.ceil_h * 100.0).round() / 100.0;
    map.insert("h".to_string(), serde_json::json!(rounded_h));
    if lvl.mood != "auto" {
        map.insert("m".to_string(), serde_json::json!(lvl.mood));
    }
    let goal = lvl.goal_enum().as_str();
    if goal != "none" {
        map.insert("o".to_string(), serde_json::json!(goal));
    }
    if lvl.boss_key {
        map.insert("k".to_string(), serde_json::json!(true));
    }
    map.insert("u".to_string(), serde_json::json!(lvl.music));
    if !lvl.triggers.is_empty() {
        if let Ok(tv) = serde_json::to_value(&lvl.triggers) {
            map.insert("t".to_string(), tv);
        }
    }
    map.insert("w".to_string(), serde_json::json!(w));
    map.insert("r".to_string(), serde_json::json!(h));
    map.insert("g".to_string(), serde_json::json!(rle_encode_grid(&padded)));
    let norm_floors = normalize_floors(&lvl.floors, w, h);
    if !norm_floors.is_empty() {
        map.insert("fl".to_string(), serde_json::json!(rle_encode_grid(&norm_floors)));
    }
    let json = serde_json::to_string(&serde_json::Value::Object(map)).unwrap_or_default();
    format!("REX1:{}", b64url_encode(json.as_bytes()))
}

/// Build a playable GitHub Pages share URL containing the compact `REX1:` code.
pub fn make_share_url(lvl: &LevelDef) -> String {
    format!("{WEB_SHARE_BASE_URL}?level={}", encode_share_code(lvl))
}

/// Decode a `REX1:` share code (also accepts full share URLs or wrapped text containing `REX1:`).
pub fn decode_share_code(raw: &str, base: &LevelDef) -> Option<LevelDef> {
    if raw.len() > MAX_LEVEL_IMPORT_BYTES * 2 {
        return None;
    }
    let start = raw.find("REX1:")?;
    let tail = &raw[start + 5..];
    // Stop at URL query/fragment delimiters so pasted URLs parse cleanly.
    let end = tail.find(['&', '#']).unwrap_or(tail.len());
    if end > MAX_LEVEL_IMPORT_BYTES {
        return None;
    }
    let payload_str: String = tail[..end]
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let bytes = b64url_decode(&payload_str)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let obj = val.as_object()?;
    if obj.get("v").and_then(|v| v.as_u64()) != Some(1) {
        return None;
    }
    let w = usize::try_from(obj.get("w").and_then(|v| v.as_u64())?).ok()?;
    let h = usize::try_from(obj.get("r").and_then(|v| v.as_u64())?).ok()?;
    let g_str = obj.get("g").and_then(|v| v.as_str())?;
    let grid = rle_decode_grid(g_str, w, h)?;

    let mut std_obj = serde_json::Map::new();
    std_obj.insert("grid".to_string(), serde_json::json!(grid));
    if let Some(v) = obj.get("n") {
        std_obj.insert("name".to_string(), v.clone());
    }
    if let Some(v) = obj.get("s") {
        std_obj.insert("sub".to_string(), v.clone());
    } else {
        std_obj.insert("sub".to_string(), serde_json::json!(""));
    }
    if let Some(v) = obj.get("f") {
        std_obj.insert("floor".to_string(), v.clone());
    }
    if let Some(v) = obj.get("c") {
        std_obj.insert("ceil".to_string(), v.clone());
    }
    if let Some(v) = obj.get("h") {
        std_obj.insert("ceilH".to_string(), v.clone());
    }
    if let Some(v) = obj.get("m") {
        std_obj.insert("mood".to_string(), v.clone());
    } else {
        std_obj.insert("mood".to_string(), serde_json::json!("auto"));
    }
    if let Some(v) = obj.get("o") {
        std_obj.insert("goal".to_string(), v.clone());
    } else {
        std_obj.insert("goal".to_string(), serde_json::json!("none"));
    }
    if let Some(v) = obj.get("k") {
        std_obj.insert("bossKey".to_string(), v.clone());
    } else {
        std_obj.insert("bossKey".to_string(), serde_json::json!(false));
    }
    if let Some(v) = obj.get("u") {
        std_obj.insert("music".to_string(), v.clone());
    }
    if let Some(v) = obj.get("t") {
        std_obj.insert("triggers".to_string(), v.clone());
    } else {
        std_obj.insert("triggers".to_string(), serde_json::json!([]));
    }
    if let Some(fl_str) = obj.get("fl").and_then(|v| v.as_str()) {
        if let Some(fl_grid) = rle_decode_grid(fl_str, w, h) {
            std_obj.insert("floors".to_string(), serde_json::json!(fl_grid));
        }
    }
    clean_level(&serde_json::Value::Object(std_obj), base)
}

/// Unified level importer accepting `REX1:` codes, share URLs, level JSON objects,
/// JSON grid arrays, or raw 16..32 ASCII grid lines.
pub fn parse_import_level(raw: &str, base: &LevelDef) -> Option<LevelDef> {
    if raw.len() > MAX_LEVEL_IMPORT_BYTES * 2 {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("REX1:") {
        return decode_share_code(trimmed, base);
    }
    if trimmed.len() > MAX_LEVEL_IMPORT_BYTES {
        return None;
    }
    match serde_json::from_str::<serde_json::Value>(trimmed) {
        Ok(serde_json::Value::Array(arr)) if (MIN_MAP..=MAX_MAP).contains(&arr.len()) => {
            let mut obj = serde_json::Map::new();
            obj.insert("grid".to_string(), serde_json::Value::Array(arr));
            obj.insert("floors".to_string(), serde_json::json!([]));
            obj.insert("triggers".to_string(), serde_json::json!([]));
            clean_level(&serde_json::Value::Object(obj), base)
        }
        Ok(val) => clean_level(&val, base),
        Err(_) => {
            let lines: Vec<String> = trimmed
                .lines()
                .map(|l| {
                    l.trim()
                        .trim_matches(|c| c == '"' || c == '\'' || c == ',')
                        .to_string()
                })
                .filter(|l| !l.is_empty())
                .collect();
            if (MIN_MAP..=MAX_MAP).contains(&lines.len()) {
                let mut obj = serde_json::Map::new();
                obj.insert("grid".to_string(), serde_json::json!(lines));
                obj.insert("floors".to_string(), serde_json::json!([]));
                obj.insert("triggers".to_string(), serde_json::json!([]));
                clean_level(&serde_json::Value::Object(obj), base)
            } else {
                None
            }
        }
    }
}
