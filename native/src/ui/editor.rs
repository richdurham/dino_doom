use crate::audio::music::TRACKS;
use crate::constants::{
    ed_tile_info, hex_color, rgba, CEIL_TEXS, ED_PALETTE, EDITOR_SIZES, EdPattern, EdTileInfo,
    FLOOR_TEXS, INK, MAX_MAP, MH, MIN_MAP, MW,
};
use crate::levels::{
    clean_level, goal_of, grid_dims, pad_grid, pad_grid_to, ExitGoal, LevelDef, SpawnAt,
    SpawnTrigger, TriggerCond,
};
use crate::math::clamp;
#[cfg(not(target_arch = "wasm32"))]
use crate::storage::exports_dir;
use crate::storage::save_custom_levels;
use crate::ui::{Canvas, FontCache, Rect, TextAlign, UH, UW};
use crate::validation::get_editor_validation_with_triggers;
use crate::world::{GameMode, GameState};

const GRID_X: i32 = 16;
const GRID_Y: i32 = 44;
const GRID_SIDE: i32 = 456;

const TRIGGER_SPAWN_CHARS: [char; 13] = [
    'r', 't', 'p', 'c', 'b', 'v', 'C', 'X', 'S', '$', 'm', 'k', 's',
];

#[derive(Debug, Clone)]
pub enum EditorAction {
    SelectFloor(usize),
    SelectTile(char),
    Paint { x: usize, y: usize, erase: bool },
    CycleFloorTex,
    CycleCeilTex,
    CycleSize,
    CycleGoal,
    ToggleBossKey,
    CycleMusic,
    ToggleListen,
    AdjustCeilH(f32),
    FocusName,
    SetPanel(EditorPanel),
    AddTrigger,
    SelectTrigger(usize),
    DeleteTrigger,
    TrCycleCond,
    TrCycleSpawn,
    TrCycleCount,
    TrCycleAt,
    TrCycleDelay,
    TrCycleAfter,
    TrPickTarget,
    TrPickSpawn,
    Playtest,
    ConfirmPlaytest,
    ExportJson,
    ImportJson,
    ResetFloor,
    ConfirmReset,
    CancelConfirm,
    Close,
}

