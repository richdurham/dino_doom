use std::collections::HashMap;
use std::f32::consts::TAU;

use crate::constants::{
    char_to_wall_tile, is_boss_tile, BEHIND_BACK, BEHIND_BACK_MAX, BEHIND_BACK_MIN, DEEP, DRY, FOV,
    RAPTOR_FLANK, SHALLOW, DinoDef, DinoType, ItemType,
};
use crate::events::AudioEvent;
use crate::levels::{goal_of, ExitGoal, LevelDef, SpawnTrigger};
use crate::math::{clamp, Rng};
use crate::storage::{save_settings, Settings};
use crate::validation::is_blocked_passage_raw;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameMode {
    Boot,
    Press,
    Title,
    ConfirmNew,
    Play,
    Paused,
    Settings,
    Controls,
    Credits,
    Update,
    Clear,
    Dead,
    Victory,
    FloorSelect,
    SharedPreview,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackKind {
    Claw,
    Bite,
}

#[derive(Debug, Clone, Copy)]
pub struct AttackState {
    pub kind: AttackKind,
    pub t: f32,
    pub done: bool,
    pub dur: f32,
    pub at: f32,
    pub reach: f32,
    pub arc: f32,
    pub dmg: f32,
    pub max_targets: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DinoState {
    Sleep,
    Chase,
    Wind,
    Rest,
    Stun,
    Poof,
}

#[derive(Debug, Clone)]
pub struct Door {
    pub open: f32,
    pub locked: bool,
    pub moving: bool,
    pub nagged: bool,
    pub close_t: f32,
}

#[derive(Debug, Clone)]
pub struct HudMessage {
    pub text: String,
    pub t: f32,
    pub life: f32,
    pub big: bool,
}

#[derive(Debug, Clone, Default)]
pub struct InputState {
    pub fwd: f32,
    pub strafe: f32,
    pub turn_key: f32,
    pub pitch_key: f32,
    pub pitch_center: bool,
    pub look_dx: f32,
    pub look_dy: f32,
    pub pad_fwd: f32,
    pub pad_strafe: f32,
    pub pad_lx: f32,
    pub pad_ly: f32,
}

#[derive(Debug, Clone)]
pub struct Player {
    pub x: f32,
    pub y: f32,
    pub ang: f32,
    pub dir_x: f32,
    pub dir_y: f32,
    pub plane_x: f32,
    pub plane_y: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub eggs: usize,
    pub keys: usize,
    pub roars: i32,
    pub max_roars: i32,
    pub atk: Option<AttackState>,
    pub atk_buf: Option<(AttackKind, f32)>,
    pub inv_t: f32,
    pub bob_phase: f32,
    pub pitch: f32,
    pub look_pitch: f32,
    pub moving: f32,
    pub eye: f32,
    pub view: f32,
    pub cam_back: f32,
    pub cam_ang: f32,
    pub cam_hold_t: f32,
    pub shake_off: f32,
    pub behind_cam_mode: crate::storage::BehindCamMode,
    pub desired_back: f32,
    pub fp_arms: f32,
    pub swim: f32,
    pub was_deep: bool,
    pub stroke: i32,
    pub roar_meter: f32,
    pub lava_push_x: f32,
    pub lava_push_y: f32,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            x: 1.5,
            y: 1.5,
            ang: 0.0,
            dir_x: 1.0,
            dir_y: 0.0,
            plane_x: 0.0,
            plane_y: FOV,
            hp: 60.0,
            max_hp: 60.0,
            eggs: 0,
            keys: 0,
            roars: 1,
            max_roars: 1,
            atk: None,
            atk_buf: None,
            inv_t: 0.0,
            bob_phase: 0.0,
            pitch: 0.0,
            look_pitch: 0.0,
            moving: 0.0,
            eye: 0.5,
            view: 0.0,
            cam_back: BEHIND_BACK,
            cam_ang: 0.0,
            cam_hold_t: 0.0,
            shake_off: 0.0,
            behind_cam_mode: crate::storage::BehindCamMode::SpringArm,
            desired_back: BEHIND_BACK,
            fp_arms: 1.0,
            swim: 0.0,
            was_deep: false,
            stroke: 0,
            roar_meter: 0.0,
            lava_push_x: 0.0,
            lava_push_y: 0.0,
        }
    }
}

impl Player {
    pub fn update_basis(&mut self) {
        self.dir_x = self.ang.cos();
        self.dir_y = self.ang.sin();
        self.plane_x = -self.dir_y * FOV;
        self.plane_y = self.dir_x * FOV;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThingKind {
    Dino,
    Item,
    Tree,
    Decor,
    Exit,
    Fire,
    Fx,
    Rex,
}

#[derive(Debug, Clone)]
pub struct Thing {
    pub id: u32,
    pub kind: ThingKind,
    pub alive: bool,
    pub x: f32,
    pub y: f32,
    pub spr: &'static str,
    pub frame: usize,
    pub scale: f32,
    pub v_off: f32,
    pub sink: f32,
    pub bright: bool,
    pub mote: bool,

    // Solid prop (tree)
    pub solid: bool,
    pub col_r: f32,

    // Item
    pub item_type: Option<ItemType>,
    pub bob: f32,

    // Dino fields
    pub dino_type: Option<DinoType>,
    pub hp: f32,
    pub max_hp: f32,
    pub state: DinoState,
    pub t: f32,
    pub phase: f32,
    pub flash: f32,
    pub stun: f32,
    pub hit_done: bool,
    pub angle: f32,
    pub is_boss: bool,
    pub tell: f32,
    pub int_cd: f32,
    pub parry_t: f32,
    pub stomp_t: f32,
    pub stomp_cd: f32,
    pub spawn_tile: Option<(usize, usize)>,
    pub side: f32,
    pub flank: f32,
    pub orbit: f32,

    // Attack timers
    pub crouch: f32,
    pub leap: f32,
    pub leap_x: f32,
    pub leap_y: f32,
    pub backoff: f32,
    pub coil: f32,
    pub lunging: f32,
    pub lunge_x: f32,
    pub lunge_y: f32,
    pub recover: f32,
    pub rearing: f32,
    pub charging: f32,
    pub charge_x: f32,
    pub charge_y: f32,
    pub pawing: f32,
    pub trike_charging: f32,
    pub swoop: f32,
    pub swoop_cd: Option<f32>,
    pub swoop_x: f32,
    pub swoop_y: f32,

    // Mosasaurus steering
    pub spin: f32,
    pub spun: f32,
    pub spray_t: f32,

    // Spinosaurus boss
    pub overheat: bool,
    pub fire_cd: f32,
    pub gun_cd: f32,
    pub inhale: f32,
    pub ember_t: f32,
    pub roar_t: f32,
    pub breath: f32,
    pub fire_t: f32,
    pub aim: f32,

    // FX / fire fields
    pub vx: f32,
    pub vy: f32,
    pub h: f32,
    pub vh: f32,
    pub g: f32,
    pub size: f32,
    pub life: f32,
    pub dur: f32,
    pub from: Option<(f32, f32, f32)>,
    pub to: Option<(f32, f32, f32)>,
}

impl Thing {
    pub fn dino_def(&self) -> Option<&'static DinoDef> {
        self.dino_type.map(|dt| dt.def())
    }
}

#[derive(Debug, Clone, Default)]
pub struct FloorScoreReport {
    pub floor_idx: usize,
    pub floor_name: String,
    pub easy: bool,
    pub eggs: usize,
    pub eggs_total: usize,
    pub eggs_pts: u32,
    pub all_eggs_bonus: u32,
    pub scared: usize,
    pub dinos_total: usize,
    pub dinos_pts: u32,
    pub meat_pts: u32,
    pub dmg_dealt: u32,
    pub dmg_dealt_pts: u32,
    pub dmg_taken: u32,
    pub dmg_taken_pen: u32,
    pub no_hit_bonus: u32,
    pub interrupts: u32,
    pub interrupt_pts: u32,
    pub punish_bites: u32,
    pub punish_pts: u32,
    pub roar_stuns: u32,
    pub roar_stun_pts: u32,
    pub time_secs: f32,
    pub par_secs: f32,
    pub time_pts: u32,
    pub floor_bonus: u32,
    pub floor_total: u32,
    pub rank: &'static str,
    pub floor_best: u32,
    pub is_new_best: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ClearTally {
    pub active_row: usize,
    pub row_t: f32,
    pub row_dur: f32,
    pub intro_t: f32,
    pub tick_cd: f32,
    pub tick_step: u8,
    pub rank_wait: f32,
    pub rank_shown: bool,
    pub rank_pop: f32,
    pub new_best_shown: bool,
    pub new_best_wait: f32,
    pub row_flash: [f32; 8],
    pub row_shown_pts: [i32; 8],
    pub shown_floor_score: u32,
    pub done: bool,
}

impl FloorScoreReport {
    pub fn row_targets(&self) -> [i32; 8] {
        let raw_bonus = self.all_eggs_bonus
            + self.dmg_dealt_pts
            + self.interrupt_pts
            + self.punish_pts
            + self.roar_stun_pts
            + self.time_pts
            + self.no_hit_bonus;
        let shown_pen = self.dmg_taken_pen.min(raw_bonus);
        [
            (self.eggs_pts + self.all_eggs_bonus) as i32,
            (self.dinos_pts + self.meat_pts) as i32,
            self.dmg_dealt_pts as i32,
            if self.dmg_taken == 0 {
                self.no_hit_bonus as i32
            } else {
                -(shown_pen as i32)
            },
            self.interrupt_pts as i32,
            self.punish_pts as i32,
            self.roar_stun_pts as i32,
            self.time_pts as i32,
        ]
    }

