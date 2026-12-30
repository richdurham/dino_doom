use std::f32::consts::{PI, TAU};

pub const MW: usize = 24;
pub const MH: usize = 24;
pub const MIN_MAP: usize = 16;
pub const MAX_MAP: usize = 32;
pub const EDITOR_SIZES: [usize; 3] = [24, 28, 32];
pub const RW: usize = 480;
pub const MAX_RW: usize = 768;
pub const RH: usize = 270;
pub const SHADES: usize = 8;
pub const FOV: f32 = 0.72;
pub const SENS: f32 = 0.0026;
pub const SKY_TILE_UNITS: f32 = 6.0;
pub const F_TAU: f32 = TAU;
pub const F_PI: f32 = PI;

pub const DRY: u8 = 0;
pub const SHALLOW: u8 = 1;
pub const DEEP: u8 = 2;

pub const LAKE_FLOOR: usize = 3;

pub const SWIM_SPEED: f32 = 0.5;
pub const SWIM_EYE: f32 = 0.15;
pub const SWIM_EYE_BOB: f32 = 0.035;

pub const BEHIND_BACK: f32 = 1.55;
pub const BEHIND_BACK_MIN: f32 = 1.20;
pub const BEHIND_BACK_MAX: f32 = 1.90;
pub const BEHIND_EYE: f32 = 1.3;
pub const BEHIND_SWIM_EYE: f32 = 0.95;
pub const BEHIND_TILT: f32 = 55.0;
pub const REX_SCALE: f32 = 0.72;
pub const REX_SWIM_SINK: f32 = 0.34;
pub const REX_CLAW: usize = 4;
pub const REX_BITE: usize = 6;
pub const REX_SNAP: usize = 7;
pub const REX_ROAR: usize = 8;
pub const REX_HURT: usize = 9;

pub const CROC_RECOVER: f32 = 1.2;
pub const CROC_RECOVER_TURN: f32 = 0.25;
pub const CROC_JAWS: f32 = PI * 0.3;

pub const WADE_SPEED: f32 = 0.55;
pub const WADE_SINK: f32 = 0.3;

pub const MOSA_R: f32 = 0.3;
pub const MOSA_SINK: f32 = 0.32;
pub const MOSA_TURN: f32 = 1.45;
pub const MOSA_SPIN: f32 = 2.8;
pub const MOSA_NOSE: f32 = 0.3;
pub const MOSA_CLEAR: f32 = 1.0;
pub const MOSA_PATROL: f32 = 0.45;
pub const MOSA_TELL: f32 = 0.42;
pub const MOSA_TELL_SPEED: f32 = 0.6;
pub const MOSA_TELL_TURN: f32 = 0.15;
pub const MOSA_RANGE_MIN: f32 = 1.9;
pub const MOSA_RANGE_MAX: f32 = 7.2;
pub const MOSA_HOLD: f32 = 1.4;
pub const MOSA_STRIKE: f32 = 2.15;
pub const MOSA_OVERSHOOT: f32 = 2.4;
pub const MOSA_AFTER: f32 = 0.9;
pub const MOSA_AFTER_TURN: f32 = 0.7;
pub const MOSA_MIN_WATER: usize = 12;
pub const MOSA_FAN: [f32; 15] = [
    0.0, 0.15, -0.15, 0.4, -0.4, 0.75, -0.75, 1.2, -1.2, 1.7, -1.7, 2.3, -2.3, 3.0, -3.0,
];

pub const RAPTOR_FLANK: [f32; 5] = [0.0, 0.95, -0.95, 0.5, -0.5];
pub const SPINO_JAW: f32 = 1.8;
pub const MOTES_MAX: usize = 140;

pub const PAD_YAW: f32 = 3.0;
pub const PAD_PITCH: f32 = 1.7;
pub const PAD_MOVE_DEAD: f32 = 0.2;
pub const PAD_LOOK_DEAD: f32 = 0.15;

pub const HUNT_PUSH: f64 = 1.08;
pub const AMB_RANGE: f32 = 8.0;
pub const DINO_VOICE_LIFE: f64 = 3.0;

