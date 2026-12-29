use serde::{Deserialize, Serialize};

use crate::assets::FACTORY_LEVELS_JSON;
use crate::constants::{is_boss_tile, CEIL_TEXS, FLOOR_TEXS, MAX_MAP, MIN_MAP, MW, TRACK_IDS};
use crate::math::clamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelDef {
    pub name: String,
    #[serde(rename = "ceilH")]
    pub ceil_h: f32,
    #[serde(default)]
    pub sub: String,
    pub floor: String,
    pub ceil: String,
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
            "{}~{}~{}~{}~{}~{}~{}~{}~{}~{}",
            self.name,
            self.ceil_h,
            self.sub,
            self.floor,
            self.ceil,
            self.goal_enum().as_str(),
            self.boss_key,
            self.music,
            tr_json,
            self.grid.join("|")
        )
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
            tr.msg = tr.msg.chars().take(80).collect();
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
            serde_json::Value::String(s) => s.clone(),
            _ => String::new(),
        })
        .collect();
    let grid = pad_grid(&grid_raw);
    let (gw, gh) = grid_dims(&grid);
    let triggers = sanitize_triggers(obj.get("triggers"), gw, gh);

    let name = match obj.get("name").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s.chars().take(40).collect(),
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
        Some(s) => s.chars().take(80).collect(),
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
                goal: None,
                boss: legacy_boss,
                boss_key: false,
                music: String::new(),
                triggers: triggers.clone(),
                grid: grid.clone(),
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
        goal: Some(goal.as_str().to_string()),
        boss: None,
        boss_key,
        music,
        triggers,
        grid,
    })
}
