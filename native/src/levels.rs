use serde::{Deserialize, Serialize};

use crate::assets::FACTORY_LEVELS_JSON;
use crate::constants::{is_boss_tile, CEIL_TEXS, FLOOR_TEXS, MH, MW, TRACK_IDS};
use crate::math::clamp;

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
    pub grid: Vec<String>,
}

impl LevelDef {
    pub fn goal_enum(&self) -> ExitGoal {
        goal_of(self)
    }

    pub fn level_key(&self) -> String {
        format!(
            "{}~{}~{}~{}~{}~{}~{}~{}~{}",
            self.name,
            self.ceil_h,
            self.sub,
            self.floor,
            self.ceil,
            self.goal_enum().as_str(),
            self.boss_key,
            self.music,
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
        || lvl.grid.iter().any(|r| r.chars().any(is_boss_tile));
    if has_boss {
        ExitGoal::Boss
    } else {
        ExitGoal::None
    }
}

pub fn pad_grid(grid: &[String]) -> Vec<String> {
    let mut rows = Vec::with_capacity(MH);
    for y in 0..MH {
        let src = grid.get(y).map(|s| s.as_str()).unwrap_or("");
        let mut chars: Vec<char> = src.chars().take(MW).collect();
        while chars.len() < MW {
            chars.push('.');
        }
        rows.push(chars.into_iter().collect());
    }
    rows
}

/// A safe copy of a level definition (fields from `base` fill any gaps), or None if unusable.
pub fn clean_level(raw: &serde_json::Value, base: &LevelDef) -> Option<LevelDef> {
    let obj = raw.as_object()?;
    let grid_arr = obj.get("grid")?.as_array()?;
    if grid_arr.len() != MH {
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
        grid,
    })
}