    pub fn rank_grade(&self) -> u8 {
        match self.rank {
            "S" => 0,
            "A" => 1,
            "B" => 2,
            "C" => 3,
            _ => 4,
        }
    }
}

fn tally_row_duration(delta: i32) -> f32 {
    let a = delta.unsigned_abs() as f32;
    if a < 1.0 {
        0.14
    } else {
        (0.24 + (a / 900.0).min(1.0) * 0.24).clamp(0.24, 0.48)
    }
}

#[derive(Debug, Clone)]
pub struct RuntimeTrigger {
    pub def: SpawnTrigger,
    pub armed: bool,
    pub timer: f32,
    pub fired: bool,
    pub death_pos: Option<(f32, f32)>,
}

#[derive(Debug, Clone)]
pub struct World {
    pub def: LevelDef,
    pub index: usize,
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<u8>,
    pub depth: Vec<u8>,
    pub floor_tex: Vec<u8>,
    pub mixed_floor: bool,
    pub doors: HashMap<usize, Door>,
    pub things: Vec<Thing>,
    pub solid_indices: Vec<usize>,
    pub seen: Vec<u8>,
    pub triggers: Vec<RuntimeTrigger>,
    pub is_outdoor: bool,
    pub door_tex_key: &'static str,
    pub key_door_tex_key: &'static str,
    pub floor_by_depth_keys: [String; 3],
    pub mood: crate::constants::BiomeMood,
    pub spr_shade: [crate::assets::TintLut; crate::constants::SHADES],
    pub amb_mote_t: f32,
    pub landmark_mote_t: f32,
    pub eggs_total: usize,
    pub eggs: usize,
    pub scared: usize,
    pub dinos_total: usize,
    pub has_key: bool,
    pub key_needed: bool,
    pub goal: ExitGoal,
    pub goal_met: bool,
    pub boss_key: bool,
    pub boss_quiet: f32,
    pub pack_pounce: f32,
    pub mosa_hold: f32,
    pub spawn: (f32, f32),
    pub exit_idx: Option<usize>,
    pub time: f32,
    pub motes: usize,
    pub prune_at: f32,
    pub swam_yet: bool,
    pub next_id: u32,
    // Per-floor performance tracking for end-of-level score & rank
    pub dmg_dealt: f32,
    pub dmg_taken: f32,
    pub interrupts: u32,
    pub punish_bites: u32,
    pub roar_stuns: u32,
    pub eggs_pts: u32,
    pub dinos_pts: u32,
    pub meat_pts: u32,
}

impl World {
    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    pub fn tile_at(&self, x: f32, y: f32) -> u8 {
        if x < 0.0 || y < 0.0 || x >= self.width as f32 || y >= self.height as f32 {
            return 1;
        }
        self.tiles[(y as usize) * self.width + (x as usize)]
    }

    pub fn solid_at(&self, x: f32, y: f32) -> bool {
        let t = self.tile_at(x, y);
        if t == 0 {
            return false;
        }
        if t == 6 || t == 7 {
            let idx = (y as usize) * self.width + (x as usize);
            return match self.doors.get(&idx) {
                Some(d) => d.open < 0.92,
                None => true,
            };
        }
        true
    }

    pub fn tile_for(&self, cx: isize, cy: isize) -> u8 {
        if cx < 0 || cy < 0 || cx >= self.width as isize || cy >= self.height as isize {
            return 1;
        }
        let idx = cy as usize * self.width + cx as usize;
        let t = self.tiles[idx];
        if t == 6 || t == 7 {
            if let Some(d) = self.doors.get(&idx) {
                if d.open > 0.98 {
                    return 0;
                }
            }
        }
        t
    }

    pub fn depth_at(&self, x: f32, y: f32) -> u8 {
        if x < 0.0 || y < 0.0 || x >= self.width as f32 || y >= self.height as f32 {
            return DRY;
        }
        self.depth[(y as usize) * self.width + (x as usize)]
    }

    pub fn floor_key_at(&self, x: f32, y: f32) -> &'static str {
        if x < 0.0 || y < 0.0 || x >= self.width as f32 || y >= self.height as f32 {
            return crate::constants::floor_idx_to_key(crate::constants::floor_key_to_idx(&self.def.floor));
        }
        crate::constants::floor_idx_to_key(self.floor_tex[(y as usize) * self.width + (x as usize)])
    }

    pub fn blocked_at(&self, swims: bool, x: f32, y: f32) -> bool {
        self.solid_at(x, y) || (swims && self.depth_at(x, y) == DRY)
    }

    pub fn lava_touch_normal(&self, x: f32, y: f32, r: f32) -> Option<(f32, f32)> {
        if !x.is_finite() || !y.is_finite() || !r.is_finite() || self.width == 0 || self.height == 0 {
            return None;
        }
        let fx = x.floor() as isize;
        let fy = y.floor() as isize;
        let min_x_i = fx - 1;
        let max_x_i = fx + 1;
        let min_y_i = fy - 1;
        let max_y_i = fy + 1;
        if max_x_i < 0
            || max_y_i < 0
            || min_x_i >= self.width as isize
            || min_y_i >= self.height as isize
        {
            return None;
        }
        let min_x = min_x_i.max(0) as usize;
        let max_x = max_x_i.min(self.width as isize - 1) as usize;
        let min_y = min_y_i.max(0) as usize;
        let max_y = max_y_i.min(self.height as isize - 1) as usize;
        let mut nx = 0.0f32;
        let mut ny = 0.0f32;
        let mut hit = false;
        for ty in min_y..=max_y {
            for tx in min_x..=max_x {
                if self.tiles[ty * self.width + tx] != 4 {
                    continue;
                }
                let cx = x.clamp(tx as f32, tx as f32 + 1.0);
                let cy = y.clamp(ty as f32, ty as f32 + 1.0);
                let dx = x - cx;
                let dy = y - cy;
                let dist = dx.hypot(dy);
                if dist <= r {
                    hit = true;
                    let denom = dist.max(1e-4);
                    nx += dx / denom;
                    ny += dy / denom;
                }
            }
        }
        if !hit {
            return None;
        }
        let len = nx.hypot(ny);
        if len > 1e-4 {
            Some((nx / len, ny / len))
        } else {
            None
        }
    }

    pub fn thing_collides(&self, ignore_id: Option<u32>, x: f32, y: f32, r: f32) -> bool {
        for &idx in &self.solid_indices {
            if let Some(o) = self.things.get(idx) {
                if !o.alive || Some(o.id) == ignore_id {
                    continue;
                }
                let cr = r + if o.col_r > 0.0 { o.col_r } else { 0.35 };
                let dx = x - o.x;
                let dy = y - o.y;
                if dx * dx + dy * dy < cr * cr {
                    return true;
                }
            }
        }
        false
    }

    pub fn los_clear(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let dist = dx.hypot(dy);
        let steps = (dist * 6.0).ceil() as usize;
        for i in 1..steps {
            let t = i as f32 / steps as f32;
            let px = x0 + dx * t;
            let py = y0 + dy * t;
            if self.solid_at(px, py) || self.thing_collides(None, px, py, 0.15) {
                return false;
            }
        }
        true
    }

    pub fn walls_clear(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let steps = (dx.hypot(dy) * 4.0).ceil() as usize;
        for i in 1..steps {
            let t = i as f32 / steps as f32;
            if self.solid_at(x0 + dx * t, y0 + dy * t) {
                return false;
            }
        }
        true
    }

    pub fn move_circle_xy(
        &self,
        x: &mut f32,
        y: &mut f32,
        dx: f32,
        dy: f32,
        r: f32,
        swims: bool,
        ignore_id: Option<u32>,
    ) {
        let nx = *x + dx;
        let sx = if dx > 0.0 { 1.0 } else if dx < 0.0 { -1.0 } else { 0.0 };
        if !self.blocked_at(swims, nx + sx * r, *y + r)
            && !self.blocked_at(swims, nx + sx * r, *y - r)
            && !self.thing_collides(ignore_id, nx, *y, r)
        {
            *x = nx;
        }
        let ny = *y + dy;
        let sy = if dy > 0.0 { 1.0 } else if dy < 0.0 { -1.0 } else { 0.0 };
        if !self.blocked_at(swims, *x + r, ny + sy * r)
            && !self.blocked_at(swims, *x - r, ny + sy * r)
            && !self.thing_collides(ignore_id, *x, ny, r)
        {
            *y = ny;
        }
    }

    pub fn move_dino(&mut self, idx: usize, dx: f32, dy: f32, r: f32) {
        let (mut x, mut y, swims, id) = {
            let t = &self.things[idx];
            (t.x, t.y, t.dino_def().map(|d| d.swims).unwrap_or(false), t.id)
        };
        self.move_circle_xy(&mut x, &mut y, dx, dy, r, swims, Some(id));
        self.things[idx].x = x;
        self.things[idx].y = y;
    }

    pub fn resolve_player_dino_collision(&self, px: &mut f32, py: &mut f32, pr: f32, fallback_dx: f32, fallback_dy: f32) {
        for t in &self.things {
            if t.kind != ThingKind::Dino || !t.alive || t.state == DinoState::Poof {
                continue;
            }
            let min_d = pr + dino_body_radius(t);
            let dx = *px - t.x;
            let dy = *py - t.y;
            let dist = dx.hypot(dy);
            if dist < min_d {
                let (nx, ny) = if dist > 1e-4 {
                    (dx / dist, dy / dist)
                } else {
                    let fd = fallback_dx.hypot(fallback_dy);
                    if fd > 1e-4 {
                        (-fallback_dx / fd, -fallback_dy / fd)
                    } else {
                        (1.0, 0.0)
                    }
                };
                let push = min_d - dist;
                self.move_circle_xy(px, py, nx * push, ny * push, pr, false, None);
            }
        }
    }

    pub fn spawn_dino(&mut self, dtype: DinoType, x: f32, y: f32, is_boss: bool, rng: &mut Rng) {
        let tile = (x.floor().max(0.0) as usize, y.floor().max(0.0) as usize);
        self.spawn_dino_inner(dtype, x, y, is_boss, Some(tile), true, rng);
    }