pub const FLOOR_TEXS: [&str; 7] = ["grass", "water", "ash", "tile", "wood", "mud", "plate"];
pub const CEIL_TEXS: [&str; 4] = ["canopy", "cave", "temple", "sky"];
pub const MOOD_IDS: [&str; 8] = [
    "auto", "canopy", "bayou", "lake", "magma", "temple", "forge", "neutral",
];
pub const EXIT_GOALS: [&str; 4] = ["none", "boss", "dinos", "eggs"];
pub const TRACK_IDS: [&str; 9] = [
    "jungle", "mist", "bayou", "temple", "magma", "forge", "boss", "riff", "none",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiomeMood {
    pub fog_r: u8,
    pub fog_g: u8,
    pub fog_b: u8,
    pub fog_strength: f32,
    pub horizon: u32,
}

pub fn biome_mood_spec(id: &str) -> BiomeMood {
    match id {
        "canopy" => BiomeMood {
            fog_r: 34,
            fog_g: 62,
            fog_b: 38,
            fog_strength: 0.34,
            horizon: rgb(48, 78, 52),
        },
        "bayou" => BiomeMood {
            fog_r: 26,
            fog_g: 66,
            fog_b: 60,
            fog_strength: 0.42,
            horizon: rgb(38, 80, 72),
        },
        "lake" => BiomeMood {
            fog_r: 62,
            fog_g: 108,
            fog_b: 148,
            fog_strength: 0.36,
            horizon: rgb(108, 158, 198),
        },
        "magma" => BiomeMood {
            fog_r: 92,
            fog_g: 32,
            fog_b: 20,
            fog_strength: 0.40,
            horizon: rgb(78, 28, 18),
        },
        "temple" => BiomeMood {
            fog_r: 68,
            fog_g: 50,
            fog_b: 32,
            fog_strength: 0.36,
            horizon: rgb(56, 42, 28),
        },
        "forge" => BiomeMood {
            fog_r: 74,
            fog_g: 44,
            fog_b: 28,
            fog_strength: 0.38,
            horizon: rgb(62, 38, 26),
        },
        _ => BiomeMood {
            fog_r: 26,
            fog_g: 26,
            fog_b: 26,
            fog_strength: 0.0,
            horizon: rgb(26, 26, 26),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DinoType {
    Raptor,
    Trike,
    Ptero,
    Carnotaurus,
    Borealosuchus,
    Mosasaurus,
    King,
    Spino,
}

#[derive(Debug, Clone, Copy)]
pub struct DinoDef {
    pub id: &'static str,
    pub spr: &'static str,
    pub hp: f32,
    pub speed: f32,
    pub dmg: f32,
    pub reach: f32,
    pub sight: f32,
    pub scale: f32,
    pub v_off: f32,
    pub pts: u32,
    pub name: &'static str,
    pub wind: f32,
    pub rest: f32,
    pub voice: usize,
    pub swims: bool,
    pub dot_color: u32, // 0xAABBGGRR
}

/// Pack RGBA bytes (0..=255) into little-endian 0xAABBGGRR pixel format.
#[inline]
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((a as u32) << 24) | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
}

#[inline]
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    rgba(r, g, b, 255)
}

pub const fn hex_color(hex: u32) -> u32 {
    let r = ((hex >> 16) & 0xff) as u8;
    let g = ((hex >> 8) & 0xff) as u8;
    let b = (hex & 0xff) as u8;
    rgb(r, g, b)
}

pub const INK: u32 = hex_color(0x20140f);

impl DinoType {
    pub const ALL: [DinoType; 8] = [
        DinoType::Raptor,
        DinoType::Trike,
        DinoType::Ptero,
        DinoType::Carnotaurus,
        DinoType::Borealosuchus,
        DinoType::Mosasaurus,
        DinoType::King,
        DinoType::Spino,
    ];

    pub const fn def(self) -> &'static DinoDef {
        match self {
            DinoType::Raptor => &DINO_RAPTOR,
            DinoType::Trike => &DINO_TRIKE,
            DinoType::Ptero => &DINO_PTERO,
            DinoType::Carnotaurus => &DINO_CARNO,
            DinoType::Borealosuchus => &DINO_BOREAL,
            DinoType::Mosasaurus => &DINO_MOSA,
            DinoType::King => &DINO_KING,
            DinoType::Spino => &DINO_SPINO,
        }
    }
}

pub const DINO_RAPTOR: DinoDef = DinoDef {
    id: "raptor",
    spr: "raptor",
    hp: 55.0,
    speed: 2.05,
    dmg: 9.0,
    reach: 0.98,
    sight: 15.0,
    scale: 0.92,
    v_off: 0.0,
    pts: 100,
    name: "Raptor",
    wind: 0.44,
    rest: 0.35,
    voice: 0,
    swims: false,
    dot_color: hex_color(0xffb52e),
};

pub const DINO_TRIKE: DinoDef = DinoDef {
    id: "trike",
    spr: "trike",
    hp: 135.0,
    speed: 1.15,
    dmg: 15.0,
    reach: 1.12,
    sight: 13.0,
    scale: 1.05,
    v_off: 0.0,
    pts: 250,
    name: "Triceratops",
    wind: 0.62,
    rest: 0.9,
    voice: 1,
    swims: false,
    dot_color: hex_color(0x7fa6d6),
};

pub const DINO_PTERO: DinoDef = DinoDef {
    id: "ptero",
    spr: "ptero",
    hp: 42.0,
    speed: 2.75,
    dmg: 7.0,
    reach: 1.02,
    sight: 17.0,
    scale: 0.85,
    v_off: -0.42,
    pts: 150,
    name: "Pterosaur",
    wind: 0.34,
    rest: 0.5,
    voice: 2,
    swims: false,
    dot_color: hex_color(0xb98cf0),
};

pub const DINO_CARNO: DinoDef = DinoDef {
    id: "carnotaurus",
    spr: "carnotaurus",
    hp: 380.0,
    speed: 2.3,
    dmg: 22.0,
    reach: 1.22,
    sight: 18.0,
    scale: 1.35,
    v_off: 0.0,
    pts: 1200,
    name: "Carnotaurus",
    wind: 0.42,
    rest: 0.6,
    voice: 3,
    swims: false,
    dot_color: hex_color(0xff5040),
};

pub const DINO_BOREAL: DinoDef = DinoDef {
    id: "borealosuchus",
    spr: "borealosuchus",
    hp: 180.0,
    speed: 1.05,
    dmg: 18.0,
    reach: 1.08,
    sight: 11.0,
    scale: 1.05,
    v_off: 0.22,
    pts: 450,
    name: "Borealosuchus",
    wind: 0.35,
    rest: 0.8,
    voice: 4,
    swims: false,
    dot_color: hex_color(0x8fbf6a),
};

pub const DINO_MOSA: DinoDef = DinoDef {
    id: "mosasaurus",
    spr: "mosasaurus",
    hp: 170.0,
    speed: 2.3,
    dmg: 20.0,
    reach: 0.95,
    sight: 12.0,
    scale: 1.3,
    v_off: 0.0,
    pts: 500,
    name: "Mosasaurus",
    wind: 0.4,
    rest: 0.6,
    voice: 5,
    swims: true,
    dot_color: hex_color(0xd6ecff),
};

pub const DINO_KING: DinoDef = DinoDef {
    id: "king",
    spr: "king",
    hp: 620.0,
    speed: 1.55,
    dmg: 17.0,
    reach: 1.42,
    sight: 22.0,
    scale: 2.3,
    v_off: 0.0,
    pts: 2500,
    name: "The Bone King",
    wind: 0.55,
    rest: 0.75,
    voice: 6,
    swims: false,
    dot_color: hex_color(0xff5040),
};

pub const DINO_SPINO: DinoDef = DinoDef {
    id: "spino",
    spr: "spino",
    hp: 680.0,
    speed: 1.2,
    dmg: 24.0,
    reach: 3.3,
    sight: 20.0,
    scale: 2.0,
    v_off: 0.0,
    pts: 5000,
    name: "The Robo-Spinosaurus",
    wind: 0.6,
    rest: 0.8,
    voice: 7,
    swims: false,
    dot_color: hex_color(0xff8a1f),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemType {
    Egg,
    Meat,
    Key,
    Star,
    StarContainer,
    HeartContainer,
}

#[derive(Debug, Clone, Copy)]
pub struct ItemDef {
    pub spr: &'static str,
    pub scale: f32,
    pub v_off: f32,
    pub pts: u32,
}

impl ItemType {
    pub const fn def(self) -> ItemDef {
        match self {
            ItemType::Egg => ItemDef {
                spr: "egg",
                scale: 0.42,
                v_off: 0.20,
                pts: 50,
            },
            ItemType::Meat => ItemDef {
                spr: "meat",
                scale: 0.44,
                v_off: 0.20,
                pts: 0,
            },
            ItemType::Key => ItemDef {
                spr: "key",
                scale: 0.50,
                v_off: 0.16,
                pts: 0,
            },
            ItemType::Star => ItemDef {
                spr: "star",
                scale: 0.44,
                v_off: 0.14,
                pts: 0,
            },
            ItemType::StarContainer => ItemDef {
                spr: "star_container",
                scale: 0.62,
                v_off: 0.08,
                pts: 0,
            },
            ItemType::HeartContainer => ItemDef {
                spr: "heart_container",
                scale: 0.62,
                v_off: 0.08,
                pts: 0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdCategory {
    Walls,
    Doors,
    Props,
    Dinos,
    Items,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdPattern {
    Solid,
    StripesV,
    Bricks,
    Grain,
    Crack,
    Speckle,
    Shimmer,
    Ripple,
}

#[derive(Debug, Clone, Copy)]
pub struct EdTileInfo {
    pub ch: char,
    pub category: EdCategory,
    pub label: &'static str,
    pub desc: &'static str,
    pub color: u32, // 0xRRGGBB
    pub accent: u32,
    pub pattern: EdPattern,
}

pub const ED_PALETTE: &[EdTileInfo] = &[
    // Walls
    EdTileInfo { ch: '#', category: EdCategory::Walls, label: "Stone", desc: "Ancient stone wall", color: 0x6b7280, accent: 0x6b7280, pattern: EdPattern::Solid },
    EdTileInfo { ch: '%', category: EdCategory::Walls, label: "Vine", desc: "Moss & vine wall", color: 0x5a626a, accent: 0x3f9152, pattern: EdPattern::StripesV },
    EdTileInfo { ch: 'B', category: EdCategory::Walls, label: "Brick", desc: "Red brick wall", color: 0x8a3a2a, accent: 0x4e2016, pattern: EdPattern::Bricks },
    EdTileInfo { ch: 'L', category: EdCategory::Walls, label: "Lava", desc: "Cracked basalt wall", color: 0x241010, accent: 0xff5522, pattern: EdPattern::Crack },
    EdTileInfo { ch: 'G', category: EdCategory::Walls, label: "Gold", desc: "Royal golden wall", color: 0xa9791f, accent: 0xf4d873, pattern: EdPattern::Shimmer },
    EdTileInfo { ch: 'W', category: EdCategory::Walls, label: "Wood", desc: "Bark and timber wall", color: 0x5c3d22, accent: 0x33210f, pattern: EdPattern::Grain },
    EdTileInfo { ch: 'R', category: EdCategory::Walls, label: "Crag", desc: "Volcanic crag wall", color: 0x4a4046, accent: 0x8a7d74, pattern: EdPattern::Speckle },
    EdTileInfo { ch: 'M', category: EdCategory::Walls, label: "Mud", desc: "Swamp mud wall", color: 0x5f563a, accent: 0x1c1a0e, pattern: EdPattern::Speckle },
    EdTileInfo { ch: 'I', category: EdCategory::Walls, label: "Iron", desc: "Riveted forge plating", color: 0x34466a, accent: 0xff7a1a, pattern: EdPattern::Bricks },
    EdTileInfo { ch: 'F', category: EdCategory::Walls, label: "Shore", desc: "Lakeside treeline & reeds", color: 0x1d4d2c, accent: 0x6ba84f, pattern: EdPattern::StripesV },
    EdTileInfo { ch: 'O', category: EdCategory::Walls, label: "Forest", desc: "Dense pine treeline & ferns", color: 0x466d24, accent: 0x82b84a, pattern: EdPattern::StripesV },
    // Doors
    EdTileInfo { ch: '=', category: EdCategory::Doors, label: "Door / Vine", desc: "Doorway or nature vine curtain", color: 0x2f9db5, accent: 0x2f9db5, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'K', category: EdCategory::Doors, label: "Key Gate", desc: "Locked door or bone gate (requires key)", color: 0xe0b23c, accent: 0xe0b23c, pattern: EdPattern::Solid },
    // Props
    EdTileInfo { ch: '.', category: EdCategory::Props, label: "Floor", desc: "Walkable open floor", color: 0x16221c, accent: 0x16221c, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'T', category: EdCategory::Props, label: "Tree", desc: "Solid pine tree obstacle", color: 0x2f8a48, accent: 0x2f8a48, pattern: EdPattern::Solid },
    EdTileInfo { ch: '~', category: EdCategory::Props, label: "Water", desc: "Shallow water: wade through at full speed", color: 0x1f6d8c, accent: 0x7cc7d8, pattern: EdPattern::Ripple },
    EdTileInfo { ch: 'D', category: EdCategory::Props, label: "Deep Water", desc: "Deep water: swim at half speed", color: 0x0f1f8f, accent: 0x5b86d1, pattern: EdPattern::Ripple },
    // Dinos
    EdTileInfo { ch: 'r', category: EdCategory::Dinos, label: "Raptor", desc: "Fast pack hunter", color: 0xe57c2b, accent: 0xe57c2b, pattern: EdPattern::Solid },
    EdTileInfo { ch: 't', category: EdCategory::Dinos, label: "Trike", desc: "Armored charging tank", color: 0x74c4e7, accent: 0x74c4e7, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'p', category: EdCategory::Dinos, label: "Ptero", desc: "Swooping flyer", color: 0xab4da8, accent: 0xab4da8, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'c', category: EdCategory::Dinos, label: "Carno", desc: "Fast horned stalker", color: 0xcc3333, accent: 0xcc3333, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'b', category: EdCategory::Dinos, label: "Boreal", desc: "Lurking swamp beast", color: 0x3f8d7a, accent: 0x3f8d7a, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'v', category: EdCategory::Dinos, label: "Mosasaurus", desc: "Swims only: sits on deep water", color: 0x7a5cff, accent: 0x7a5cff, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'C', category: EdCategory::Dinos, label: "Carno Boss", desc: "Sub-boss Carnotaurus", color: 0x960d3c, accent: 0x960d3c, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'X', category: EdCategory::Dinos, label: "T-Rex Boss", desc: "The King of Dinosaurs", color: 0xff4400, accent: 0xff4400, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'S', category: EdCategory::Dinos, label: "Robo-Spino", desc: "Final boss: fire breath and cannons", color: 0xc9ced8, accent: 0xc9ced8, pattern: EdPattern::Solid },
    // Items
    EdTileInfo { ch: 'P', category: EdCategory::Items, label: "Player", desc: "Player spawn point (unique)", color: 0xb8dc30, accent: 0xb8dc30, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'E', category: EdCategory::Items, label: "Exit", desc: "Level exit portal (unique)", color: 0x3cd4c4, accent: 0x3cd4c4, pattern: EdPattern::Solid },
    EdTileInfo { ch: '$', category: EdCategory::Items, label: "Egg", desc: "Collectible dinosaur egg", color: 0xfbe458, accent: 0xfbe458, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'm', category: EdCategory::Items, label: "Meat", desc: "Health restoration (+28 HP)", color: 0xff6666, accent: 0xff6666, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'k', category: EdCategory::Items, label: "Key", desc: "Golden door key", color: 0xf2b705, accent: 0xf2b705, pattern: EdPattern::Solid },
    EdTileInfo { ch: 's', category: EdCategory::Items, label: "Star", desc: "Refills +1 roar charge", color: 0x4d9dff, accent: 0x4d9dff, pattern: EdPattern::Solid },
    EdTileInfo { ch: 'U', category: EdCategory::Items, label: "Star +1", desc: "Star container: +1 max roar", color: 0xfff8cc, accent: 0xf5a623, pattern: EdPattern::Shimmer },
    EdTileInfo { ch: 'H', category: EdCategory::Items, label: "Heart +1", desc: "Heart container: +1 max heart", color: 0xff2e93, accent: 0xffc4df, pattern: EdPattern::Shimmer },
];

pub fn ed_tile_info(ch: char) -> Option<&'static EdTileInfo> {
    ED_PALETTE.iter().find(|item| item.ch == ch)
}

pub const fn is_boss_tile(ch: char) -> bool {
    matches!(ch, 'C' | 'X' | 'S')
}

pub const fn is_dino_tile(ch: char) -> bool {
    matches!(ch, 'r' | 't' | 'p' | 'c' | 'b' | 'v' | 'C' | 'X' | 'S')
}

pub const fn char_to_wall_tile(ch: char) -> u8 {
    match ch {
        '#' => 1,
        '%' => 2,
        'B' => 3,
        'L' => 4,
        'G' => 5,
        '=' => 6,
        'K' => 7,
        'W' => 8,
        'R' => 9,
        'M' => 10,
        'I' => 11,
        'F' => 12,
        'O' => 13,
        _ => 0,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EdFloorInfo {
    pub ch: char,
    pub key: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    pub color: u32,
    pub accent: u32,
    pub pattern: EdPattern,
    pub organic: bool,
}

pub const ED_FLOOR_PALETTE: &[EdFloorInfo] = &[
    EdFloorInfo { ch: 'g', key: "grass", label: "Grass", desc: "Lush meadow turf", color: 0x3b762a, accent: 0x5aa640, pattern: EdPattern::Speckle, organic: true },
    EdFloorInfo { ch: 'm', key: "mud", label: "Mud", desc: "Soft mud patch", color: 0x685235, accent: 0x443420, pattern: EdPattern::Speckle, organic: true },
    EdFloorInfo { ch: 'd', key: "wood", label: "Wood", desc: "Timber planks", color: 0x7c4b2b, accent: 0x4e2d18, pattern: EdPattern::Grain, organic: false },
    EdFloorInfo { ch: 't', key: "tile", label: "Stone Tile", desc: "Temple stone floor", color: 0x837b6c, accent: 0x575045, pattern: EdPattern::Bricks, organic: false },
    EdFloorInfo { ch: 'a', key: "ash", label: "Ash", desc: "Volcanic cinders", color: 0x4a3b36, accent: 0x8c4728, pattern: EdPattern::Crack, organic: true },
    EdFloorInfo { ch: 'p', key: "plate", label: "Iron Plate", desc: "Riveted forge plate", color: 0x4a6080, accent: 0x7a96bc, pattern: EdPattern::Bricks, organic: false },
    EdFloorInfo { ch: 'w', key: "water", label: "Water", desc: "Shallow water", color: 0x1f6d8c, accent: 0x6ec4d8, pattern: EdPattern::Ripple, organic: true },
];

pub fn floor_char_to_key(ch: char) -> Option<&'static str> {
    ED_FLOOR_PALETTE.iter().find(|f| f.ch == ch).map(|f| f.key)
}

pub fn floor_info_by_key(key: &str) -> Option<&'static EdFloorInfo> {
    ED_FLOOR_PALETTE.iter().find(|f| f.key == key)
}

pub fn floor_info_by_char(ch: char) -> Option<&'static EdFloorInfo> {
    ED_FLOOR_PALETTE.iter().find(|f| f.ch == ch)
}

pub fn floor_key_to_idx(key: &str) -> u8 {
    match key {
        "grass" => 0,
        "water" => 1,
        "ash" => 2,
        "tile" => 3,
        "wood" => 4,
        "mud" => 5,
        "plate" => 6,
        "deep" => 7,
        _ => 0,
    }
}

pub fn floor_idx_to_key(idx: u8) -> &'static str {
    match idx {
        0 => "grass",
        1 => "water",
        2 => "ash",
        3 => "tile",
        4 => "wood",
        5 => "mud",
        6 => "plate",
        7 => "deep",
        _ => "grass",
    }
}

pub const fn floor_idx_is_organic(idx: u8) -> bool {
    matches!(idx, 0 | 1 | 2 | 5 | 7)
}