#[derive(Debug, Clone)]
pub struct EditorHitbox {
    pub rect: Rect,
    pub action: EditorAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorConfirm {
    None,
    Reset,
    PlaytestWithErrors,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorFocus {
    Grid,
    Ui,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorPanel {
    Palette,
    Triggers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridPickMode {
    None,
    TriggerTarget,
    TriggerSpawn,
}

pub struct EditorState {
    pub floor_idx: usize,
    pub active_char: char,
    pub grid: Vec<String>,
    pub cursor: (usize, usize),
    pub focus: EditorFocus,
    pub panel: EditorPanel,
    pub selected_trigger: usize,
    pub pick_mode: GridPickMode,
    pub ui_focus: usize,
    pub confirm_yes: bool,
    pub hover: Option<(usize, usize)>,
    pub drawing: bool,
    pub erase: bool,
    pub dirty: bool,
    pub last_cell: Option<(usize, usize)>,
    pub editing_name: bool,
    pub listen_track: Option<&'static str>,
    pub note: String,
    pub confirm: EditorConfirm,
    pub hitboxes: Vec<EditorHitbox>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            floor_idx: 0,
            active_char: '#',
            grid: vec![".".repeat(MW); MH],
            cursor: (1, 1),
            focus: EditorFocus::Grid,
            panel: EditorPanel::Palette,
            selected_trigger: 0,
            pick_mode: GridPickMode::None,
            ui_focus: 0,
            confirm_yes: true,
            hover: None,
            drawing: false,
            erase: false,
            dirty: false,
            last_cell: None,
            editing_name: false,
            listen_track: None,
            note: String::new(),
            confirm: EditorConfirm::None,
            hitboxes: Vec::new(),
        }
    }
}

impl EditorState {
    pub fn dims(&self) -> (usize, usize) {
        grid_dims(&self.grid)
    }

    fn cell_size(&self) -> f32 {
        let (gw, gh) = self.dims();
        GRID_SIDE as f32 / gw.max(gh).max(1) as f32
    }

    pub fn open(&mut self, gs: &mut GameState, floor_idx: usize) {
        let idx = floor_idx.min(gs.levels.len().saturating_sub(1));
        gs.ed_prev_mode = gs.mode;
        if gs.mode == GameMode::Play || gs.mode == GameMode::Paused {
            gs.ed_run_key = gs.levels[gs.cur_level].level_key();
        }
        gs.mode = GameMode::Editor;
        self.confirm = EditorConfirm::None;
        self.confirm_yes = true;
        self.focus = EditorFocus::Grid;
        self.pick_mode = GridPickMode::None;
        self.editing_name = false;
        self.drawing = false;
        self.last_cell = None;
        self.load_floor(gs, idx);
    }

    pub fn load_floor(&mut self, gs: &GameState, floor_idx: usize) {
        let idx = floor_idx.min(gs.levels.len().saturating_sub(1));
        self.floor_idx = idx;
        let lvl = &gs.levels[idx];
        self.grid = pad_grid(&lvl.grid);
        self.selected_trigger = 0;
        self.pick_mode = GridPickMode::None;
        self.cursor = (1, 1);
        'find_p: for (y, row) in self.grid.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if ch == 'P' {
                    self.cursor = (x, y);
                    break 'find_p;
                }
            }
        }
        if self.listen_track.is_some() {
            self.listen_track = TRACKS.iter().find(|t| t.id == lvl.music).map(|t| t.id);
        }
        self.note = format!("Editing Floor {}: {}", idx + 1, lvl.name);
    }

    pub fn resize_floor(&mut self, gs: &mut GameState, new_w: usize, new_h: usize) {
        let new_w = new_w.clamp(MIN_MAP, MAX_MAP);
        let new_h = new_h.clamp(MIN_MAP, MAX_MAP);
        let (old_w, old_h) = self.dims();
        let border_ch = self
            .grid
            .first()
            .and_then(|r| r.chars().next())
            .filter(|c| *c != '.')
            .unwrap_or('#');

        let mut next: Vec<Vec<char>> = vec![vec!['.'; new_w]; new_h];
        for y in 0..new_h {
            for x in 0..new_w {
                if x == 0 || y == 0 || x == new_w - 1 || y == new_h - 1 {
                    next[y][x] = border_ch;
                } else if y < old_h.saturating_sub(1) && x < old_w.saturating_sub(1) {
                    if let Some(ch) = self.grid[y].chars().nth(x) {
                        next[y][x] = ch;
                    }
                }
            }
        }
        self.grid = next
            .into_iter()
            .map(|r| r.into_iter().collect::<String>())
            .collect();
        self.cursor.0 = self.cursor.0.min(new_w - 1);
        self.cursor.1 = self.cursor.1.min(new_h - 1);
        for tr in &mut gs.levels[self.floor_idx].triggers {
            tr.target_x = tr.target_x.min(new_w - 1);
            tr.target_y = tr.target_y.min(new_h - 1);
            tr.spawn_x = tr.spawn_x.min(new_w - 1);
            tr.spawn_y = tr.spawn_y.min(new_h - 1);
        }
        self.save_current(gs);
        self.note = format!("Resized floor to {new_w}x{new_h}");
    }

    pub fn move_cursor(&mut self, dir: i8) {
        let (gw, gh) = self.dims();
        match dir {
            1 => self.cursor.1 = self.cursor.1.saturating_sub(1),
            2 => self.cursor.1 = (self.cursor.1 + 1).min(gh - 1),
            3 => self.cursor.0 = self.cursor.0.saturating_sub(1),
            4 => self.cursor.0 = (self.cursor.0 + 1).min(gw - 1),
            _ => {}
        }
    }

    pub fn cycle_brush(&mut self, delta: isize) {
        let len = ED_PALETTE.len() as isize;
        let cur = ED_PALETTE
            .iter()
            .position(|p| p.ch == self.active_char)
            .unwrap_or(0) as isize;
        let next = ((cur + delta).rem_euclid(len)) as usize;
        self.active_char = ED_PALETTE[next].ch;
        self.note = format!("Brush: {} ({})", ED_PALETTE[next].label, self.active_char);
    }

    pub fn cycle_floor(&mut self, gs: &mut GameState, delta: isize) {
        let len = gs.levels.len() as isize;
        if len <= 0 {
            return;
        }
        let next = ((self.floor_idx as isize + delta).rem_euclid(len)) as usize;
        self.save_current(gs);
        self.load_floor(gs, next);
    }

    pub fn pick_under_cursor(&mut self) {
        let (cx, cy) = self.cursor;
        if let Some(ch) = self.grid.get(cy).and_then(|r| r.chars().nth(cx)) {
            if let Some(info) = ED_PALETTE.iter().find(|p| p.ch == ch) {
                self.active_char = info.ch;
                self.note = format!("Picked: {} ({})", info.label, info.ch);
            }
        }
    }

    pub fn move_ui_focus(&mut self, dir: i8) {
        if self.hitboxes.is_empty() {
            self.ui_focus = 0;
            return;
        }
        if self.ui_focus >= self.hitboxes.len() {
            self.ui_focus = 0;
        }
        let a = self.hitboxes[self.ui_focus].rect;
        let ax = a.x as f32 + a.w as f32 * 0.5;
        let ay = a.y as f32 + a.h as f32 * 0.5;
        let side = dir == 3 || dir == 4;
        let sign = if dir == 1 || dir == 3 { -1.0 } else { 1.0 };

        let mut best: Option<usize> = None;
        let mut best_score = f32::INFINITY;
        for (i, hb) in self.hitboxes.iter().enumerate() {
            if i == self.ui_focus {
                continue;
            }
            let b = hb.rect;
            let bx = b.x as f32 + b.w as f32 * 0.5;
            let by = b.y as f32 + b.h as f32 * 0.5;
            let dx = bx - ax;
            let dy = by - ay;
            let along = if side { dx * sign } else { dy * sign };
            let off = if side { dy.abs() } else { dx.abs() };
            if along < 6.0 || (side && off > (a.h.max(b.h) as f32) * 0.65) {
                continue;
            }
            let score = along * 3.0 + off;
            if score < best_score {
                best_score = score;
                best = Some(i);
            }
        }
        if let Some(i) = best {
            self.ui_focus = i;
        }
    }

    pub fn toggle_focus(&mut self) {
        match self.focus {
            EditorFocus::Grid => {
                self.focus = EditorFocus::Ui;
                if let Some(idx) = self
                    .hitboxes
                    .iter()
                    .position(|h| matches!(h.action, EditorAction::SelectTile(ch) if ch == self.active_char))
                {
                    self.ui_focus = idx;
                } else if self.ui_focus >= self.hitboxes.len() {
                    self.ui_focus = 0;
                }
            }
            EditorFocus::Ui => {
                self.focus = EditorFocus::Grid;
                self.editing_name = false;
            }
        }
    }

    pub fn save_current(&self, gs: &mut GameState) {
        let (_, gh) = self.dims();
        if self.grid.len() != gh || self.floor_idx >= gs.levels.len() {
            return;
        }
        gs.levels[self.floor_idx].grid = self.grid.clone();
        if gs.persist_saves {
            save_custom_levels(&gs.levels, &gs.factory_levels);
        }
    }

    pub fn close(&mut self, gs: &mut GameState) {
        self.listen_track = None;
        self.editing_name = false;
        self.pick_mode = GridPickMode::None;
        self.confirm = EditorConfirm::None;
        self.save_current(gs);
        if gs.ed_prev_mode == GameMode::Play || gs.ed_prev_mode == GameMode::Paused {
            gs.ed_edited_running = gs.levels[gs.cur_level].level_key() != gs.ed_run_key;
            gs.mode = GameMode::Paused;
        } else {
            gs.mode = GameMode::Title;
        }
    }

    pub fn handle_grid_pick(&mut self, gs: &mut GameState, gx: usize, gy: usize) -> bool {
        if self.pick_mode == GridPickMode::None {
            return false;
        }
        if let Some(tr) = gs.levels[self.floor_idx]
            .triggers
            .get_mut(self.selected_trigger)
        {
            match self.pick_mode {
                GridPickMode::TriggerTarget => {
                    tr.target_x = gx;
                    tr.target_y = gy;
                    tr.target_ch = None;
                    self.note = format!("Trigger #{} target set to ({gx},{gy})", tr.id);
                }
                GridPickMode::TriggerSpawn => {
                    tr.spawn_x = gx;
                    tr.spawn_y = gy;
                    tr.at = SpawnAt::Tile;
                    self.note = format!("Trigger #{} spawn set to ({gx},{gy})", tr.id);
                }
                GridPickMode::None => {}
            }
        }
        self.pick_mode = GridPickMode::None;
        self.drawing = false;
        self.last_cell = None;
        self.save_current(gs);
        true
    }

    pub fn paint_cell(&mut self, gs: &mut GameState, gx: usize, gy: usize, ch: char) {
        let (gw, gh) = self.dims();
        if gx >= gw || gy >= gh {
            return;
        }
        if self.handle_grid_pick(gs, gx, gy) {
            return;
        }
        let mut row: Vec<char> = self.grid[gy].chars().collect();
        while row.len() < gw {
            row.push('.');
        }
        if row[gx] == ch {
            return;
        }
        if ch == 'P' || ch == 'E' {
            for r_str in &mut self.grid {
                let mut rc: Vec<char> = r_str.chars().collect();
                for c in &mut rc {
                    if *c == ch {
                        *c = '.';
                    }
                }
                *r_str = rc.into_iter().collect();
            }
            row = self.grid[gy].chars().collect();
        }
        row[gx] = ch;
        self.grid[gy] = row.into_iter().collect();
        gs.levels[self.floor_idx].grid = self.grid.clone();
        self.dirty = true;
    }

    pub fn paint_line(&mut self, gs: &mut GameState, x0: usize, y0: usize, x1: usize, y1: usize, ch: char) {
        if self.pick_mode != GridPickMode::None {
            return;
        }
        let dx = x1 as isize - x0 as isize;
        let dy = y1 as isize - y0 as isize;
        let n = dx.abs().max(dy.abs());
        if ch == 'P' || ch == 'E' || n == 0 {
            self.paint_cell(gs, x1, y1, ch);
            return;
        }
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let gx = (x0 as f32 + dx as f32 * t).round() as usize;
            let gy = (y0 as f32 + dy as f32 * t).round() as usize;
            self.paint_cell(gs, gx, gy, ch);
        }
    }

    pub fn end_stroke(&mut self, gs: &mut GameState) {
        self.drawing = false;
        self.last_cell = None;
        if self.dirty {
            self.dirty = false;
            if gs.persist_saves {
                save_custom_levels(&gs.levels, &gs.factory_levels);
            }
        }
    }

    pub fn export_json(&self, gs: &GameState) -> String {
        let lvl = &gs.levels[self.floor_idx];
        let payload = serde_json::json!({
            "name": lvl.name,
            "sub": lvl.sub,
            "floor": lvl.floor,
            "ceil": lvl.ceil,
            "ceilH": lvl.ceil_h,
            "goal": goal_of(lvl).as_str(),
            "bossKey": lvl.boss_key,
            "music": lvl.music,
            "triggers": lvl.triggers,
            "grid": self.grid,
        });
        serde_json::to_string_pretty(&payload).unwrap_or_default()
    }

    pub fn export_to_disk(&mut self, gs: &GameState) -> String {
        let json = self.export_json(gs);
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(dir) = exports_dir() {
                let _ = std::fs::create_dir_all(&dir);
                let safe_name: String = gs.levels[self.floor_idx]
                    .name
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                    .collect();
                let path = dir.join(format!("floor_{}_{}.json", self.floor_idx, safe_name));
                if std::fs::write(&path, &json).is_ok() {
                    self.note = format!("Copied JSON & saved {}", path.file_name().unwrap().to_string_lossy());
                } else {
                    self.note = "Copied level JSON to clipboard!".to_string();
                }
            } else {
                self.note = "Copied level JSON to clipboard!".to_string();
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.note = "Copied level JSON & started download!".to_string();
        }
        json
    }

    pub fn import_from_str(&mut self, gs: &mut GameState, raw: &str) -> Result<(), &'static str> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("Clipboard is empty.");
        }
        let imported: Option<LevelDef> = match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(serde_json::Value::Array(arr)) if (MIN_MAP..=MAX_MAP).contains(&arr.len()) => {
                let mut lvl = gs.levels[self.floor_idx].clone();
                let grid_raw: Vec<String> = arr
                    .iter()
                    .map(|v| v.as_str().unwrap_or("").to_string())
                    .collect();
                let (gw, gh) = grid_dims(&grid_raw);
                lvl.grid = pad_grid_to(&grid_raw, gw, gh);
                Some(lvl)
            }
            Ok(val) => clean_level(&val, &gs.levels[self.floor_idx]),
            Err(_) => {
                let lines: Vec<String> = trimmed
                    .lines()
                    .map(|l| l.trim().trim_matches(|c| c == '"' || c == '\'' || c == ',').to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                if (MIN_MAP..=MAX_MAP).contains(&lines.len()) {
                    let mut lvl = gs.levels[self.floor_idx].clone();
                    lvl.grid = pad_grid(&lines);
                    Some(lvl)
                } else {
                    None
                }
            }
        };

        let Some(new_lvl) = imported else {
            return Err("Import needs 16..32 grid or valid level JSON.");
        };
        gs.levels[self.floor_idx] = new_lvl;
        self.grid = gs.levels[self.floor_idx].grid.clone();
        self.selected_trigger = 0;
        if self.listen_track.is_some() {
            self.listen_track = TRACKS
                .iter()
                .find(|t| t.id == gs.levels[self.floor_idx].music)
                .map(|t| t.id);
        }
        self.save_current(gs);
        self.note = "Level imported from clipboard!".to_string();
        Ok(())
    }

    pub fn reset_floor(&mut self, gs: &mut GameState) {
        gs.levels[self.floor_idx] = gs.factory_levels[self.floor_idx].clone();
        self.load_floor(gs, self.floor_idx);
        if gs.persist_saves {
            save_custom_levels(&gs.levels, &gs.factory_levels);
        }
        self.note = format!("Floor {} reset to default.", self.floor_idx + 1);
        self.confirm = EditorConfirm::None;
    }

    pub fn cell_from_point(&self, px: i32, py: i32) -> Option<(usize, usize)> {
        let (gw, gh) = self.dims();
        let cell = self.cell_size();
        let map_w = gw as f32 * cell;
        let map_h = gh as f32 * cell;
        if (px as f32) < GRID_X as f32
            || (py as f32) < GRID_Y as f32
            || (px as f32) >= GRID_X as f32 + map_w
            || (py as f32) >= GRID_Y as f32 + map_h
        {
            return None;
        }
        let gx = ((px - GRID_X) as f32 / cell) as usize;
        let gy = ((py - GRID_Y) as f32 / cell) as usize;
        Some((gx.min(gw - 1), gy.min(gh - 1)))
    }

    pub fn apply_action(&mut self, gs: &mut GameState, action: EditorAction) {
        match action {
            EditorAction::SelectFloor(i) => {
                self.save_current(gs);
                self.load_floor(gs, i);
            }
            EditorAction::SelectTile(ch) => {
                self.active_char = ch;
                self.pick_mode = GridPickMode::None;
                self.editing_name = false;
            }
            EditorAction::Paint { x, y, erase } => {
                let ch = if erase { '.' } else { self.active_char };
                self.paint_cell(gs, x, y, ch);
            }
            EditorAction::CycleFloorTex => {
                let cur = &gs.levels[self.floor_idx].floor;
                let idx = FLOOR_TEXS.iter().position(|&f| f == cur.as_str()).unwrap_or(0);
                gs.levels[self.floor_idx].floor = FLOOR_TEXS[(idx + 1) % FLOOR_TEXS.len()].to_string();
                self.save_current(gs);
            }
            EditorAction::CycleCeilTex => {
                let cur = &gs.levels[self.floor_idx].ceil;
                let idx = CEIL_TEXS.iter().position(|&f| f == cur.as_str()).unwrap_or(0);
                gs.levels[self.floor_idx].ceil = CEIL_TEXS[(idx + 1) % CEIL_TEXS.len()].to_string();
                self.save_current(gs);
            }
            EditorAction::CycleSize => {
                let (gw, gh) = self.dims();
                let cur = gw.max(gh);
                let next_idx = EDITOR_SIZES
                    .iter()
                    .position(|&s| s == cur)
                    .map(|i| (i + 1) % EDITOR_SIZES.len())
                    .unwrap_or(0);
                let ns = EDITOR_SIZES[next_idx];
                self.resize_floor(gs, ns, ns);
            }
            EditorAction::CycleGoal => {
                let cur = goal_of(&gs.levels[self.floor_idx]);
                let idx = ExitGoal::ALL.iter().position(|&g| g == cur).unwrap_or(0);
                let next = ExitGoal::ALL[(idx + 1) % ExitGoal::ALL.len()];
                gs.levels[self.floor_idx].goal = Some(next.as_str().to_string());
                gs.levels[self.floor_idx].boss = None;
                self.save_current(gs);
            }
            EditorAction::ToggleBossKey => {
                let bk = !gs.levels[self.floor_idx].boss_key;
                gs.levels[self.floor_idx].boss_key = bk;
                self.save_current(gs);
            }
            EditorAction::CycleMusic => {
                let cur = &gs.levels[self.floor_idx].music;
                let idx = TRACKS.iter().position(|t| t.id == cur.as_str()).unwrap_or(0);
                let next = TRACKS[(idx + 1) % TRACKS.len()].id;
                gs.levels[self.floor_idx].music = next.to_string();
                if self.listen_track.is_some() {
                    self.listen_track = Some(next);
                } else {
                    self.note = format!("Track: {}", TRACKS[(idx + 1) % TRACKS.len()].name);
                }
                self.save_current(gs);
            }
            EditorAction::ToggleListen => {
                if self.listen_track.is_some() {
                    self.listen_track = None;
                    gs.music_hush_req = true;
                } else {
                    let cur = gs.levels[self.floor_idx].music.clone();
                    self.listen_track = TRACKS.iter().find(|t| t.id == cur.as_str()).map(|t| t.id);
                    if let Some(id) = self.listen_track {
                        if let Some(m) = TRACKS.iter().find(|t| t.id == id) {
                            self.note = format!("Listening: {} (calm 20s -> hunted)", m.name);
                        }
                    }
                }
            }
            EditorAction::AdjustCeilH(v) => {
                gs.levels[self.floor_idx].ceil_h = clamp(v, 1.0, 4.0);
                self.save_current(gs);
            }
            EditorAction::FocusName => {
                self.editing_name = !self.editing_name;
            }
            EditorAction::SetPanel(p) => {
                self.panel = p;
                self.pick_mode = GridPickMode::None;
                self.editing_name = false;
            }
            EditorAction::AddTrigger => {
                let triggers = &mut gs.levels[self.floor_idx].triggers;
                if triggers.len() < 16 {
                    let next_id = triggers.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                    let (cx, cy) = self.cursor;
                    triggers.push(SpawnTrigger::default_new(next_id, cx, cy));
                    self.selected_trigger = triggers.len() - 1;
                    self.note = format!("Added trigger #{next_id}");
                    self.save_current(gs);
                }
            }
            EditorAction::SelectTrigger(i) => {
                self.selected_trigger = i;
                self.pick_mode = GridPickMode::None;
            }
            EditorAction::DeleteTrigger => {
                let triggers = &mut gs.levels[self.floor_idx].triggers;
                if self.selected_trigger < triggers.len() {
                    let removed = triggers.remove(self.selected_trigger);
                    if self.selected_trigger >= triggers.len() && !triggers.is_empty() {
                        self.selected_trigger = triggers.len() - 1;
                    }
                    self.pick_mode = GridPickMode::None;
                    self.note = format!("Deleted trigger #{}", removed.id);
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleCond => {
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    let i = TriggerCond::ALL.iter().position(|&c| c == tr.cond).unwrap_or(0);
                    tr.cond = TriggerCond::ALL[(i + 1) % TriggerCond::ALL.len()];
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleSpawn => {
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    let i = TRIGGER_SPAWN_CHARS.iter().position(|&c| c == tr.spawn_ch).unwrap_or(0);
                    tr.spawn_ch = TRIGGER_SPAWN_CHARS[(i + 1) % TRIGGER_SPAWN_CHARS.len()];
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleCount => {
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    tr.count = if tr.count >= 4 { 1 } else { tr.count + 1 };
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleAt => {
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    let i = SpawnAt::ALL.iter().position(|&a| a == tr.at).unwrap_or(0);
                    tr.at = SpawnAt::ALL[(i + 1) % SpawnAt::ALL.len()];
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleDelay => {
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    const DELAYS: [f32; 5] = [0.0, 0.5, 1.0, 2.0, 3.5];
                    let i = DELAYS.iter().position(|&d| (d - tr.delay).abs() < 0.2).unwrap_or(0);
                    tr.delay = DELAYS[(i + 1) % DELAYS.len()];
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleAfter => {
                let ids: Vec<u32> = gs.levels[self.floor_idx]
                    .triggers
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.selected_trigger)
                    .map(|(_, t)| t.id)
                    .collect();
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    if ids.is_empty() {
                        tr.after_id = None;
                    } else {
                        let next = match tr.after_id {
                            None => Some(ids[0]),
                            Some(cur) => {
                                let pos = ids.iter().position(|&id| id == cur);
                                match pos {
                                    Some(p) if p + 1 < ids.len() => Some(ids[p + 1]),
                                    _ => None,
                                }
                            }
                        };
                        tr.after_id = next;
                    }
                    self.save_current(gs);
                }
            }
            EditorAction::TrPickTarget => {
                self.pick_mode = GridPickMode::TriggerTarget;
                self.focus = EditorFocus::Grid;
                self.note = "Click or press Space on target enemy tile".to_string();
            }
            EditorAction::TrPickSpawn => {
                self.pick_mode = GridPickMode::TriggerSpawn;
                self.focus = EditorFocus::Grid;
                self.note = "Click or press Space on spawn tile".to_string();
            }
            EditorAction::Playtest => {
                let lvl = &gs.levels[self.floor_idx];
                let val = get_editor_validation_with_triggers(
                    &self.grid,
                    goal_of(lvl),
                    lvl.boss_key,
                    lvl.floor == "water",
                    &lvl.triggers,
                );
                if !val.valid {
                    self.confirm = EditorConfirm::PlaytestWithErrors;
                    self.confirm_yes = true;
                } else {
                    self.apply_action(gs, EditorAction::ConfirmPlaytest);
                }
            }
            EditorAction::ConfirmPlaytest => {
                self.confirm = EditorConfirm::None;
                self.listen_track = None;
                self.save_current(gs);
                gs.playtesting = true;
                gs.total_score = 0;
                gs.player.eggs = 0;
                gs.player.max_roars = 1;
                gs.player.roars = 1;
                gs.player.roar_meter = 0.0;
                gs.load_level(self.floor_idx, false);
            }
            EditorAction::ExportJson | EditorAction::ImportJson => {}
            EditorAction::ResetFloor => {
                self.confirm = EditorConfirm::Reset;
                self.confirm_yes = true;
            }
            EditorAction::ConfirmReset => {
                self.reset_floor(gs);
            }
            EditorAction::CancelConfirm => {
                self.confirm = EditorConfirm::None;
            }
            EditorAction::Close => {
                self.close(gs);
            }
        }
    }
}

fn draw_tile_pattern(c: &mut Canvas, px: i32, py: i32, w: i32, h: i32, info: &EdTileInfo) {
    let acc = hex_color(info.accent);
    match info.pattern {
        EdPattern::Solid => {}
        EdPattern::StripesV => {
            c.fill_rect(px + 2, py, 3, h, acc);
            if w > 12 {
                c.fill_rect(px + 10, py, 3, h, acc);
            }
        }
        EdPattern::Bricks => {
            c.fill_rect(px, py + h / 3, w, 1, acc);
            c.fill_rect(px, py + (h * 2) / 3, w, 1, acc);
            c.fill_rect(px + w / 2, py, 1, h / 3, acc);
            c.fill_rect(px + w / 2, py + (h * 2) / 3, 1, h / 3, acc);
        }
        EdPattern::Grain => {
            c.fill_rect(px + 4, py, 1, h, acc);
            if w > 12 {
                c.fill_rect(px + 11, py, 1, h, acc);
            }
        }
        EdPattern::Crack => {
            c.draw_thick_line(px as f32 + 2.0, py as f32 + 2.0, px as f32 + w as f32 * 0.5, py as f32 + h as f32 * 0.5, 1.5, acc, 1.0);
            c.draw_thick_line(px as f32 + w as f32 * 0.5, py as f32 + h as f32 * 0.5, px as f32 + w as f32 - 3.0, py as f32 + h as f32 * 0.75, 1.5, acc, 1.0);
        }
        EdPattern::Speckle => {
            for (ox, oy) in [(3, 4), (11, 6), (6, 12), (14, 14)] {
                c.fill_rect(px + ox.min((w - 2).max(1)), py + oy.min((h - 2).max(1)), 2, 2, acc);
            }
        }
        EdPattern::Shimmer => {
            c.draw_thick_line(px as f32 + 1.0, py as f32 + h as f32 - 2.0, px as f32 + w as f32 - 2.0, py as f32 + 2.0, 2.0, acc, 0.9);
        }
        EdPattern::Ripple => {
            c.fill_rect(px + 2, py + h / 3, (w - 4).max(1), 1, acc);
            c.fill_rect(px + 3, py + (h * 2) / 3, (w - 6).max(1), 1, acc);
        }
    }
}

fn category_accent(ch: char) -> u32 {
    match ch {
        '#' | '%' | 'B' | 'L' | 'G' | 'W' | 'R' | 'M' | 'I' | '=' | 'K' => rgba(0xe0, 0xa4, 0x4a, 255),
        '.' | '~' | 'D' | 'T' => rgba(0x4f, 0x9c, 0xb4, 255),
        'r' | 't' | 'p' | 'c' | 'b' | 'v' | 'C' | 'X' | 'S' => rgba(0xff, 0x6b, 0x6b, 255),
        _ => rgba(0xa8, 0xdd, 0x6a, 255),
    }
}

#[allow(clippy::too_many_arguments)]
fn ed_btn(
    c: &mut Canvas,
    fonts: &mut FontCache,
    hitboxes: &mut Vec<EditorHitbox>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    label: &str,
    bg: u32,
    fg: u32,
    action: EditorAction,
) {
    let rect = Rect::new(x, y, w, h);
    let r = (bg & 0xff) as i32;
    let g = ((bg >> 8) & 0xff) as i32;
    let b = ((bg >> 16) & 0xff) as i32;
    let hi = rgba((r + 36).min(255) as u8, (g + 36).min(255) as u8, (b + 36).min(255) as u8, 255);
    let lo = rgba((r - 36).max(0) as u8, (g - 36).max(0) as u8, (b - 36).max(0) as u8, 255);
    let border = if bg == rgba(0xff, 0xd2, 0x3f, 255) { INK } else { rgba(216, 204, 176, 120) };
    c.fill_pixel_bevel_rect(x, y, w, h, bg, hi, lo, border);
    c.draw_text(
        fonts,
        label,
        x as f32 + w as f32 * 0.5,
        y as f32 + h as f32 * 0.5,
        12,
        fg,
        TextAlign::Center,
        1.0,
    );
    hitboxes.push(EditorHitbox { rect, action });
}

pub fn draw_editor(
    c: &mut Canvas,
    fonts: &mut FontCache,
    gs: &GameState,
    ed: &mut EditorState,
) {
    ed.hitboxes.clear();
    c.clear(rgba(0x0c, 0x1a, 0x13, 255));

    let lvl = &gs.levels[ed.floor_idx];
    let (gw, gh) = ed.dims();
    let cell = ed.cell_size();
    let val = get_editor_validation_with_triggers(
        &ed.grid,
        goal_of(lvl),
        lvl.boss_key,
        lvl.floor == "water",
        &lvl.triggers,
    );

    // Top bar
    c.fill_rect(0, 0, UW as i32, 36, rgba(0x13, 0x2b, 0x1f, 255));
    c.fill_rect(0, 34, UW as i32, 2, rgba(59, 99, 74, 220));
    c.draw_text_outlined(fonts, "Editor", 14.0, 18.0, 18, rgba(0xff, 0xd2, 0x3f, 255), INK, 1, TextAlign::Left, 1.0);

    for i in 0..gs.levels.len() {
        let bx = 108 + i as i32 * 28;
        let sel = i == ed.floor_idx;
        ed_btn(
            c,
            fonts,
            &mut ed.hitboxes,
            bx,
            6,
            24,
            24,
            &format!("{}", i + 1),
            if sel { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0x1b, 0x38, 0x28, 255) },
            if sel { INK } else { rgba(0xf7, 0xf0, 0xdd, 255) },
            EditorAction::SelectFloor(i),
        );
    }

    ed_btn(c, fonts, &mut ed.hitboxes, 316, 6, 82, 24, "Playtest", rgba(0x4f, 0xa6, 0x57, 255), rgba(255, 255, 255, 255), EditorAction::Playtest);
    ed_btn(c, fonts, &mut ed.hitboxes, 404, 6, 74, 24, "Export", rgba(0x20, 0x42, 0x31, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::ExportJson);
    ed_btn(c, fonts, &mut ed.hitboxes, 484, 6, 74, 24, "Import", rgba(0x20, 0x42, 0x31, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::ImportJson);
    ed_btn(c, fonts, &mut ed.hitboxes, 564, 6, 66, 24, "Reset", rgba(0x5a, 0x26, 0x26, 255), rgba(0xff, 0xc8, 0xc8, 255), EditorAction::ResetFloor);

    let (mode_lbl, mode_bg, mode_fg) = if ed.pick_mode != GridPickMode::None {
        ("PICK TILE", rgba(0x4a, 0x30, 0x10, 255), rgba(0x6e, 0xe0, 0xf5, 255))
    } else if ed.focus == EditorFocus::Grid {
        ("FOCUS: GRID", rgba(0x24, 0x4a, 0x2e, 255), rgba(0xa8, 0xdd, 0x6a, 255))
    } else {
        ("FOCUS: PANEL", rgba(0x4a, 0x3b, 0x16, 255), rgba(0xff, 0xd2, 0x3f, 255))
    };
    c.fill_pixel_bevel_rect(742, 6, 104, 24, mode_bg, rgba(60, 95, 70, 200), rgba(10, 20, 14, 240), mode_fg);
    c.draw_text(fonts, mode_lbl, 794.0, 18.0, 12, mode_fg, TextAlign::Center, 1.0);

    ed_btn(c, fonts, &mut ed.hitboxes, 852, 6, 94, 24, "Done (Esc)", rgba(0xff, 0xd2, 0x3f, 255), INK, EditorAction::Close);

    // Variable grid
    let map_w_px = (gw as f32 * cell).round() as i32;
    let map_h_px = (gh as f32 * cell).round() as i32;
    c.stroke_rect(GRID_X - 2, GRID_Y - 2, map_w_px + 4, map_h_px + 4, 2, rgba(0x4f, 0xa6, 0x57, 180));
    let glyph_sz = if gw.max(gh) > 28 { 9 } else if gw.max(gh) > 24 { 10 } else { 12 };
    for y in 0..gh {
        let row_chars: Vec<char> = ed.grid[y].chars().collect();
        for x in 0..gw {
            let ch = *row_chars.get(x).unwrap_or(&'.');
            let px = GRID_X + (x as f32 * cell) as i32;
            let py = GRID_Y + (y as f32 * cell) as i32;
            let cw = cell.ceil() as i32;
            let issue = val.tree_issues.contains_key(&(y * gw + x));

            if issue {
                c.fill_rect(px, py, cw, cw, rgba(0x66, 0x14, 0x14, 255));
                c.draw_thick_line(px as f32 + 1.0, py as f32 + 1.0, (px + cw - 1) as f32, (py + cw - 1) as f32, 2.0, rgba(0xff, 0xcc, 0x00, 255), 1.0);
                c.draw_thick_line((px + cw - 1) as f32, py as f32 + 1.0, px as f32 + 1.0, (py + cw - 1) as f32, 2.0, rgba(0xff, 0xcc, 0x00, 255), 1.0);
            } else if ch == '.' {
                c.fill_rect(px, py, cw, cw, rgba(0x10, 0x1c, 0x15, 255));
            } else if let Some(info) = ed_tile_info(ch) {
                c.fill_rect(px, py, cw, cw, hex_color(info.color));
                draw_tile_pattern(c, px, py, cw, cw, info);
            } else {
                c.fill_rect(px, py, cw, cw, rgba(0x22, 0x22, 0x22, 255));
            }

            c.stroke_rect(px, py, cw, cw, 1, rgba(255, 255, 255, 18));
            if ch != '.' {
                let mut s_buf = [0u8; 4];
                let ch_s = ch.encode_utf8(&mut s_buf);
                c.draw_text_outlined(
                    fonts,
                    ch_s,
                    px as f32 + cw as f32 * 0.5,
                    py as f32 + cw as f32 * 0.5,
                    glyph_sz,
                    rgba(255, 255, 255, 255),
                    rgba(0, 0, 0, 180),
                    1,
                    TextAlign::Center,
                    1.0,
                );
            }
        }
    }

    // Trigger markers overlaid on the grid
    for (i, tr) in lvl.triggers.iter().enumerate() {
        let sel = i == ed.selected_trigger && ed.panel == EditorPanel::Triggers;
        if tr.at == SpawnAt::Tile && tr.spawn_x < gw && tr.spawn_y < gh {
            let px = GRID_X + (tr.spawn_x as f32 * cell) as i32;
            let py = GRID_Y + (tr.spawn_y as f32 * cell) as i32;
            let cw = cell.ceil() as i32;
            let col = if sel { rgba(0x6e, 0xe0, 0xf5, 255) } else { rgba(0x6e, 0xe0, 0xf5, 180) };
            c.stroke_rect(px + 1, py + 1, (cw - 2).max(2), (cw - 2).max(2), if sel { 2 } else { 1 }, col);
            c.draw_text_outlined(fonts, &format!("T{}", tr.id), px as f32 + cw as f32 * 0.5, py as f32 + cw as f32 * 0.5, 9, col, INK, 1, TextAlign::Center, 1.0);
        }
        if tr.cond == TriggerCond::KillEnemy && tr.target_ch.is_none() && tr.target_x < gw && tr.target_y < gh {
            let px = GRID_X + (tr.target_x as f32 * cell) as i32;
            let py = GRID_Y + (tr.target_y as f32 * cell) as i32;
            let cw = cell.ceil() as i32;
            let col = if sel { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0xff, 0xd2, 0x3f, 170) };
            c.stroke_rect(px + 1, py + 1, (cw - 2).max(2), (cw - 2).max(2), if sel { 2 } else { 1 }, col);
        }
    }

    // Cursor
    {
        let (cx, cy) = ed.cursor;
        let px = GRID_X + (cx as f32 * cell) as i32;
        let py = GRID_Y + (cy as f32 * cell) as i32;
        let cw = cell.ceil() as i32;
        if ed.focus == EditorFocus::Grid {
            let col = if ed.pick_mode != GridPickMode::None { rgba(0x6e, 0xe0, 0xf5, 255) } else { rgba(0xa8, 0xdd, 0x6a, 255) };
            c.stroke_rect(px, py, cw, cw, 2, col);
            c.stroke_rect(px - 1, py - 1, cw + 2, cw + 2, 1, rgba(0x10, 0x1c, 0x15, 220));
        } else {
            c.stroke_rect(px, py, cw, cw, 1, rgba(255, 255, 255, 130));
        }
    }
    if let Some((hx, hy)) = ed.hover {
        if ed.hover != Some(ed.cursor) || ed.focus != EditorFocus::Grid {
            let px = GRID_X + (hx as f32 * cell) as i32;
            let py = GRID_Y + (hy as f32 * cell) as i32;
            c.stroke_rect(px, py, cell.ceil() as i32, cell.ceil() as i32, 2, rgba(0xfb, 0xe4, 0x58, 255));
        }
    }

    // Bottom status bar under grid
    c.fill_pixel_panel(
        14,
        504,
        460,
        28,
        rgba(0x10, 0x22, 0x18, 245),
        rgba(59, 99, 74, 190),
        rgba(8, 16, 12, 245),
        rgba(120, 140, 126, 130),
    );
    let raw_status = if !val.errors.is_empty() {
        format!("! {}", val.errors.join(" • "))
    } else if !val.warnings.is_empty() {
        format!("i {}", val.warnings.join(" • "))
    } else {
        format!(
            "OK {gw}x{gh}: {} eggs, {} dinos, {} trig",
            val.counts.eggs,
            val.counts.dinos,
            lvl.triggers.len()
        )
    };
    let mut status_text = raw_status;
    while fonts.measure(&status_text, 12) > 300.0 && status_text.len() > 6 {
        status_text.pop();
        if fonts.measure(&status_text, 12) <= 290.0 {
            status_text.push_str("..");
            break;
        }
    }
    let status_col = if !val.errors.is_empty() {
        rgba(0xff, 0x7b, 0x7b, 255)
    } else {
        rgba(0xa8, 0xdd, 0x6a, 255)
    };
    c.draw_text(fonts, &status_text, 22.0, 518.0, 12, status_col, TextAlign::Left, 1.0);
    if let Some((hx, hy)) = ed.hover.or(Some(ed.cursor)) {
        if let Some(ch) = ed.grid.get(hy).and_then(|r| r.chars().nth(hx)) {
            let lbl = ed_tile_info(ch).map(|i| i.label).unwrap_or("Empty");
            c.draw_text(
                fonts,
                &format!("[{hx},{hy}] {lbl} ({ch})"),
                466.0,
                518.0,
                12,
                rgba(0xf7, 0xf0, 0xdd, 255),
                TextAlign::Right,
                1.0,
            );
        }
    }

    // Right sidebar: properties
    let sx = 490;
    let sw = 454;
    c.fill_pixel_panel(
        sx,
        44,
        sw,
        146,
        rgba(0x13, 0x26, 0x1c, 255),
        rgba(59, 99, 74, 210),
        rgba(8, 18, 13, 245),
        rgba(180, 170, 145, 130),
    );

    let name_rect = Rect::new(sx + 10, 52, 162, 26);
    c.fill_rounded_rect(name_rect.x, name_rect.y, name_rect.w, name_rect.h, 5, rgba(0x0b, 0x15, 0x10, 255));
    c.stroke_rounded_rect(
        name_rect.x,
        name_rect.y,
        name_rect.w,
        name_rect.h,
        5,
        1,
        if ed.editing_name { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(255, 255, 255, 50) },
    );
    let shown_name = if ed.editing_name {
        format!("{}|", lvl.name)
    } else {
        lvl.name.clone()
    };
    c.draw_text(fonts, &shown_name, (name_rect.x + 8) as f32, (name_rect.y + 13) as f32, 12, rgba(0xf7, 0xf0, 0xdd, 255), TextAlign::Left, 1.0);
    ed.hitboxes.push(EditorHitbox { rect: name_rect, action: EditorAction::FocusName });

    ed_btn(c, fonts, &mut ed.hitboxes, sx + 178, 52, 74, 26, &format!("{gw}x{gh}"), rgba(0x28, 0x4d, 0x3a, 255), rgba(0xff, 0xd2, 0x3f, 255), EditorAction::CycleSize);
    ed_btn(c, fonts, &mut ed.hitboxes, sx + 258, 52, 92, 26, &format!("Flr: {}", lvl.floor), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::CycleFloorTex);
    ed_btn(c, fonts, &mut ed.hitboxes, sx + 356, 52, 88, 26, &format!("Ceil: {}", lvl.ceil), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::CycleCeilTex);

    let h_lbl = format!("Ceil H: {:.2}x", lvl.ceil_h);
    c.draw_text(fonts, &h_lbl, (sx + 10) as f32, 99.0, 12, rgba(0xf7, 0xf0, 0xdd, 255), TextAlign::Left, 1.0);
    let ht = Rect::new(sx + 100, 93, 140, 12);
    c.fill_rounded_rect(ht.x, ht.y, ht.w, ht.h, 6, rgba(255, 255, 255, 45));
    let frac = ((lvl.ceil_h - 1.0) / 3.0).clamp(0.0, 1.0);
    c.fill_rounded_rect(ht.x, ht.y, (ht.w as f32 * frac) as i32, ht.h, 6, rgba(0xff, 0xd2, 0x3f, 255));
    ed.hitboxes.push(EditorHitbox {
        rect: Rect::new(ht.x, ht.y - 6, ht.w, 24),
        action: EditorAction::AdjustCeilH(lvl.ceil_h),
    });

    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        sx + 248,
        86,
        196,
        26,
        &format!("Goal: {}", goal_of(lvl).label()),
        rgba(0x1d, 0x39, 0x2b, 255),
        rgba(0xf7, 0xf0, 0xdd, 255),
        EditorAction::CycleGoal,
    );

    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        sx + 10,
        120,
        150,
        26,
        if lvl.boss_key { "[x] Boss drops key" } else { "[ ] Boss drops key" },
        if lvl.boss_key { rgba(0x3a, 0x5c, 0x2e, 255) } else { rgba(0x1d, 0x39, 0x2b, 255) },
        rgba(0xf7, 0xf0, 0xdd, 255),
        EditorAction::ToggleBossKey,
    );

    let mus_name = TRACKS
        .iter()
        .find(|t| t.id == lvl.music.as_str())
        .map(|t| t.name)
        .unwrap_or("Unknown");
    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        sx + 168,
        120,
        186,
        26,
        &format!("Music: {mus_name}"),
        rgba(0x1d, 0x39, 0x2b, 255),
        rgba(0xf7, 0xf0, 0xdd, 255),
        EditorAction::CycleMusic,
    );
    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        sx + 360,
        120,
        84,
        26,
        if ed.listen_track.is_some() { "Stop" } else { "Listen" },
        if ed.listen_track.is_some() { rgba(0xc4, 0x45, 0x36, 255) } else { rgba(0x2e, 0x6b, 0x4f, 255) },
        rgba(255, 255, 255, 255),
        EditorAction::ToggleListen,
    );
    let hint = if gs.pad_on {
        "Stick move • A paint • X erase • LB/RB brush • Y panels • Start test"
    } else {
        "Arrows/WASD move • Space paint • Del erase • [/] brush • Tab panels • F5 test"
    };
    c.draw_text(
        fonts,
        hint,
        (sx + 10) as f32,
        169.0,
        11,
        rgba(0xa9, 0xcb, 0xb4, 255),
        TextAlign::Left,
        1.0,
    );

    // Panel tab strip (Palette / Triggers)
    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        sx,
        196,
        222,
        26,
        "Tiles & Entities",
        if ed.panel == EditorPanel::Palette { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0x1a, 0x34, 0x27, 255) },
        if ed.panel == EditorPanel::Palette { INK } else { rgba(0xf7, 0xf0, 0xdd, 255) },
        EditorAction::SetPanel(EditorPanel::Palette),
    );
    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        sx + 232,
        196,
        222,
        26,
        &format!("Triggers ({})", lvl.triggers.len()),
        if ed.panel == EditorPanel::Triggers { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0x1a, 0x34, 0x27, 255) },
        if ed.panel == EditorPanel::Triggers { INK } else { rgba(0xf7, 0xf0, 0xdd, 255) },
        EditorAction::SetPanel(EditorPanel::Triggers),
    );

    // Lower right panel
    c.fill_pixel_panel(
        sx,
        226,
        sw,
        306,
        rgba(0x13, 0x26, 0x1c, 255),
        rgba(59, 99, 74, 210),
        rgba(8, 18, 13, 245),
        rgba(180, 170, 145, 130),
    );

    if ed.panel == EditorPanel::Palette {
        let cols = 3usize;
        let chip_w = 140i32;
        let chip_h = 25i32;
        for (i, item) in ED_PALETTE.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let cx = sx + 10 + col as i32 * (chip_w + 7);
            let cy = 236 + row as i32 * (chip_h + 4);
            let sel = item.ch == ed.active_char;
            let rect = Rect::new(cx, cy, chip_w, chip_h);
            c.fill_pixel_bevel_rect(
                cx,
                cy,
                chip_w,
                chip_h,
                if sel { rgba(0x2e, 0x5c, 0x3d, 255) } else { rgba(0x0d, 0x1c, 0x15, 255) },
                if sel { rgba(0x4b, 0x8a, 0x5c, 255) } else { rgba(0x1d, 0x38, 0x2b, 255) },
                rgba(0x08, 0x12, 0x0d, 255),
                if sel { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(120, 140, 126, 110) },
            );
            c.fill_rect(cx + 2, cy + 4, 3, chip_h - 8, category_accent(item.ch));
            c.fill_rect(cx + 8, cy + 5, 15, 15, hex_color(info_col(item)));
            draw_tile_pattern(c, cx + 8, cy + 5, 15, 15, item);
            c.stroke_rect(cx + 8, cy + 5, 15, 15, 1, rgba(255, 255, 255, 90));
            let mut s_buf = [0u8; 4];
            let ch_s = item.ch.encode_utf8(&mut s_buf);
            c.draw_text(
                fonts,
                &format!("{ch_s} {}", item.label),
                (cx + 28) as f32,
                (cy + 12) as f32,
                13,
                if sel { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0xf7, 0xf0, 0xdd, 255) },
                TextAlign::Left,
                1.0,
            );
            ed.hitboxes.push(EditorHitbox {
                rect,
                action: EditorAction::SelectTile(item.ch),
            });
        }
    } else {
        // Triggers editor panel
        ed_btn(c, fonts, &mut ed.hitboxes, sx + 12, 236, 98, 24, "+ Add Trigger", rgba(0x4f, 0xa6, 0x57, 255), rgba(255, 255, 255, 255), EditorAction::AddTrigger);
        if !lvl.triggers.is_empty() {
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 344, 236, 98, 24, "Delete", rgba(0x5a, 0x26, 0x26, 255), rgba(0xff, 0xc8, 0xc8, 255), EditorAction::DeleteTrigger);
        }
        // Trigger pills row (max 6 visible at a time around selection)
        let start = ed.selected_trigger.saturating_sub(2);
        let end = (start + 6).min(lvl.triggers.len());
        for (slot, ti) in (start..end).enumerate() {
            let tr = &lvl.triggers[ti];
            let sel = ti == ed.selected_trigger;
            ed_btn(
                c,
                fonts,
                &mut ed.hitboxes,
                sx + 12 + slot as i32 * 72,
                268,
                66,
                24,
                &format!("T{} ({})", tr.id, tr.spawn_ch),
                if sel { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0x1a, 0x34, 0x27, 255) },
                if sel { INK } else { rgba(0xf7, 0xf0, 0xdd, 255) },
                EditorAction::SelectTrigger(ti),
            );
        }
        if let Some(tr) = lvl.triggers.get(ed.selected_trigger) {
            let sp_lbl = ed_tile_info(tr.spawn_ch).map(|i| i.label).unwrap_or("?");
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 12, 304, 210, 28, &format!("When: {}", tr.cond.label()), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::TrCycleCond);
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 232, 304, 210, 28, &format!("Spawn: {} ({})", sp_lbl, tr.spawn_ch), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xff, 0xd2, 0x3f, 255), EditorAction::TrCycleSpawn);
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 12, 340, 134, 28, &format!("Count: {}", tr.count), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::TrCycleCount);
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 156, 340, 146, 28, &format!("At: {}", tr.at.label()), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::TrCycleAt);
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 312, 340, 130, 28, &format!("Delay: {:.1}s", tr.delay), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::TrCycleDelay);
            let after_lbl = tr
                .after_id
                .map(|id| format!("After: T{id}"))
                .unwrap_or_else(|| "After: none".to_string());
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 12, 376, 150, 28, &after_lbl, rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::TrCycleAfter);
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 170, 376, 132, 28, &format!("Target ({},{})", tr.target_x, tr.target_y), rgba(0x28, 0x45, 0x36, 255), rgba(0xff, 0xd2, 0x3f, 255), EditorAction::TrPickTarget);
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 310, 376, 132, 28, &format!("Spawn ({},{})", tr.spawn_x, tr.spawn_y), rgba(0x28, 0x45, 0x36, 255), rgba(0x6e, 0xe0, 0xf5, 255), EditorAction::TrPickSpawn);
            if !tr.msg.is_empty() {
                c.draw_text(fonts, &format!("Msg: {}", tr.msg), (sx + 14) as f32, 424.0, 12, rgba(0xa9, 0xcb, 0xb4, 255), TextAlign::Left, 1.0);
            }
            c.draw_text(fonts, "Click Target/Spawn button then click a grid tile.", (sx + 14) as f32, 456.0, 12, rgba(0xc9, 0xd8, 0xcc, 255), TextAlign::Left, 1.0);
            c.draw_text(fonts, "Triggered bosses/eggs are included in floor goals & rank.", (sx + 14) as f32, 478.0, 11, rgba(0xa9, 0xcb, 0xb4, 255), TextAlign::Left, 1.0);
        } else {
            c.draw_text(fonts, "No spawn triggers on this floor.", (sx + sw / 2) as f32, 340.0, 14, rgba(0xc9, 0xd8, 0xcc, 255), TextAlign::Center, 1.0);
            c.draw_text(fonts, "Use '+ Add Trigger' to ambush or reward players.", (sx + sw / 2) as f32, 368.0, 12, rgba(0xa9, 0xcb, 0xb4, 255), TextAlign::Center, 1.0);
        }
    }

    if ed.confirm == EditorConfirm::None && ed.focus == EditorFocus::Ui && !ed.hitboxes.is_empty() {
        if ed.ui_focus >= ed.hitboxes.len() {
            ed.ui_focus = 0;
        }
        let r = ed.hitboxes[ed.ui_focus].rect;
        c.draw_focus_brackets(r, rgba(0xa8, 0xdd, 0x6a, 255), 0.0);
    }

    if ed.confirm != EditorConfirm::None {
        c.fill_rect(0, 0, UW as i32, UH as i32, rgba(0, 0, 0, 165));
        c.fill_pixel_panel(
            260,
            190,
            440,
            160,
            rgba(0x13, 0x2b, 0x1f, 255),
            rgba(59, 99, 74, 220),
            rgba(8, 18, 13, 250),
            rgba(0xff, 0xd2, 0x3f, 255),
        );
        let (msg, yes_lbl, yes_act) = match ed.confirm {
            EditorConfirm::Reset => (
                "Reset this floor to its built-in default?",
                "Reset floor",
                EditorAction::ConfirmReset,
            ),
            EditorConfirm::PlaytestWithErrors => (
                "This floor has validation errors. Playtest anyway?",
                "Playtest anyway",
                EditorAction::ConfirmPlaytest,
            ),
            EditorConfirm::None => unreachable!(),
        };
        c.draw_text(fonts, msg, 480.0, 240.0, 16, rgba(0xf7, 0xf0, 0xdd, 255), TextAlign::Center, 1.0);
        ed_btn(c, fonts, &mut ed.hitboxes, 310, 286, 150, 38, yes_lbl, rgba(0xff, 0xd2, 0x3f, 255), INK, yes_act);
        ed_btn(c, fonts, &mut ed.hitboxes, 500, 286, 150, 38, "Cancel", rgba(0x20, 0x42, 0x31, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::CancelConfirm);
        let fx = if ed.confirm_yes { 310 } else { 500 };
        c.draw_focus_brackets(Rect::new(fx, 286, 150, 38), rgba(0xa8, 0xdd, 0x6a, 255), 0.0);
    }
}

fn info_col(item: &EdTileInfo) -> u32 {
    item.color
}