    pub fn spawn_dino_triggered(&mut self, dtype: DinoType, x: f32, y: f32, is_boss: bool, rng: &mut Rng) -> usize {
        self.spawn_dino_inner(dtype, x, y, is_boss, None, false, rng)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_dino_inner(
        &mut self,
        dtype: DinoType,
        x: f32,
        y: f32,
        is_boss: bool,
        spawn_tile: Option<(usize, usize)>,
        count_total: bool,
        rng: &mut Rng,
    ) -> usize {
        let d = dtype.def();
        let hp = if is_boss {
            (d.hp * 1.4).floor()
        } else if dtype == DinoType::Carnotaurus {
            205.0
        } else {
            d.hp
        };
        let scale = if !is_boss && dtype == DinoType::Carnotaurus {
            1.16
        } else {
            d.scale * if is_boss { 1.2 } else { 1.0 }
        };
        let nth = if dtype == DinoType::Raptor {
            self.things
                .iter()
                .filter(|t| t.dino_type == Some(DinoType::Raptor))
                .count()
        } else {
            0
        };
        let id = self.alloc_id();
        let idx = self.things.len();
        self.things.push(Thing {
            id,
            kind: ThingKind::Dino,
            alive: true,
            x,
            y,
            spr: d.spr,
            frame: 0,
            scale,
            v_off: d.v_off,
            sink: if d.swims { crate::constants::MOSA_SINK } else { 0.0 },
            bright: false,
            mote: false,
            solid: false,
            col_r: 0.0,
            item_type: None,
            bob: rng.next_f32() * TAU,
            dino_type: Some(dtype),
            hp,
            max_hp: hp,
            state: DinoState::Sleep,
            t: 0.0,
            phase: rng.next_f32(),
            flash: 0.0,
            stun: 0.0,
            hit_done: false,
            angle: rng.next_f32() * TAU,
            is_boss,
            tell: 0.0,
            int_cd: 0.0,
            parry_t: 0.0,
            stomp_t: 0.0,
            stomp_cd: 0.0,
            spawn_tile,
            side: 0.0,
            flank: if dtype == DinoType::Raptor {
                RAPTOR_FLANK[nth % RAPTOR_FLANK.len()]
            } else {
                0.0
            },
            orbit: 0.0,
            crouch: 0.0,
            leap: 0.0,
            leap_x: 0.0,
            leap_y: 0.0,
            backoff: 0.0,
            coil: 0.0,
            lunging: 0.0,
            lunge_x: 0.0,
            lunge_y: 0.0,
            recover: 0.0,
            rearing: 0.0,
            charging: 0.0,
            charge_x: 0.0,
            charge_y: 0.0,
            pawing: 0.0,
            trike_charging: 0.0,
            swoop: 0.0,
            swoop_cd: None,
            swoop_x: 0.0,
            swoop_y: 0.0,
            spin: 0.0,
            spun: 0.0,
            spray_t: 0.0,
            overheat: false,
            fire_cd: 0.0,
            gun_cd: 0.0,
            inhale: 0.0,
            ember_t: 0.0,
            roar_t: 0.0,
            breath: 0.0,
            fire_t: 0.0,
            aim: 0.0,
            vx: 0.0,
            vy: 0.0,
            h: 0.0,
            vh: 0.0,
            g: 0.0,
            size: 0.0,
            life: 0.0,
            dur: 0.0,
            from: None,
            to: None,
        });
        if count_total {
            self.dinos_total += 1;
        }
        idx
    }

    pub fn spawn_item(&mut self, item_type: ItemType, x: f32, y: f32, rng: &mut Rng) {
        let it = item_type.def();
        let id = self.alloc_id();
        self.things.push(Thing {
            id,
            kind: ThingKind::Item,
            alive: true,
            x,
            y,
            spr: it.spr,
            frame: 0,
            scale: it.scale,
            v_off: it.v_off,
            sink: 0.0,
            bright: matches!(
                item_type,
                ItemType::Key | ItemType::StarContainer | ItemType::HeartContainer
            ),
            mote: false,
            solid: false,
            col_r: 0.0,
            item_type: Some(item_type),
            bob: rng.next_f32() * TAU,
            dino_type: None,
            hp: 0.0,
            max_hp: 0.0,
            state: DinoState::Sleep,
            t: 0.0,
            phase: 0.0,
            flash: 0.0,
            stun: 0.0,
            hit_done: false,
            angle: 0.0,
            is_boss: false,
            tell: 0.0,
            int_cd: 0.0,
            parry_t: 0.0,
            stomp_t: 0.0,
            stomp_cd: 0.0,
            spawn_tile: None,
            side: 0.0,
            flank: 0.0,
            orbit: 0.0,
            crouch: 0.0,
            leap: 0.0,
            leap_x: 0.0,
            leap_y: 0.0,
            backoff: 0.0,
            coil: 0.0,
            lunging: 0.0,
            lunge_x: 0.0,
            lunge_y: 0.0,
            recover: 0.0,
            rearing: 0.0,
            charging: 0.0,
            charge_x: 0.0,
            charge_y: 0.0,
            pawing: 0.0,
            trike_charging: 0.0,
            swoop: 0.0,
            swoop_cd: None,
            swoop_x: 0.0,
            swoop_y: 0.0,
            spin: 0.0,
            spun: 0.0,
            spray_t: 0.0,
            overheat: false,
            fire_cd: 0.0,
            gun_cd: 0.0,
            inhale: 0.0,
            ember_t: 0.0,
            roar_t: 0.0,
            breath: 0.0,
            fire_t: 0.0,
            aim: 0.0,
            vx: 0.0,
            vy: 0.0,
            h: 0.0,
            vh: 0.0,
            g: 0.0,
            size: 0.0,
            life: 0.0,
            dur: 0.0,
            from: None,
            to: None,
        });
    }

    pub fn spawn_tree(&mut self, x: f32, y: f32) {
        let door_indices: Vec<usize> = self.doors.keys().copied().collect();
        if is_blocked_passage_raw(&self.tiles, self.width, self.height, &door_indices, x, y) {
            return;
        }
        let h = if self.def.ceil_h > 0.0 {
            self.def.ceil_h
        } else {
            1.35
        };
        let tree_scale = clamp(h * 0.95, 2.0, 3.4);
        let tree_angle =
            ((x as u32 * 73 + y as u32 * 139) % 4) as f32 * std::f32::consts::FRAC_PI_2;
        let tree_bob = ((x as u32 * 31 + y as u32 * 53) % 100) as f32 * 0.0628;
        let id = self.alloc_id();
        let idx = self.things.len();
        self.things.push(Thing {
            id,
            kind: ThingKind::Tree,
            alive: true,
            x,
            y,
            spr: "tree",
            frame: 0,
            scale: tree_scale,
            v_off: 0.0,
            sink: tree_scale * 0.098,
            bright: false,
            mote: false,
            solid: true,
            col_r: 0.35,
            item_type: None,
            bob: tree_bob,
            dino_type: None,
            hp: 0.0,
            max_hp: 0.0,
            state: DinoState::Sleep,
            t: 0.0,
            phase: 0.0,
            flash: 0.0,
            stun: 0.0,
            hit_done: false,
            angle: tree_angle,
            is_boss: false,
            tell: 0.0,
            int_cd: 0.0,
            parry_t: 0.0,
            stomp_t: 0.0,
            stomp_cd: 0.0,
            spawn_tile: None,
            side: 0.0,
            flank: 0.0,
            orbit: 0.0,
            crouch: 0.0,
            leap: 0.0,
            leap_x: 0.0,
            leap_y: 0.0,
            backoff: 0.0,
            coil: 0.0,
            lunging: 0.0,
            lunge_x: 0.0,
            lunge_y: 0.0,
            recover: 0.0,
            rearing: 0.0,
            charging: 0.0,
            charge_x: 0.0,
            charge_y: 0.0,
            pawing: 0.0,
            trike_charging: 0.0,
            swoop: 0.0,
            swoop_cd: None,
            swoop_x: 0.0,
            swoop_y: 0.0,
            spin: 0.0,
            spun: 0.0,
            spray_t: 0.0,
            overheat: false,
            fire_cd: 0.0,
            gun_cd: 0.0,
            inhale: 0.0,
            ember_t: 0.0,
            roar_t: 0.0,
            breath: 0.0,
            fire_t: 0.0,
            aim: 0.0,
            vx: 0.0,
            vy: 0.0,
            h: 0.0,
            vh: 0.0,
            g: 0.0,
            size: 0.0,
            life: 0.0,
            dur: 0.0,
            from: None,
            to: None,
        });
        self.solid_indices.push(idx);
    }

    pub fn active_boss_idx(&self) -> Option<usize> {
        self.things.iter().position(|t| {
            t.kind == ThingKind::Dino
                && t.is_boss
                && t.alive
                && t.state != DinoState::Sleep
                && t.state != DinoState::Poof
        })
    }

    /// Live floor objective label and whether the exit is currently ready to reach.
    pub fn objective_text(&self, keys_held: usize) -> (String, bool) {
        let has_closed_key_door = self
            .tiles
            .iter()
            .enumerate()
            .any(|(i, &t)| t == 7 && self.doors.get(&i).is_none_or(|d| d.locked));
        let has_living_boss = self.things.iter().any(|t| {
            t.kind == ThingKind::Dino && t.is_boss && t.alive && t.state != DinoState::Poof
        }) || self
            .triggers
            .iter()
            .any(|tr| !tr.fired && crate::constants::is_boss_tile(tr.def.spawn_ch));

        if !self.goal_met {
            match self.goal {
                ExitGoal::Boss => {
                    if self.boss_key && has_closed_key_door && keys_held == 0 {
                        ("Goal: Defeat boss to unlock exit & gate".to_string(), false)
                    } else {
                        ("Goal: Defeat boss to unlock exit".to_string(), false)
                    }
                }
                ExitGoal::Dinos => (
                    format!(
                        "Goal: Scare all dinos ({}/{}) to unlock exit",
                        self.scared, self.dinos_total
                    ),
                    false,
                ),
                ExitGoal::Eggs => (
                    format!(
                        "Goal: Collect all eggs ({}/{}) to unlock exit",
                        self.eggs, self.eggs_total
                    ),
                    false,
                ),
                ExitGoal::None => ("Goal: Reach the exit".to_string(), true),
            }
        } else if has_closed_key_door && keys_held == 0 {
            if self.boss_key && has_living_boss {
                ("Goal: Defeat boss for the gate key".to_string(), false)
            } else {
                ("Goal: Find the key to unlock the gate".to_string(), false)
            }
        } else if has_closed_key_door && keys_held > 0 {
            ("Goal: Unlock the gate & reach the exit!".to_string(), true)
        } else {
            ("Goal: Reach the exit!".to_string(), true)
        }
    }

    pub fn rebuild_solid_indices(&mut self) {
        self.solid_indices.clear();
        for (i, t) in self.things.iter().enumerate() {
            if t.solid && t.alive {
                self.solid_indices.push(i);
            }
        }
    }

    pub fn prune_effects(&mut self) {
        let mut new_things = Vec::with_capacity(self.things.len());
        let mut new_exit = None;
        for t in self.things.drain(..) {
            if !t.alive && (t.kind == ThingKind::Fire || t.kind == ThingKind::Fx) {
                continue;
            }
            if t.kind == ThingKind::Exit {
                new_exit = Some(new_things.len());
            }
            new_things.push(t);
        }
        self.things = new_things;
        self.exit_idx = new_exit;
        self.rebuild_solid_indices();
    }
}

pub fn dino_tile_spec(ch: char) -> Option<(DinoType, bool)> {
    match ch {
        'r' => Some((DinoType::Raptor, false)),
        't' => Some((DinoType::Trike, false)),
        'p' => Some((DinoType::Ptero, false)),
        'c' => Some((DinoType::Carnotaurus, false)),
        'b' => Some((DinoType::Borealosuchus, false)),
        'v' => Some((DinoType::Mosasaurus, false)),
        'C' => Some((DinoType::Carnotaurus, true)),
        'X' => Some((DinoType::King, true)),
        'S' => Some((DinoType::Spino, true)),
        _ => None,
    }
}

pub fn dino_body_radius(t: &Thing) -> f32 {
    if t.is_boss {
        return 0.58;
    }
    match t.dino_type {
        Some(DinoType::King | DinoType::Spino) => 0.58,
        Some(DinoType::Trike | DinoType::Borealosuchus | DinoType::Carnotaurus | DinoType::Mosasaurus) => 0.44,
        _ => 0.32,
    }
}

pub fn item_tile_spec(ch: char) -> Option<ItemType> {
    match ch {
        '$' => Some(ItemType::Egg),
        'm' => Some(ItemType::Meat),
        'k' => Some(ItemType::Key),
        's' => Some(ItemType::Star),
        'U' => Some(ItemType::StarContainer),
        'H' => Some(ItemType::HeartContainer),
        _ => None,
    }
}

pub fn build_level(idx: usize, lvl: &LevelDef, rng: &mut Rng) -> World {
    let (width, height) = lvl.dims();
    let is_outdoor = lvl.floor == "grass"
        || lvl.floor == "water"
        || lvl.ceil == "canopy"
        || lvl.ceil == "sky";
    let base_depth = if lvl.floor == "water" { SHALLOW } else { DRY };
    let default_floor_idx = crate::constants::floor_key_to_idx(&lvl.floor);
    let goal = goal_of(lvl);
    let mood = crate::constants::biome_mood_spec(crate::levels::resolved_mood(lvl));
    let mut spr_shade = [[[0u8; 256]; 3]; crate::constants::SHADES];
    for s in 0..crate::constants::SHADES {
        let f = 0.30 + 0.70 * (s as f32 / (crate::constants::SHADES - 1) as f32);
        let fog_t = ((1.0 - s as f32 / (crate::constants::SHADES - 1) as f32) * mood.fog_strength)
            .clamp(0.0, 0.75);
        let inv = 1.0 - fog_t;
        let fr = mood.fog_r as f32 * fog_t;
        let fg = mood.fog_g as f32 * fog_t;
        let fb = mood.fog_b as f32 * fog_t;
        spr_shade[s] = crate::assets::make_tint(
            |v| v as f32 * f * inv + fr,
            |v| v as f32 * f * inv + fg,
            |v| v as f32 * f * inv + fb,
        );
    }
    let mut w = World {
        def: lvl.clone(),
        index: idx,
        width,
        height,
        tiles: vec![0; width * height],
        depth: vec![base_depth; width * height],
        floor_tex: vec![default_floor_idx; width * height],
        mixed_floor: false,
        doors: HashMap::new(),
        things: Vec::new(),
        solid_indices: Vec::new(),
        seen: vec![0; width * height],
        triggers: Vec::new(),
        is_outdoor,
        door_tex_key: if is_outdoor { "vinedoor" } else { "door" },
        key_door_tex_key: if is_outdoor { "bonegate" } else { "keydoor" },
        floor_by_depth_keys: [lvl.floor.clone(), "water".to_string(), "deep".to_string()],
        mood,
        spr_shade,
        amb_mote_t: 0.0,
        landmark_mote_t: 0.0,
        eggs_total: 0,
        eggs: 0,
        scared: 0,
        dinos_total: 0,
        has_key: false,
        key_needed: false,
        goal,
        goal_met: false,
        boss_key: lvl.boss_key,
        boss_quiet: 0.0,
        pack_pounce: 0.0,
        mosa_hold: 0.0,
        spawn: (1.5, 1.5),
        exit_idx: None,
        time: 0.0,
        motes: 0,
        prune_at: 0.0,
        swam_yet: false,
        next_id: 1,
        dmg_dealt: 0.0,
        dmg_taken: 0.0,
        interrupts: 0,
        punish_bites: 0,
        roar_stuns: 0,
        eggs_pts: 0,
        dinos_pts: 0,
        meat_pts: 0,
    };

    let mut free = Vec::new();
    let mut tree_cells = Vec::new();
    for y in 0..height {
        let row = lvl.grid.get(y).map(|s| s.as_str()).unwrap_or("");
        let f_row = lvl.floors.get(y).map(|s| s.as_str()).unwrap_or("");
        let f_chars: Vec<char> = f_row.chars().collect();
        for (x, ch) in row.chars().take(width).enumerate() {
            let i = y * width + x;
            let ov_key = f_chars
                .get(x)
                .copied()
                .and_then(crate::constants::floor_char_to_key);
            let (d, f_idx) = if ch == 'D' || ch == 'v' {
                (DEEP, 7u8)
            } else if ch == '~' {
                (SHALLOW, 1u8)
            } else if let Some(fk) = ov_key {
                let d_ov = if fk == "water" { SHALLOW } else { DRY };
                (d_ov, crate::constants::floor_key_to_idx(fk))
            } else {
                (base_depth, default_floor_idx)
            };
            w.depth[i] = d;
            w.floor_tex[i] = f_idx;
            if f_idx != default_floor_idx || d != base_depth {
                w.mixed_floor = true;
            }
            let t = char_to_wall_tile(ch);
            w.tiles[i] = t;
            if t == 6 {
                w.doors.insert(
                    i,
                    Door {
                        open: 0.0,
                        locked: false,
                        moving: false,
                        nagged: false,
                        close_t: 0.0,
                    },
                );
            } else if t == 7 {
                w.doors.insert(
                    i,
                    Door {
                        open: 0.0,
                        locked: true,
                        moving: false,
                        nagged: false,
                        close_t: 0.0,
                    },
                );
                w.key_needed = true;
            }
            if t != 0 {
                continue;
            }
            let cx = x as f32 + 0.5;
            let cy = y as f32 + 0.5;
            match ch {
                'P' => w.spawn = (cx, cy),
                'r' | 't' | 'p' | 'c' | 'b' | 'v' | 'C' | 'X' | 'S' => {
                    if let Some((dt, boss)) = dino_tile_spec(ch) {
                        w.spawn_dino(dt, cx, cy, boss, rng);
                    }
                }
                '$' => {
                    w.spawn_item(ItemType::Egg, cx, cy, rng);
                    w.eggs_total += 1;
                }
                'm' => w.spawn_item(ItemType::Meat, cx, cy, rng),
                'k' => w.spawn_item(ItemType::Key, cx, cy, rng),
                's' => w.spawn_item(ItemType::Star, cx, cy, rng),
                'U' => w.spawn_item(ItemType::StarContainer, cx, cy, rng),
                'H' => w.spawn_item(ItemType::HeartContainer, cx, cy, rng),
                'T' => tree_cells.push((cx, cy)),
                '~' | 'D' => {}
                'E' => {
                    let id = w.alloc_id();
                    let exit_i = w.things.len();
                    w.things.push(Thing {
                        id,
                        kind: ThingKind::Exit,
                        alive: true,
                        x: cx,
                        y: cy,
                        spr: "exit",
                        frame: 0,
                        scale: 0.95,
                        v_off: 0.02,
                        sink: 0.0,
                        bright: true,
                        mote: false,
                        solid: false,
                        col_r: 0.0,
                        item_type: None,
                        bob: 0.0,
                        dino_type: None,
                        hp: 0.0,
                        max_hp: 0.0,
                        state: DinoState::Sleep,
                        t: 0.0,
                        phase: 0.0,
                        flash: 0.0,
                        stun: 0.0,
                        hit_done: false,
                        angle: 0.0,
                        is_boss: false,
                        tell: 0.0,
                        int_cd: 0.0,
                        parry_t: 0.0,
                        stomp_t: 0.0,
                        stomp_cd: 0.0,
                        spawn_tile: None,
                        side: 0.0,
                        flank: 0.0,
                        orbit: 0.0,
                        crouch: 0.0,
                        leap: 0.0,
                        leap_x: 0.0,
                        leap_y: 0.0,
                        backoff: 0.0,
                        coil: 0.0,
                        lunging: 0.0,
                        lunge_x: 0.0,
                        lunge_y: 0.0,
                        recover: 0.0,
                        rearing: 0.0,
                        charging: 0.0,
                        charge_x: 0.0,
                        charge_y: 0.0,
                        pawing: 0.0,
                        trike_charging: 0.0,
                        swoop: 0.0,
                        swoop_cd: None,
                        swoop_x: 0.0,
                        swoop_y: 0.0,
                        spin: 0.0,
                        spun: 0.0,
                        spray_t: 0.0,
                        overheat: false,
                        fire_cd: 0.0,
                        gun_cd: 0.0,
                        inhale: 0.0,
                        ember_t: 0.0,
                        roar_t: 0.0,
                        breath: 0.0,
                        fire_t: 0.0,
                        aim: 0.0,
                        vx: 0.0,
                        vy: 0.0,
                        h: 0.0,
                        vh: 0.0,
                        g: 0.0,
                        size: 0.0,
                        life: 0.0,
                        dur: 0.0,
                        from: None,
                        to: None,
                    });
                    w.exit_idx = Some(exit_i);
                }
                _ => free.push((cx, cy)),
            }
        }
    }

    // Initialize runtime spawn triggers & pre-account their dinos/eggs in totals and score budget.
    for tr in &lvl.triggers {
        if let Some((dt, is_boss)) = dino_tile_spec(tr.spawn_ch) {
            let _ = (dt, is_boss);
            w.dinos_total += tr.count as usize;
        } else if tr.spawn_ch == '$' {
            w.eggs_total += tr.count as usize;
        }
        w.triggers.push(RuntimeTrigger {
            def: tr.clone(),
            armed: false,
            timer: tr.delay.max(0.0),
            fired: false,
            death_pos: None,
        });
    }

    for (cx, cy) in tree_cells {
        w.spawn_tree(cx, cy);
    }

    w.goal_met = crate::combat::goal_done(&w);
    if let Some(ei) = w.exit_idx {
        w.things[ei].alive = w.goal_met;
    }

    // Automatic floor-type & depth biome litter (never hardcoded to floor index `idx`).
    // Deterministic hash from floor surface, dimensions, tiles & depth so editor edits update litter cleanly.
    let mut seed_h: u32 = 0x811C_9DC5;
    for b in w.floor_by_depth_keys[0].bytes() {
        seed_h = (seed_h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    seed_h = (seed_h ^ w.width as u32).wrapping_mul(0x0100_0193);
    seed_h = (seed_h ^ w.height as u32).wrapping_mul(0x0100_0193);
    for (i, &t) in w.tiles.iter().enumerate() {
        seed_h = (seed_h ^ ((t as u32) << (i & 7))).wrapping_mul(0x0100_0193);
    }
    for (i, &dp) in w.depth.iter().enumerate() {
        if dp != 0 {
            seed_h = (seed_h ^ ((dp as u32) << ((i + 3) & 7))).wrapping_mul(0x0100_0193);
        }
    }
    let mut decor_rng = Rng::new(seed_h.max(1));

    let decor_metrics = |kind: &'static str| -> (f32, f32) {
        match kind {
            "tuft" => (0.42, 0.02),
            "wildflower" => (0.42, 0.02),
            "lilypad" => (0.46, 0.02),
            "cinder" => (0.44, 0.02),
            "rubble" => (0.46, 0.02),
            "scrap" => (0.46, 0.02),
            "torch" => (0.85, -0.05),
            "reeds" => (0.82, 0.04),
            "stump" => (0.68, 0.04),
            "fern" => (0.52, 0.04),
            "bones" => (0.52, 0.04),
            _ => (0.48, 0.03),
        }
    };

    let push_decor = |w: &mut World, x: f32, y: f32, kind: &'static str| {
        let (scale, v_off) = decor_metrics(kind);
        let id = w.alloc_id();
        w.things.push(Thing {
            id,
            kind: ThingKind::Decor,
            alive: true,
            x,
            y,
            spr: kind,
            frame: 0,
            scale,
            v_off,
            sink: 0.0,
            bright: kind == "torch",
            mote: false,
            solid: false,
            col_r: 0.0,
            item_type: None,
            bob: 0.0,
            dino_type: None,
            hp: 0.0,
            max_hp: 0.0,
            state: DinoState::Sleep,
            t: 0.0,
            phase: 0.0,
            flash: 0.0,
            stun: 0.0,
            hit_done: false,
            angle: 0.0,
            is_boss: false,
            tell: 0.0,
            int_cd: 0.0,
            parry_t: 0.0,
            stomp_t: 0.0,
            stomp_cd: 0.0,
            spawn_tile: None,
            side: 0.0,
            flank: 0.0,
            orbit: 0.0,
            crouch: 0.0,
            leap: 0.0,
            leap_x: 0.0,
            leap_y: 0.0,
            backoff: 0.0,
            coil: 0.0,
            lunging: 0.0,
            lunge_x: 0.0,
            lunge_y: 0.0,
            recover: 0.0,
            rearing: 0.0,
            charging: 0.0,
            charge_x: 0.0,
            charge_y: 0.0,
            pawing: 0.0,
            trike_charging: 0.0,
            swoop: 0.0,
            swoop_cd: None,
            swoop_x: 0.0,
            swoop_y: 0.0,
            spin: 0.0,
            spun: 0.0,
            spray_t: 0.0,
            overheat: false,
            fire_cd: 0.0,
            gun_cd: 0.0,
            inhale: 0.0,
            ember_t: 0.0,
            roar_t: 0.0,
            breath: 0.0,
            fire_t: 0.0,
            aim: 0.0,
            vx: 0.0,
            vy: 0.0,
            h: 0.0,
            vh: 0.0,
            g: 0.0,
            size: 0.0,
            life: 0.0,
            dur: 0.0,
            from: None,
            to: None,
        });
    };

    let tree_coords: Vec<(f32, f32)> = w
        .things
        .iter()
        .filter(|t| t.kind == ThingKind::Tree && t.alive)
        .map(|t| (t.x, t.y))
        .collect();

    // Pass A: Anchor matching ground litter around tree roots (grass tufts nestle right at tree bases!)
    for (tx, ty) in tree_coords {
        let dp = w.depth_at(tx, ty);
        if dp == DEEP {
            continue;
        }
        let tile_floor = w.floor_key_at(tx, ty);
        let (chance, max_count, pool): (f32, usize, &[&'static str]) =
            if tile_floor == "water" || (w.mixed_floor && dp == SHALLOW) {
                (0.65, 1, &["reeds", "lilypad"])
            } else {
                match tile_floor {
                    "grass" => (0.75, 2, &["tuft", "tuft", "wildflower"]),
                    "mud" => (0.55, 1, &["fern", "reeds"]),
                    "wood" => (0.0, 0, &[]),
                    "ash" => (0.50, 1, &["cinder"]),
                    "tile" => (0.50, 1, &["rubble"]),
                    "plate" => (0.50, 1, &["scrap"]),
                    _ => (0.40, 1, &["rubble"]),
                }
            };
        if !pool.is_empty() && decor_rng.next_f32() < chance {
            let count = if max_count > 1 && decor_rng.next_f32() < 0.65 {
                2
            } else {
                1
            };
            let base_ang = decor_rng.next_f32() * TAU;
            for k in 0..count {
                let ang = base_ang + (k as f32) * (std::f32::consts::PI * 0.85) + (decor_rng.next_f32() - 0.5) * 0.6;
                let dist = 0.34 + decor_rng.next_f32() * 0.18;
                let lx = tx + ang.cos() * dist;
                let ly = ty + ang.sin() * dist;
                if !w.solid_at(lx, ly) && w.depth_at(lx, ly) != DEEP {
                    let kind = pool[decor_rng.index(pool.len())];
                    push_decor(&mut w, lx, ly, kind);
                }
            }
        }
    }

    // Pass B: Percentage-based scatter across eligible open floor tiles by surface type & water depth.
    let door_indices: Vec<usize> = w.doors.keys().copied().collect();
    let mut scatter_count = 0usize;
    let max_scatter = 55usize;
    let mut free_order = free;
    // Shuffle deterministically so the cap distributes evenly across the entire map.
    for i in (1..free_order.len()).rev() {
        let j = decor_rng.index(i + 1);
        free_order.swap(i, j);
    }
    for p in free_order {
        if scatter_count >= max_scatter {
            break;
        }
        if (p.0 - w.spawn.0).abs() + (p.1 - w.spawn.1).abs() < 2.2 {
            continue;
        }
        let dp = w.depth_at(p.0, p.1);
        if dp == DEEP {
            continue;
        }
        if is_blocked_passage_raw(&w.tiles, w.width, w.height, &door_indices, p.0, p.1) {
            continue;
        }
        let tile_floor = w.floor_key_at(p.0, p.1);
        let (chance, pool): (f32, &[&'static str]) =
            if tile_floor == "water" || (w.mixed_floor && dp == SHALLOW) {
                (0.08, &["lilypad", "lilypad", "reeds", "reeds"])
            } else {
                match tile_floor {
                    "grass" => (
                        0.09,
                        &[
                            "tuft",
                            "tuft",
                            "tuft",
                            "wildflower",
                            "wildflower",
                            "fern",
                            "fern",
                            "stump",
                        ],
                    ),
                    "mud" => (0.06, &["fern", "reeds", "bones"]),
                    "wood" => (0.015, &["bones"]),
                    "ash" => (0.08, &["cinder", "cinder", "cinder", "bones", "torch"]),
                    "tile" => (0.05, &["rubble", "rubble", "bones", "torch"]),
                    "plate" => (0.07, &["scrap", "scrap", "scrap", "cinder", "torch"]),
                    _ => (0.06, &["rubble", "bones"]),
                }
            };
        if decor_rng.next_f32() < chance {
            let jx = p.0 + (decor_rng.next_f32() - 0.5) * 0.44;
            let jy = p.1 + (decor_rng.next_f32() - 0.5) * 0.44;
            let (fx, fy) = if !w.solid_at(jx, jy) && w.depth_at(jx, jy) != DEEP {
                (jx, jy)
            } else {
                (p.0, p.1)
            };
            let kind = pool[decor_rng.index(pool.len())];
            push_decor(&mut w, fx, fy, kind);
            scatter_count += 1;
        }
    }

    // Silence unused warning for helper
    let _ = is_boss_tile;
    w
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeKind {
    Heart,
    Star,
}

#[derive(Debug, Clone, Copy)]
pub struct UpgradeFx {
    pub kind: UpgradeKind,
    pub slot_idx: i32,
    pub t: f32,
    pub dur: f32,
}

/// Complete headless game state (owns levels, world, player, RNG, menus, audio events).
pub struct GameState {
    pub levels: Vec<LevelDef>,
    pub factory_levels: Vec<LevelDef>,
    pub set: Settings,
    pub mode: GameMode,
    pub cur_level: usize,
    pub total_score: u32,
    pub floor_start_score: u32,
    pub floor_start_roars: i32,
    pub floor_start_max_roars: i32,
    pub floor_start_max_hp: f32,
    pub single_floor_mode: bool,
    pub shared_level: Option<LevelDef>,
    pub playing_shared: bool,
    pub shared_prompted: bool,
    pub run_floors: Vec<Option<crate::storage::FloorBest>>,
    pub run_total_time: f32,
    pub victory_new_record: bool,
    pub playtesting: bool,
    pub ed_edited_running: bool,
    pub ed_prev_mode: GameMode,
    pub ed_run_key: String,
    pub world: Option<World>,
    pub player: Player,
    pub input: InputState,
    pub msgs: Vec<HudMessage>,
    pub tip_at: HashMap<&'static str, f32>,
    pub shake: f32,
    pub hitstop: f32,
    pub upgrade_fx: Option<UpgradeFx>,
    pub impact_fx: f32,
    pub roar_fx: f32,
    pub hit_fx: f32,
    pub heal_fx: f32,
    pub music_heat: f32,
    pub last_bonus: u32,
    pub last_report: Option<FloorScoreReport>,
    pub clear_tally: ClearTally,
    pub rng: Rng,
    pub audio_events: Vec<AudioEvent>,
    pub persist_saves: bool,
    pub pad_seen: bool,
    pub pad_on: bool,
    pub touch_on: bool,
    pub pad_connected: bool,
    pub pad_name: Option<String>,
    pub clear_wait: f32,
    pub status_sub: Option<String>,
    pub should_quit: bool,
    pub pending_mode: Option<GameMode>,
    pub music_hush_req: bool,
    pub update_status: crate::updater::UpdateStatus,
}

impl GameState {
    pub fn new(factory_levels: Vec<LevelDef>, set: Settings, seed: u32) -> Self {
        let level_count = factory_levels.len();
        Self {
            levels: factory_levels.clone(),
            factory_levels,
            set,
            mode: GameMode::Press,
            cur_level: 0,
            total_score: 0,
            floor_start_score: 0,
            floor_start_roars: 1,
            floor_start_max_roars: 1,
            floor_start_max_hp: 60.0,
            single_floor_mode: false,
            shared_level: None,
            playing_shared: false,
            shared_prompted: false,
            run_floors: vec![None; level_count],
            run_total_time: 0.0,
            victory_new_record: false,
            playtesting: false,
            ed_edited_running: false,
            ed_prev_mode: GameMode::Title,
            ed_run_key: String::new(),
            world: None,
            player: Player::default(),
            input: InputState::default(),
            msgs: Vec::new(),
            tip_at: HashMap::new(),
            shake: 0.0,
            hitstop: 0.0,
            upgrade_fx: None,
            impact_fx: 0.0,
            roar_fx: 0.0,
            hit_fx: 0.0,
            heal_fx: 0.0,
            music_heat: 0.0,
            last_bonus: 0,
            last_report: None,
            clear_tally: ClearTally::default(),
            rng: Rng::new(seed),
            audio_events: Vec::new(),
            persist_saves: true,
            pad_seen: false,
            pad_on: false,
            touch_on: false,
            pad_connected: false,
            pad_name: None,
            clear_wait: 0.0,
            status_sub: None,
            should_quit: false,
            pending_mode: None,
            music_hush_req: false,
            update_status: crate::updater::UpdateStatus::Idle,
        }
    }

    pub fn say(&mut self, text: impl Into<String>, big: bool) {
        let msg = text.into();
        let extra = (msg.chars().count().saturating_sub(24) as f32 * 0.045).min(2.2);
        let life = if big { 5.2 + extra } else { 4.2 + extra };
        if let Some(existing) = self.msgs.iter_mut().find(|m| m.text == msg) {
            existing.t = 0.0;
            existing.life = life;
            existing.big = big;
            return;
        }
        self.msgs.push(HudMessage {
            text: msg,
            t: 0.0,
            life,
            big,
        });
        if self.msgs.len() > 2 {
            self.msgs.remove(0);
        }
    }

    pub fn tip(&mut self, key: &'static str, text: &'static str) {
        let now = match self.world {
            Some(ref w) => w.time,
            None => return,
        };
        if let Some(&last) = self.tip_at.get(key) {
            if (now - last).abs() < 8.0 {
                return;
            }
        }
        self.tip_at.insert(key, now);
        self.say(text, false);
    }

    pub fn save_set(&self) {
        if self.persist_saves {
            save_settings(&self.set);
        }
    }

    pub fn scale_pts(&self, pts: u32) -> u32 {
        if self.set.easy {
            ((pts as f32) * 0.6).round() as u32
        } else {
            pts
        }
    }

    pub fn floor_select_loadout(factory: &[LevelDef], idx: usize) -> (f32, i32) {
        let mut h_count = 0usize;
        let mut u_count = 0usize;
        for lvl in factory.iter().take(idx.min(factory.len())) {
            for row in &lvl.grid {
                for ch in row.chars() {
                    if ch == 'H' {
                        h_count += 1;
                    } else if ch == 'U' {
                        u_count += 1;
                    }
                }
            }
            for tr in &lvl.triggers {
                if tr.spawn_ch == 'H' {
                    h_count += tr.count as usize;
                } else if tr.spawn_ch == 'U' {
                    u_count += tr.count as usize;
                }
            }
        }
        (
            (60.0 + h_count as f32 * 20.0).min(100.0),
            (1 + u_count as i32).min(3),
        )
    }

    pub fn s_rank_count(&self) -> usize {
        self.set
            .floor_best
            .iter()
            .filter(|b| b.rank == "S")
            .count()
    }

    pub fn campaign_overall_rank(&self) -> &'static str {
        let n = self.levels.len().max(1);
        let mut sum = 0u32;
        let mut all_s = true;
        for i in 0..n {
            let tier = self
                .run_floors
                .get(i)
                .and_then(|o| o.as_ref())
                .map(|b| crate::storage::rank_tier(&b.rank))
                .unwrap_or(1); // D fallback for missing entries
            if tier < 5 {
                all_s = false;
            }
            sum += tier as u32;
        }
        let avg = sum as f32 / n as f32;
        if !self.set.easy && (all_s || avg >= 4.75) {
            "S"
        } else if !self.set.easy && avg >= 3.8 {
            "A"
        } else if avg >= 2.8 {
            "B"
        } else if avg >= 1.8 {
            "C"
        } else {
            "D"
        }
    }

    pub fn load_shared_level(&mut self, raw: &str) -> bool {
        let Some(base) = self.factory_levels.first() else {
            return false;
        };
        if let Some(lvl) = crate::levels::parse_import_level(raw, base) {
            self.shared_level = Some(lvl);
            self.shared_prompted = false;
            true
        } else {
            false
        }
    }

    pub fn start_shared_level(&mut self) {
        let Some(lvl) = self.shared_level.clone() else {
            return;
        };
        self.playtesting = false;
        self.playing_shared = true;
        self.single_floor_mode = false;
        self.total_score = 0;
        self.floor_start_score = 0;
        self.player.eggs = 0;
        self.player.max_hp = 80.0;
        self.player.hp = 80.0;
        self.player.max_roars = 2;
        self.player.roars = 2;
        self.player.roar_meter = 0.0;
        self.load_level_def(0, lvl, false);
    }

    pub fn start_floor_select(&mut self, idx: usize) {
        let idx = idx.min(self.levels.len().saturating_sub(1));
        self.playtesting = false;
        self.playing_shared = false;
        self.single_floor_mode = true;
        let (max_hp, max_roars) = Self::floor_select_loadout(&self.factory_levels, idx);
        self.total_score = 0;
        self.player.eggs = 0;
        self.player.max_hp = max_hp;
        self.player.hp = max_hp;
        self.player.max_roars = max_roars;
        self.player.roars = max_roars;
        self.player.roar_meter = 0.0;
        self.load_level(idx, false);
    }

    pub fn save_run(&mut self, floor: usize, score: u32, roars: i32, max_roars: i32, max_hp: f32) {
        if self.playtesting || self.single_floor_mode || self.playing_shared {
            return;
        }
        self.set.run = if floor > 0 && floor < self.levels.len() {
            Some(crate::storage::SavedRun {
                floor,
                score,
                roars,
                max_roars: max_roars.clamp(1, 3),
                max_hp: max_hp.clamp(60.0, 100.0),
                easy: self.set.easy,
                run_floors: self.run_floors.clone(),
            })
        } else {
            None
        };
        self.save_set();
    }

    pub fn start_game(&mut self, easy: bool) {
        self.set.easy = easy;
        self.save_set();
        self.playtesting = false;
        self.single_floor_mode = false;
        self.playing_shared = false;
        self.total_score = 0;
        self.cur_level = 0;
        self.run_floors = vec![None; self.levels.len()];
        self.run_total_time = 0.0;
        self.victory_new_record = false;
        self.player.eggs = 0;
        self.player.max_roars = 1;
        self.player.roars = 1;
        self.player.roar_meter = 0.0;
        self.player.max_hp = 60.0;
        self.player.hp = 60.0;
        self.load_level(0, false);
    }

    pub fn continue_game(&mut self) {
        let Some(g) = self.set.run.clone() else {
            return;
        };
        self.set.easy = g.easy;
        self.playtesting = false;
        self.single_floor_mode = false;
        self.playing_shared = false;
        self.total_score = g.score;
        self.run_floors = g.run_floors;
        if self.run_floors.len() < self.levels.len() {
            self.run_floors.resize(self.levels.len(), None);
        }
        self.victory_new_record = false;
        self.player.eggs = 0;
        self.player.max_roars = g.max_roars.clamp(1, 3);
        self.player.roars = g.roars.clamp(0, self.player.max_roars);
        self.player.roar_meter = 0.0;
        self.player.max_hp = g.max_hp.clamp(60.0, 100.0);
        self.player.hp = self.player.max_hp;
        self.load_level(g.floor, false);
    }

    pub fn load_level(&mut self, idx: usize, retry: bool) {
        if self.playing_shared {
            if let Some(lvl) = self.shared_level.clone() {
                self.load_level_def(0, lvl, retry);
                return;
            }
            self.playing_shared = false;
        }
        let idx = idx.min(self.levels.len().saturating_sub(1));
        if !self.playtesting && idx > self.set.unlocked_floor {
            self.set.unlocked_floor = idx;
            self.save_set();
        }
        let lvl = self.levels[idx].clone();
        self.load_level_def(idx, lvl, retry);
    }

    fn load_level_def(&mut self, idx: usize, lvl: LevelDef, retry: bool) {
        if retry {
            self.total_score = self.floor_start_score;
            self.player.max_roars = self.floor_start_max_roars.clamp(1, 3);
            self.player.roars = self.floor_start_roars.clamp(0, self.player.max_roars);
            self.player.max_hp = self.floor_start_max_hp.clamp(60.0, 100.0);
        } else {
            self.floor_start_score = self.total_score;
            self.floor_start_max_roars = self.player.max_roars.clamp(1, 3);
            self.floor_start_roars = self.player.roars.clamp(0, self.floor_start_max_roars);
            self.floor_start_max_hp = self.player.max_hp.clamp(60.0, 100.0);
        }
        self.player.roar_meter = 0.0;
        self.save_run(
            idx,
            self.floor_start_score,
            self.floor_start_roars,
            self.floor_start_max_roars,
            self.floor_start_max_hp,
        );
        self.ed_edited_running = false;
        self.cur_level = idx;
        self.music_heat = 0.0;
        self.tip_at.clear();
        self.msgs.clear();
        self.shake = 0.0;
        self.hitstop = 0.0;
        self.upgrade_fx = None;
        self.impact_fx = 0.0;
        self.roar_fx = 0.0;
        self.hit_fx = 0.0;
        self.heal_fx = 0.0;
        self.status_sub = None;
        self.last_report = None;
        self.clear_tally = ClearTally::default();

        let w = build_level(idx, &lvl, &mut self.rng);
        self.player.x = w.spawn.0;
        self.player.y = w.spawn.1;
        self.player.max_hp = self.player.max_hp.clamp(60.0, 100.0);
        self.player.hp = self.player.max_hp;
        self.player.keys = 0;
        self.player.atk = None;
        self.player.atk_buf = None;
        self.player.inv_t = 0.0;
        self.player.pitch = 0.0;
        self.player.look_pitch = 0.0;
        self.player.eye = 0.5;
        self.player.swim = 0.0;
        self.player.was_deep = false;
        self.player.lava_push_x = 0.0;
        self.player.lava_push_y = 0.0;
        self.player.view = if self.set.behind { 1.0 } else { 0.0 };

        // Face the most open direction
        let mut best_a = 0.0f32;
        let mut best_d = -1.0f32;
        for a in 0..8 {
            let ang = a as f32 * TAU / 8.0;
            let mut d = 0.0f32;
            while d < 6.0 && !w.solid_at(self.player.x + ang.cos() * d, self.player.y + ang.sin() * d)
            {
                d += 0.25;
            }
            if d > best_d {
                best_d = d;
                best_a = ang;
            }
        }
        self.player.ang = best_a;
        self.player.update_basis();
        self.player.cam_ang = self.player.ang;
        self.player.cam_hold_t = 0.0;
        self.player.shake_off = 0.0;
        self.sync_cam_opts();
        let desired_back = self.set.behind_dist.clamp(BEHIND_BACK_MIN, BEHIND_BACK_MAX);
        self.player.cam_back = if matches!(
            self.set.behind_cam_mode,
            crate::storage::BehindCamMode::Translucent | crate::storage::BehindCamMode::Peephole
        ) {
            desired_back
        } else {
            crate::render::spring_arm_back(&self.player, &w, desired_back)
        };
        self.player.fp_arms = if crate::render::is_first_person_effective(&self.player, &w) {
            1.0
        } else {
            0.0
        };

        let sub = w.def.sub.clone();
        self.world = Some(w);
        self.mode = GameMode::Play;
        // Floor title and live Goal pill stay permanently at top center; only toast the flavor subtitle.
        if !sub.is_empty() {
            self.say(sub, true);
        }
    }

    pub fn level_clear(&mut self) {
        self.mode = GameMode::Clear;
        self.clear_wait = 0.7;
        self.audio_events.push(AudioEvent::Sfx(crate::events::SfxKind::Win));

        let mut report = {
            let easy = self.set.easy;
            let scale = |pts: u32| -> u32 {
                if easy { ((pts as f32) * 0.6).round() as u32 } else { pts }
            };
            let w = self.world.as_ref().unwrap();
            let all_eggs_bonus = scale(if w.eggs_total > 0 && w.eggs >= w.eggs_total {
                500
            } else {
                0
            });
            let dmg_dealt = w.dmg_dealt.round() as u32;
            let dmg_dealt_pts = scale(dmg_dealt / 2);
            let interrupt_pts = scale(w.interrupts * 75);
            let punish_pts = scale(w.punish_bites * 50);
            let roar_stun_pts = scale(w.roar_stuns * 40);
            let has_boss = w.things.iter().any(|t| t.kind == ThingKind::Dino && t.is_boss)
                || w.triggers.iter().any(|tr| is_boss_tile(tr.def.spawn_ch));
            let par_secs = 48.0 + (w.dinos_total as f32 * 6.0) + if has_boss { 30.0 } else { 0.0 };
            let time_pts = scale((((par_secs - w.time).max(0.0) * 4.0).round() as u32).min(450));
            let no_hit_bonus = scale(if w.dmg_taken <= 0.01 { 300 } else { 0 });
            let dmg_taken = w.dmg_taken.round() as u32;
            let dmg_taken_pen = scale(dmg_taken * 5);
            let raw_bonus = all_eggs_bonus
                + dmg_dealt_pts
                + interrupt_pts
                + punish_pts
                + roar_stun_pts
                + time_pts
                + no_hit_bonus;
            let floor_bonus = raw_bonus.saturating_sub(dmg_taken_pen);
            let floor_total = w.eggs_pts + w.dinos_pts + w.meat_pts + floor_bonus;
            // Rank is evaluated against Normal base_possible, excluding RNG meat bonus.
            let rank_score = floor_total.saturating_sub(w.meat_pts);
            let mut unfired_dino_pts = 0u32;
            let mut unfired_dmg_pts = 0u32;
            for tr in &w.triggers {
                if tr.fired {
                    continue;
                }
                if let Some((dt, is_boss)) = dino_tile_spec(tr.def.spawn_ch) {
                    let def = dt.def();
                    let base_hp = if dt == DinoType::Carnotaurus && !is_boss {
                        205.0
                    } else {
                        def.hp
                    };
                    let hp = if is_boss && dt != DinoType::King && dt != DinoType::Spino {
                        (base_hp * 1.4).floor()
                    } else {
                        base_hp
                    };
                    unfired_dino_pts += def.pts * tr.def.count;
                    unfired_dmg_pts += ((hp.round() as u32) / 2) * tr.def.count;
                }
            }
            let possible_dinos_pts: u32 = w
                .things
                .iter()
                .filter(|t| t.kind == ThingKind::Dino)
                .filter_map(|t| t.dino_type.map(|dt| dt.def().pts))
                .sum::<u32>()
                + unfired_dino_pts;
            let possible_dmg_pts: u32 = w
                .things
                .iter()
                .filter(|t| t.kind == ThingKind::Dino)
                .map(|t| (t.max_hp.round() as u32) / 2)
                .sum::<u32>()
                + unfired_dmg_pts;
            let possible_eggs_pts: u32 =
                w.eggs_total as u32 * 50 + if w.eggs_total > 0 { 500 } else { 0 };
            let base_possible =
                (possible_eggs_pts + possible_dinos_pts + possible_dmg_pts).max(800);
            let style_target: u32 =
                300 + (w.dinos_total as u32 * 30) + if has_boss { 220 } else { 0 };
            let s_dmg_cap: u32 = if has_boss { 40 } else { 25 };
            let rank = if !easy
                && rank_score >= base_possible + (style_target * 55) / 100
                && dmg_taken <= s_dmg_cap
            {
                "S"
            } else if !easy && rank_score * 100 >= base_possible * 88 {
                "A"
            } else if rank_score * 100 >= base_possible * 58 {
                "B"
            } else if rank_score * 100 >= base_possible * 36 {
                "C"
            } else {
                "D"
            };

            FloorScoreReport {
                floor_idx: self.cur_level,
                floor_name: w.def.name.clone(),
                easy,
                eggs: w.eggs,
                eggs_total: w.eggs_total,
                eggs_pts: w.eggs_pts,
                all_eggs_bonus,
                scared: w.scared,
                dinos_total: w.dinos_total,
                dinos_pts: w.dinos_pts,
                meat_pts: w.meat_pts,
                dmg_dealt,
                dmg_dealt_pts,
                dmg_taken,
                dmg_taken_pen,
                no_hit_bonus,
                interrupts: w.interrupts,
                interrupt_pts,
                punish_bites: w.punish_bites,
                punish_pts,
                roar_stuns: w.roar_stuns,
                roar_stun_pts,
                time_secs: w.time,
                par_secs,
                time_pts,
                floor_bonus,
                floor_total,
                rank,
                floor_best: floor_total,
                is_new_best: false,
            }
        };

        self.total_score += report.floor_bonus;
        self.last_bonus = report.all_eggs_bonus;
        let total = self.total_score;

        let last = self.cur_level >= self.levels.len() - 1;
        if !self.playtesting && !self.playing_shared {
            if self.set.floor_best.len() < self.levels.len() {
                self.set
                    .floor_best
                    .resize(self.levels.len(), crate::storage::FloorBest::default());
            }
            if let Some(slot) = self.set.floor_best.get_mut(self.cur_level) {
                if report.floor_total > slot.score {
                    report.is_new_best = true;
                    slot.score = report.floor_total;
                }
                if crate::storage::rank_tier(report.rank) > crate::storage::rank_tier(&slot.rank) {
                    slot.rank = report.rank.to_string();
                }
                report.floor_best = slot.score;
            }
            if !self.single_floor_mode {
                let next_unlock = (self.cur_level + 1).min(self.levels.len().saturating_sub(1));
                self.set.unlocked_floor = self.set.unlocked_floor.max(next_unlock);
                if last {
                    self.set.campaign_cleared = true;
                }
                if self.run_floors.len() < self.levels.len() {
                    self.run_floors.resize(self.levels.len(), None);
                }
                if let Some(rf) = self.run_floors.get_mut(self.cur_level) {
                    *rf = Some(crate::storage::FloorBest {
                        score: report.floor_total,
                        rank: report.rank.to_string(),
                    });
                }
                self.run_total_time += report.time_secs;
            }
            self.save_set();
        }
        self.last_report = Some(report);
        self.clear_tally = ClearTally {
            intro_t: 0.42,
            ..ClearTally::default()
        };

        let next_floor = if last { 0 } else { self.cur_level + 1 };
        let roars = self.player.roars;
        let max_roars = self.player.max_roars;
        let max_hp = self.player.max_hp;
        if !self.playtesting && !self.single_floor_mode && !self.playing_shared {
            if last {
                self.victory_new_record = total > self.set.best;
                if total > self.set.best {
                    self.set.best = total;
                }
                self.set.run = None;
                self.save_set();
            } else {
                self.save_run(next_floor, total, roars, max_roars, max_hp);
            }
        }
    }

    pub fn game_over(&mut self) {
        self.upgrade_fx = None;
        self.mode = GameMode::Dead;
        self.clear_wait = 0.7;
        self.audio_events.push(AudioEvent::Sfx(crate::events::SfxKind::Lose));
    }

    pub fn toggle_music(&mut self) {
        self.set.music = !self.set.music;
        self.save_set();
        if self.mode == GameMode::Play {
            self.say(if self.set.music { "Music on" } else { "Music off" }, false);
        }
    }

    pub fn sync_cam_opts(&mut self) {
        self.player.behind_cam_mode = self.set.behind_cam_mode;
        self.player.desired_back = self.set.behind_dist.clamp(BEHIND_BACK_MIN, BEHIND_BACK_MAX);
        if self.set.behind_cam_mode != crate::storage::BehindCamMode::SteadyArm {
            self.player.cam_ang = self.player.ang;
            self.player.cam_hold_t = 0.0;
        }
    }

    pub fn toggle_view(&mut self) {
        self.set.behind = !self.set.behind;
        self.save_set();
        if self.mode == GameMode::Play {
            self.say(
                if self.set.behind {
                    "View from behind"
                } else {
                    "Through your own eyes"
                },
                false,
            );
        } else {
            self.player.view = if self.set.behind { 1.0 } else { 0.0 };
            self.player.fp_arms = if self.set.behind { 0.0 } else { 1.0 };
        }
    }

    pub fn emit_dino_sfx(&mut self, dino_idx: usize, kind: crate::events::SfxKind) {
        if let Some(ref w) = self.world {
            if let Some(t) = w.things.get(dino_idx) {
                self.audio_events.push(AudioEvent::DinoSfx {
                    dino_id: t.id,
                    x: t.x,
                    y: t.y,
                    kind,
                });
            }
        }
    }

    pub fn push_sfx(&mut self, kind: crate::events::SfxKind) {
        self.audio_events.push(AudioEvent::Sfx(kind));
    }

    pub fn push_rumble(&mut self, weak: f32, strong: f32, ms: u32) {
        if self.set.rumble {
            self.audio_events.push(AudioEvent::Rumble { weak, strong, ms });
        }
    }

    pub fn tick_clear(&mut self, dt: f32) {
        if self.mode != GameMode::Clear {
            return;
        }
        let Some((targets, floor_total, grade, is_new_best)) = self
            .last_report
            .as_ref()
            .map(|r| (r.row_targets(), r.floor_total, r.rank_grade(), r.is_new_best))
        else {
            return;
        };

        for fl in &mut self.clear_tally.row_flash {
            if *fl > 0.0 {
                *fl = (*fl - dt * 4.0).max(0.0);
            }
        }
        if self.clear_tally.rank_shown && self.clear_tally.rank_pop < 1.0 {
            self.clear_tally.rank_pop = (self.clear_tally.rank_pop + dt / 0.34).min(1.0);
        }
        if self.clear_tally.done {
            return;
        }

        if self.clear_tally.intro_t > 0.0 {
            self.clear_tally.intro_t -= dt;
            if self.clear_tally.intro_t <= 0.0 {
                self.clear_tally.intro_t = 0.0;
                self.clear_tally.row_dur = tally_row_duration(targets[0]);
            }
            return;
        }

        if self.clear_tally.active_row < 8 {
            let i = self.clear_tally.active_row;
            let target = targets[i];
            let dur = self.clear_tally.row_dur.max(0.08);
            self.clear_tally.row_t += dt;
            let u = (self.clear_tally.row_t / dur).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - u) * (1.0 - u);
            self.clear_tally.row_shown_pts[i] = (target as f32 * eased).round() as i32;

            let sum: i32 = self.clear_tally.row_shown_pts[..=i].iter().sum();
            self.clear_tally.shown_floor_score = sum.max(0) as u32;

            if target != 0 && u < 1.0 {
                self.clear_tally.tick_cd -= dt;
                if self.clear_tally.tick_cd <= 0.0 {
                    let step = self.clear_tally.tick_step;
                    self.clear_tally.tick_step = step.saturating_add(1).min(15);
                    self.clear_tally.tick_cd = 0.048;
                    self.push_sfx(crate::events::SfxKind::TallyTick(step));
                }
            }

            if self.clear_tally.row_t >= dur + 0.06 {
                self.clear_tally.row_shown_pts[i] = target;
                self.clear_tally.row_flash[i] = 1.0;
                let lock_sum: i32 = self.clear_tally.row_shown_pts[..=i].iter().sum();
                self.clear_tally.shown_floor_score = lock_sum.max(0) as u32;
                if target != 0 {
                    self.push_sfx(crate::events::SfxKind::TallyRow(target >= 0));
                } else {
                    self.push_sfx(crate::events::SfxKind::TallyTick(2));
                }
                self.clear_tally.active_row += 1;
                self.clear_tally.row_t = 0.0;
                self.clear_tally.tick_cd = 0.0;
                self.clear_tally.tick_step = 0;
                if self.clear_tally.active_row < 8 {
                    self.clear_tally.row_dur = tally_row_duration(targets[self.clear_tally.active_row]);
                } else {
                    self.clear_tally.rank_wait = 0.26;
                }
            }
            return;
        }

        if !self.clear_tally.rank_shown {
            self.clear_tally.rank_wait -= dt;
            if self.clear_tally.rank_wait <= 0.0 {
                self.clear_tally.rank_shown = true;
                self.clear_tally.rank_pop = 0.0;
                self.clear_tally.shown_floor_score = floor_total;
                self.push_sfx(crate::events::SfxKind::RankSlam(grade));
                self.push_rumble(0.45, 0.25, 160);
                if is_new_best {
                    self.clear_tally.new_best_wait = 0.22;
                }
            }
            return;
        }

        if is_new_best && !self.clear_tally.new_best_shown {
            self.clear_tally.new_best_wait -= dt;
            if self.clear_tally.new_best_wait <= 0.0 {
                self.clear_tally.new_best_shown = true;
                self.push_sfx(crate::events::SfxKind::NewBest);
                self.clear_tally.done = true;
            }
        } else if self.clear_tally.rank_pop >= 1.0 {
            self.clear_tally.done = true;
        }
    }

    pub fn skip_clear_tally(&mut self) {
        let Some((targets, floor_total, grade, is_new_best)) = self
            .last_report
            .as_ref()
            .map(|r| (r.row_targets(), r.floor_total, r.rank_grade(), r.is_new_best))
        else {
            self.clear_tally.done = true;
            return;
        };
        let was_rank_shown = self.clear_tally.rank_shown;
        self.clear_tally.intro_t = 0.0;
        self.clear_tally.active_row = 8;
        self.clear_tally.row_t = 0.0;
        self.clear_tally.row_shown_pts = targets;
        self.clear_tally.row_flash = [0.0; 8];
        self.clear_tally.shown_floor_score = floor_total;
        self.clear_tally.rank_shown = true;
        self.clear_tally.rank_pop = 1.0;
        self.clear_tally.new_best_shown = is_new_best;
        self.clear_tally.done = true;
        self.clear_wait = self.clear_wait.max(0.18);
        if !was_rank_shown {
            self.push_sfx(crate::events::SfxKind::RankSlam(grade));
        }
    }
}
