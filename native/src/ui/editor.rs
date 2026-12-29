use std::collections::VecDeque;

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
const MAX_UNDO: usize = 40;

const TRIGGER_SPAWN_CHARS: [char; 15] = [
    'r', 't', 'p', 'c', 'b', 'v', 'C', 'X', 'S', '$', 'm', 'k', 's', 'U', 'H',
];

#[derive(Debug, Clone)]
pub enum EditorAction {
    SelectFloor(usize),
    SelectTile(char),
    SetTool(EditorTool),
    Undo,
    Redo,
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
    FocusSub,
    FocusTriggerMsg,
    TogglePlaytestRoars,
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
    ConfirmResize,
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
    ShrinkSize,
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
pub enum EditorTool {
    Brush,
    Room,
    Rect,
    Fill,
    Pick,
}

impl EditorTool {
    pub const ALL: [EditorTool; 5] = [
        EditorTool::Brush,
        EditorTool::Room,
        EditorTool::Rect,
        EditorTool::Fill,
        EditorTool::Pick,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            EditorTool::Brush => "Brush (B)",
            EditorTool::Room => "Room (O)",
            EditorTool::Rect => "Rect (R)",
            EditorTool::Fill => "Fill (F)",
            EditorTool::Pick => "Pick (I)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTextEdit {
    None,
    FloorName,
    FloorSub,
    TriggerMsg,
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
    pub tool: EditorTool,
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
    pub drag_start: Option<(usize, usize)>,
    pub erase: bool,
    pub dirty: bool,
    pub last_cell: Option<(usize, usize)>,
    pub text_edit: EditorTextEdit,
    pub playtest_full_roars: bool,
    pub pending_resize: Option<(usize, usize)>,
    pub listen_track: Option<&'static str>,
    pub note: String,
    pub confirm: EditorConfirm,
    pub hitboxes: Vec<EditorHitbox>,
    undo_stack: Vec<(Vec<String>, Vec<SpawnTrigger>)>,
    redo_stack: Vec<(Vec<String>, Vec<SpawnTrigger>)>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            floor_idx: 0,
            active_char: '#',
            tool: EditorTool::Brush,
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
            drag_start: None,
            erase: false,
            dirty: false,
            last_cell: None,
            text_edit: EditorTextEdit::None,
            playtest_full_roars: false,
            pending_resize: None,
            listen_track: None,
            note: String::new(),
            confirm: EditorConfirm::None,
            hitboxes: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

impl EditorState {
    pub fn is_text_editing(&self) -> bool {
        self.text_edit != EditorTextEdit::None
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn dims(&self) -> (usize, usize) {
        grid_dims(&self.grid)
    }

    fn cell_size(&self) -> f32 {
        let (gw, gh) = self.dims();
        GRID_SIDE as f32 / gw.max(gh).max(1) as f32
    }

    pub fn push_undo(&mut self, gs: &GameState) {
        let snap = (
            self.grid.clone(),
            gs.levels
                .get(self.floor_idx)
                .map(|l| l.triggers.clone())
                .unwrap_or_default(),
        );
        if self.undo_stack.last() == Some(&snap) {
            return;
        }
        self.undo_stack.push(snap);
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, gs: &mut GameState) {
        let Some((prev_grid, prev_trigs)) = self.undo_stack.pop() else {
            self.note = "Nothing to undo.".to_string();
            return;
        };
        let cur = (self.grid.clone(), gs.levels[self.floor_idx].triggers.clone());
        self.redo_stack.push(cur);
        self.grid = prev_grid;
        gs.levels[self.floor_idx].triggers = prev_trigs;
        let (gw, gh) = self.dims();
        self.cursor.0 = self.cursor.0.min(gw.saturating_sub(1));
        self.cursor.1 = self.cursor.1.min(gh.saturating_sub(1));
        let tlen = gs.levels[self.floor_idx].triggers.len();
        if self.selected_trigger >= tlen {
            self.selected_trigger = tlen.saturating_sub(1);
        }
        self.pick_mode = GridPickMode::None;
        self.save_current(gs);
        self.note = "Undid last edit.".to_string();
    }

    pub fn redo(&mut self, gs: &mut GameState) {
        let Some((next_grid, next_trigs)) = self.redo_stack.pop() else {
            self.note = "Nothing to redo.".to_string();
            return;
        };
        let cur = (self.grid.clone(), gs.levels[self.floor_idx].triggers.clone());
        self.undo_stack.push(cur);
        self.grid = next_grid;
        gs.levels[self.floor_idx].triggers = next_trigs;
        let (gw, gh) = self.dims();
        self.cursor.0 = self.cursor.0.min(gw.saturating_sub(1));
        self.cursor.1 = self.cursor.1.min(gh.saturating_sub(1));
        let tlen = gs.levels[self.floor_idx].triggers.len();
        if self.selected_trigger >= tlen {
            self.selected_trigger = tlen.saturating_sub(1);
        }
        self.pick_mode = GridPickMode::None;
        self.save_current(gs);
        self.note = "Redid edit.".to_string();
    }

    pub fn open(&mut self, gs: &mut GameState, floor_idx: usize) {
        let idx = floor_idx.min(gs.levels.len().saturating_sub(1));
        let returning_from_playtest = gs.playtesting && self.floor_idx == idx;
        let saved_cursor = self.cursor;
        let saved_panel = self.panel;
        gs.ed_prev_mode = gs.mode;
        if gs.mode == GameMode::Play || gs.mode == GameMode::Paused {
            gs.ed_run_key = gs.levels[gs.cur_level].level_key();
        }
        gs.mode = GameMode::Editor;
        self.confirm = EditorConfirm::None;
        self.confirm_yes = true;
        self.pending_resize = None;
        self.focus = EditorFocus::Grid;
        self.pick_mode = GridPickMode::None;
        self.text_edit = EditorTextEdit::None;
        self.drawing = false;
        self.drag_start = None;
        self.last_cell = None;
        self.load_floor(gs, idx);
        if returning_from_playtest {
            let (gw, gh) = self.dims();
            self.cursor = (saved_cursor.0.min(gw.saturating_sub(1)), saved_cursor.1.min(gh.saturating_sub(1)));
            self.panel = saved_panel;
        }
    }

    pub fn load_floor(&mut self, gs: &GameState, floor_idx: usize) {
        let idx = floor_idx.min(gs.levels.len().saturating_sub(1));
        self.floor_idx = idx;
        let lvl = &gs.levels[idx];
        self.grid = pad_grid(&lvl.grid);
        self.selected_trigger = 0;
        self.pick_mode = GridPickMode::None;
        self.drag_start = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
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

    fn shrink_would_crop(&self, new_w: usize, new_h: usize) -> bool {
        let (old_w, old_h) = self.dims();
        if new_w >= old_w && new_h >= old_h {
            return false;
        }
        for (y, row) in self.grid.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                let is_outer = x == 0 || y == 0 || x + 1 == old_w || y + 1 == old_h;
                if !is_outer && ch != '.' && (x >= new_w.saturating_sub(1) || y >= new_h.saturating_sub(1)) {
                    return true;
                }
            }
        }
        false
    }

    pub fn resize_floor(&mut self, gs: &mut GameState, new_w: usize, new_h: usize) {
        self.push_undo(gs);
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

    pub fn pick_at(&mut self, gx: usize, gy: usize) {
        if let Some(ch) = self.grid.get(gy).and_then(|r| r.chars().nth(gx)) {
            if let Some(info) = ED_PALETTE.iter().find(|p| p.ch == ch) {
                self.active_char = info.ch;
                if self.tool == EditorTool::Pick {
                    self.tool = EditorTool::Brush;
                }
                self.note = format!("Picked: {} ({})", info.label, info.ch);
            }
        }
    }

    pub fn pick_under_cursor(&mut self) {
        let (cx, cy) = self.cursor;
        self.pick_at(cx, cy);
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
                self.text_edit = EditorTextEdit::None;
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
        self.text_edit = EditorTextEdit::None;
        self.pick_mode = GridPickMode::None;
        self.drag_start = None;
        self.confirm = EditorConfirm::None;
        self.pending_resize = None;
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
        self.push_undo(gs);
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
        self.drag_start = None;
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

    #[allow(clippy::too_many_arguments)]
    pub fn paint_rect(
        &mut self,
        gs: &mut GameState,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        ch: char,
        hollow: bool,
    ) {
        if self.pick_mode != GridPickMode::None {
            return;
        }
        if ch == 'P' || ch == 'E' {
            self.push_undo(gs);
            self.paint_cell(gs, x1, y1, ch);
            self.end_stroke(gs);
            return;
        }
        let (gw, gh) = self.dims();
        let xa = x0.min(x1).min(gw - 1);
        let xb = x0.max(x1).min(gw - 1);
        let ya = y0.min(y1).min(gh - 1);
        let yb = y0.max(y1).min(gh - 1);
        self.push_undo(gs);
        for y in ya..=yb {
            for x in xa..=xb {
                if !hollow || x == xa || x == xb || y == ya || y == yb {
                    self.paint_cell(gs, x, y, ch);
                }
            }
        }
        self.end_stroke(gs);
        self.note = format!(
            "{} {}x{} ({ch})",
            if hollow { "Stamped room" } else { "Filled rect" },
            xb - xa + 1,
            yb - ya + 1
        );
    }

    pub fn flood_fill(&mut self, gs: &mut GameState, gx: usize, gy: usize, ch: char) {
        if ch == 'P' || ch == 'E' {
            self.note = "Use Brush to place unique Player/Exit.".to_string();
            return;
        }
        let (gw, gh) = self.dims();
        if gx >= gw || gy >= gh {
            return;
        }
        let mut grid_chars: Vec<Vec<char>> = self
            .grid
            .iter()
            .map(|r| {
                let mut v: Vec<char> = r.chars().collect();
                v.resize(gw, '.');
                v
            })
            .collect();
        let start_ch = grid_chars[gy][gx];
        if start_ch == ch {
            return;
        }
        self.push_undo(gs);
        let mut q = VecDeque::new();
        q.push_back((gx, gy));
        grid_chars[gy][gx] = ch;
        let mut count = 0usize;
        while let Some((cx, cy)) = q.pop_front() {
            count += 1;
            for (dx, dy) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                let nx = cx as isize + dx;
                let ny = cy as isize + dy;
                if nx >= 0 && ny >= 0 && nx < gw as isize && ny < gh as isize {
                    let (ux, uy) = (nx as usize, ny as usize);
                    if grid_chars[uy][ux] == start_ch {
                        grid_chars[uy][ux] = ch;
                        q.push_back((ux, uy));
                    }
                }
            }
        }
        self.grid = grid_chars.into_iter().map(|r| r.into_iter().collect()).collect();
        gs.levels[self.floor_idx].grid = self.grid.clone();
        self.dirty = true;
        self.end_stroke(gs);
        self.note = format!("Filled {count} tile(s) with ({ch})");
    }

    pub fn end_stroke(&mut self, gs: &mut GameState) {
        self.drawing = false;
        self.drag_start = None;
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
        self.push_undo(gs);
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
        self.push_undo(gs);
        let prev_undo = std::mem::take(&mut self.undo_stack);
        let prev_redo = std::mem::take(&mut self.redo_stack);
        gs.levels[self.floor_idx] = gs.factory_levels[self.floor_idx].clone();
        self.load_floor(gs, self.floor_idx);
        self.undo_stack = prev_undo;
        self.redo_stack = prev_redo;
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
                self.text_edit = EditorTextEdit::None;
                if let Some(info) = ed_tile_info(ch) {
                    self.note = format!("{} ({}): {}", info.label, info.ch, info.desc);
                }
            }
            EditorAction::SetTool(t) => {
                self.tool = t;
                self.pick_mode = GridPickMode::None;
                self.drag_start = None;
                self.text_edit = EditorTextEdit::None;
                self.note = format!("Tool: {}", t.label());
            }
            EditorAction::Undo => self.undo(gs),
            EditorAction::Redo => self.redo(gs),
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
                if self.shrink_would_crop(ns, ns) {
                    self.pending_resize = Some((ns, ns));
                    self.confirm = EditorConfirm::ShrinkSize;
                    self.confirm_yes = false;
                } else {
                    self.resize_floor(gs, ns, ns);
                }
            }
            EditorAction::ConfirmResize => {
                if let Some((nw, nh)) = self.pending_resize.take() {
                    self.resize_floor(gs, nw, nh);
                }
                self.confirm = EditorConfirm::None;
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
                self.text_edit = if self.text_edit == EditorTextEdit::FloorName {
                    EditorTextEdit::None
                } else {
                    EditorTextEdit::FloorName
                };
            }
            EditorAction::FocusSub => {
                self.text_edit = if self.text_edit == EditorTextEdit::FloorSub {
                    EditorTextEdit::None
                } else {
                    EditorTextEdit::FloorSub
                };
            }
            EditorAction::FocusTriggerMsg => {
                self.text_edit = if self.text_edit == EditorTextEdit::TriggerMsg {
                    EditorTextEdit::None
                } else {
                    EditorTextEdit::TriggerMsg
                };
            }
            EditorAction::TogglePlaytestRoars => {
                self.playtest_full_roars = !self.playtest_full_roars;
                self.note = if self.playtest_full_roars {
                    "Playtest starts with 3 Roars & 5 Hearts (boss test).".to_string()
                } else {
                    "Playtest starts with 1 Roar & 3 Hearts.".to_string()
                };
            }
            EditorAction::SetPanel(p) => {
                self.panel = p;
                self.pick_mode = GridPickMode::None;
                self.text_edit = EditorTextEdit::None;
            }
            EditorAction::AddTrigger => {
                self.push_undo(gs);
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
                self.text_edit = EditorTextEdit::None;
            }
            EditorAction::DeleteTrigger => {
                self.push_undo(gs);
                let triggers = &mut gs.levels[self.floor_idx].triggers;
                if self.selected_trigger < triggers.len() {
                    let removed = triggers.remove(self.selected_trigger);
                    if self.selected_trigger >= triggers.len() && !triggers.is_empty() {
                        self.selected_trigger = triggers.len() - 1;
                    }
                    self.pick_mode = GridPickMode::None;
                    self.text_edit = EditorTextEdit::None;
                    self.note = format!("Deleted trigger #{}", removed.id);
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleCond => {
                self.push_undo(gs);
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    let i = TriggerCond::ALL.iter().position(|&c| c == tr.cond).unwrap_or(0);
                    tr.cond = TriggerCond::ALL[(i + 1) % TriggerCond::ALL.len()];
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleSpawn => {
                self.push_undo(gs);
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    let i = TRIGGER_SPAWN_CHARS.iter().position(|&c| c == tr.spawn_ch).unwrap_or(0);
                    tr.spawn_ch = TRIGGER_SPAWN_CHARS[(i + 1) % TRIGGER_SPAWN_CHARS.len()];
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleCount => {
                self.push_undo(gs);
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    tr.count = if tr.count >= 4 { 1 } else { tr.count + 1 };
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleAt => {
                self.push_undo(gs);
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    let i = SpawnAt::ALL.iter().position(|&a| a == tr.at).unwrap_or(0);
                    tr.at = SpawnAt::ALL[(i + 1) % SpawnAt::ALL.len()];
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleDelay => {
                self.push_undo(gs);
                if let Some(tr) = gs.levels[self.floor_idx].triggers.get_mut(self.selected_trigger) {
                    const DELAYS: [f32; 5] = [0.0, 0.5, 1.0, 2.0, 3.5];
                    let i = DELAYS.iter().position(|&d| (d - tr.delay).abs() < 0.2).unwrap_or(0);
                    tr.delay = DELAYS[(i + 1) % DELAYS.len()];
                    self.save_current(gs);
                }
            }
            EditorAction::TrCycleAfter => {
                self.push_undo(gs);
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
                self.note = "Click or press Space on target enemy tile.".to_string();
            }
            EditorAction::TrPickSpawn => {
                self.pick_mode = GridPickMode::TriggerSpawn;
                self.focus = EditorFocus::Grid;
                self.note = "Click or press Space on spawn tile.".to_string();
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
                let max_r = if self.playtest_full_roars { 3 } else { 1 };
                gs.player.max_roars = max_r;
                gs.player.roars = max_r;
                gs.player.roar_meter = 0.0;
                let max_hp = if self.playtest_full_roars { 100.0 } else { 60.0 };
                gs.player.max_hp = max_hp;
                gs.player.hp = max_hp;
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
                self.pending_resize = None;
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
        '#' | '%' | 'B' | 'L' | 'G' | 'W' | 'R' | 'M' | 'I' | 'F' | '=' | 'K' => rgba(0xe0, 0xa4, 0x4a, 255),
        '.' | '~' | 'D' | 'T' => rgba(0x4f, 0x9c, 0xb4, 255),
        'r' | 't' | 'p' | 'c' | 'b' | 'v' | 'C' | 'X' | 'S' => rgba(0xff, 0x6b, 0x6b, 255),
        _ => rgba(0xa8, 0xdd, 0x6a, 255),
    }
}

fn clip_text(fonts: &mut FontCache, text: &str, max_px: f32, size: u16) -> String {
    if fonts.measure(text, size) <= max_px {
        return text.to_string();
    }
    let mut s = text.to_string();
    while !s.is_empty() && fonts.measure(&s, size) > max_px - 10.0 {
        s.pop();
    }
    s.push_str("..");
    s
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

fn cell_center(x: usize, y: usize, cell: f32) -> (f32, f32) {
    (
        GRID_X as f32 + (x as f32 + 0.5) * cell,
        GRID_Y as f32 + (y as f32 + 0.5) * cell,
    )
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
        let bx = 86 + i as i32 * 26;
        let sel = i == ed.floor_idx;
        ed_btn(
            c,
            fonts,
            &mut ed.hitboxes,
            bx,
            6,
            22,
            24,
            &format!("{}", i + 1),
            if sel { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0x1b, 0x38, 0x28, 255) },
            if sel { INK } else { rgba(0xf7, 0xf0, 0xdd, 255) },
            EditorAction::SelectFloor(i),
        );
    }

    let undo_fg = if ed.can_undo() { rgba(0xf7, 0xf0, 0xdd, 255) } else { rgba(130, 145, 135, 160) };
    let redo_fg = if ed.can_redo() { rgba(0xf7, 0xf0, 0xdd, 255) } else { rgba(130, 145, 135, 160) };
    ed_btn(c, fonts, &mut ed.hitboxes, 276, 6, 46, 24, "Undo", rgba(0x1b, 0x38, 0x28, 255), undo_fg, EditorAction::Undo);
    ed_btn(c, fonts, &mut ed.hitboxes, 326, 6, 46, 24, "Redo", rgba(0x1b, 0x38, 0x28, 255), redo_fg, EditorAction::Redo);

    ed_btn(c, fonts, &mut ed.hitboxes, 380, 6, 68, 24, "Playtest", rgba(0x4f, 0xa6, 0x57, 255), rgba(255, 255, 255, 255), EditorAction::Playtest);
    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        452,
        6,
        32,
        24,
        if ed.playtest_full_roars { "3R" } else { "1R" },
        if ed.playtest_full_roars { rgba(0x7a, 0x5b, 0x16, 255) } else { rgba(0x1b, 0x38, 0x28, 255) },
        rgba(0xff, 0xd2, 0x3f, 255),
        EditorAction::TogglePlaytestRoars,
    );
    ed_btn(c, fonts, &mut ed.hitboxes, 492, 6, 58, 24, "Export", rgba(0x20, 0x42, 0x31, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::ExportJson);
    ed_btn(c, fonts, &mut ed.hitboxes, 554, 6, 58, 24, "Import", rgba(0x20, 0x42, 0x31, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::ImportJson);
    ed_btn(c, fonts, &mut ed.hitboxes, 616, 6, 54, 24, "Reset", rgba(0x5a, 0x26, 0x26, 255), rgba(0xff, 0xc8, 0xc8, 255), EditorAction::ResetFloor);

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
            let tile_idx = y * gw + x;
            let tree_issue = val.tree_issues.contains_key(&tile_idx);
            let gen_issue = val.issue_tiles.get(&tile_idx).copied();

            if tree_issue {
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
            if !tree_issue {
                if let Some(msg) = gen_issue {
                    let is_warn = msg.contains("Mosasaurus") || msg.contains("choke") || msg.contains("no enemy");
                    let col = if is_warn {
                        rgba(0xff, 0xb8, 0x33, 255)
                    } else {
                        rgba(0xff, 0x4f, 0x5f, 255)
                    };
                    c.stroke_rect(px + 1, py + 1, (cw - 2).max(2), (cw - 2).max(2), 2, col);
                    c.fill_rect(px + 1, py + 1, 4, 4, col);
                }
            }
        }
    }

    // Room / Rect live ghost preview
    if let (Some((x0, y0)), Some((x1, y1))) = (ed.drag_start, ed.hover.or(Some(ed.cursor))) {
        if matches!(ed.tool, EditorTool::Room | EditorTool::Rect) {
            let xa = x0.min(x1).min(gw - 1);
            let xb = x0.max(x1).min(gw - 1);
            let ya = y0.min(y1).min(gh - 1);
            let yb = y0.max(y1).min(gh - 1);
            let hollow = ed.tool == EditorTool::Room;
            let col = if ed.erase { rgba(0xff, 0x7b, 0x7b, 220) } else { rgba(0xff, 0xd2, 0x3f, 220) };
            for y in ya..=yb {
                for x in xa..=xb {
                    if !hollow || x == xa || x == xb || y == ya || y == yb {
                        let px = GRID_X + (x as f32 * cell) as i32;
                        let py = GRID_Y + (y as f32 * cell) as i32;
                        c.stroke_rect(px + 1, py + 1, (cell.ceil() as i32 - 2).max(2), (cell.ceil() as i32 - 2).max(2), 2, col);
                    }
                }
            }
        }
    }

    // Trigger link arrows & markers overlaid on the grid
    if ed.panel == EditorPanel::Triggers {
        for (i, tr) in lvl.triggers.iter().enumerate() {
            let sel = i == ed.selected_trigger;
            let a = if sel { 0.95 } else { 0.45 };
            if tr.cond == TriggerCond::KillEnemy && tr.target_ch.is_none() && tr.at == SpawnAt::Tile
                && tr.target_x < gw && tr.target_y < gh && tr.spawn_x < gw && tr.spawn_y < gh
            {
                let (x0, y0) = cell_center(tr.target_x, tr.target_y, cell);
                let (x1, y1) = cell_center(tr.spawn_x, tr.spawn_y, cell);
                c.draw_thick_line(x0, y0, x1, y1, if sel { 2.0 } else { 1.2 }, rgba(0x6e, 0xe0, 0xf5, 255), a);
            }
            if tr.cond == TriggerCond::AfterTrigger && tr.at == SpawnAt::Tile && tr.spawn_x < gw && tr.spawn_y < gh {
                if let Some(pid) = tr.after_id {
                    if let Some(parent) = lvl.triggers.iter().find(|p| p.id == pid) {
                        let (px, py) = if parent.at == SpawnAt::Tile {
                            (parent.spawn_x, parent.spawn_y)
                        } else {
                            (parent.target_x, parent.target_y)
                        };
                        if px < gw && py < gh {
                            let (x0, y0) = cell_center(px, py, cell);
                            let (x1, y1) = cell_center(tr.spawn_x, tr.spawn_y, cell);
                            c.draw_thick_line(x0, y0, x1, y1, if sel { 2.0 } else { 1.2 }, rgba(0xc7, 0x92, 0xea, 255), a);
                        }
                    }
                }
            }
        }
    }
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

    // Cursor & Hover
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

    // Bottom status bar under grid (prioritizes hovered issue description!)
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
    let hover_issue = ed
        .hover
        .or(Some(ed.cursor))
        .and_then(|(hx, hy)| val.issue_tiles.get(&(hy * gw + hx)).copied());
    let (raw_status, status_col) = if let Some(msg) = hover_issue {
        (format!("! {msg}"), rgba(0xff, 0xb8, 0x4d, 255))
    } else if !val.errors.is_empty() {
        let prefix = if val.errors.len() > 1 {
            format!("! ({} err) ", val.errors.len())
        } else {
            "! ".to_string()
        };
        (format!("{prefix}{}", val.errors.join(" • ")), rgba(0xff, 0x7b, 0x7b, 255))
    } else if !val.warnings.is_empty() {
        let prefix = if val.warnings.len() > 1 {
            format!("i ({} warn) ", val.warnings.len())
        } else {
            "i ".to_string()
        };
        (format!("{prefix}{}", val.warnings.join(" • ")), rgba(0xff, 0xd2, 0x3f, 255))
    } else {
        (
            format!(
                "OK {gw}x{gh}: {} eggs, {} dinos, {} trig",
                val.counts.eggs,
                val.counts.dinos,
                lvl.triggers.len()
            ),
            rgba(0xa8, 0xdd, 0x6a, 255),
        )
    };
    let status_text = clip_text(fonts, &raw_status, 316.0, 12);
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

    // Right sidebar: properties (y=44..192)
    let sx = 490;
    let sw = 454;
    c.fill_pixel_panel(
        sx,
        44,
        sw,
        148,
        rgba(0x13, 0x26, 0x1c, 255),
        rgba(59, 99, 74, 210),
        rgba(8, 18, 13, 245),
        rgba(180, 170, 145, 130),
    );

    // Row 1: Name, Size, Flr, Ceil
    let name_rect = Rect::new(sx + 10, 50, 162, 24);
    c.fill_rounded_rect(name_rect.x, name_rect.y, name_rect.w, name_rect.h, 5, rgba(0x0b, 0x15, 0x10, 255));
    c.stroke_rounded_rect(
        name_rect.x,
        name_rect.y,
        name_rect.w,
        name_rect.h,
        5,
        1,
        if ed.text_edit == EditorTextEdit::FloorName { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(255, 255, 255, 50) },
    );
    let shown_name = if ed.text_edit == EditorTextEdit::FloorName {
        format!("{}|", lvl.name)
    } else {
        lvl.name.clone()
    };
    let clipped_name = clip_text(fonts, &shown_name, 148.0, 12);
    c.draw_text(fonts, &clipped_name, (name_rect.x + 8) as f32, (name_rect.y + 12) as f32, 12, rgba(0xf7, 0xf0, 0xdd, 255), TextAlign::Left, 1.0);
    ed.hitboxes.push(EditorHitbox { rect: name_rect, action: EditorAction::FocusName });

    ed_btn(c, fonts, &mut ed.hitboxes, sx + 178, 50, 72, 24, &format!("{gw}x{gh}"), rgba(0x28, 0x4d, 0x3a, 255), rgba(0xff, 0xd2, 0x3f, 255), EditorAction::CycleSize);
    ed_btn(c, fonts, &mut ed.hitboxes, sx + 256, 50, 92, 24, &format!("Flr: {}", lvl.floor), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::CycleFloorTex);
    ed_btn(c, fonts, &mut ed.hitboxes, sx + 354, 50, 90, 24, &format!("Ceil: {}", lvl.ceil), rgba(0x1d, 0x39, 0x2b, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::CycleCeilTex);

    // Row 2: Editable floor subtitle
    let sub_rect = Rect::new(sx + 10, 78, 434, 23);
    c.fill_rounded_rect(sub_rect.x, sub_rect.y, sub_rect.w, sub_rect.h, 5, rgba(0x0b, 0x15, 0x10, 255));
    c.stroke_rounded_rect(
        sub_rect.x,
        sub_rect.y,
        sub_rect.w,
        sub_rect.h,
        5,
        1,
        if ed.text_edit == EditorTextEdit::FloorSub { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(255, 255, 255, 42) },
    );
    let shown_sub = if ed.text_edit == EditorTextEdit::FloorSub {
        format!("Sub: {}|", lvl.sub)
    } else if lvl.sub.is_empty() {
        "Sub: (click to add floor subtitle)".to_string()
    } else {
        format!("Sub: {}", lvl.sub)
    };
    let clipped_sub = clip_text(fonts, &shown_sub, 420.0, 11);
    let sub_fg = if lvl.sub.is_empty() && ed.text_edit != EditorTextEdit::FloorSub {
        rgba(155, 175, 162, 190)
    } else {
        rgba(0xc9, 0xd8, 0xcc, 255)
    };
    c.draw_text(fonts, &clipped_sub, (sub_rect.x + 8) as f32, (sub_rect.y + 11) as f32, 11, sub_fg, TextAlign::Left, 1.0);
    ed.hitboxes.push(EditorHitbox { rect: sub_rect, action: EditorAction::FocusSub });

    // Row 3: Ceil H slider & Goal
    let h_lbl = format!("Ceil H: {:.2}x", lvl.ceil_h);
    c.draw_text(fonts, &h_lbl, (sx + 10) as f32, 118.0, 12, rgba(0xf7, 0xf0, 0xdd, 255), TextAlign::Left, 1.0);
    let ht = Rect::new(sx + 100, 112, 140, 12);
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
        106,
        196,
        24,
        &format!("Goal: {}", goal_of(lvl).label()),
        rgba(0x1d, 0x39, 0x2b, 255),
        rgba(0xf7, 0xf0, 0xdd, 255),
        EditorAction::CycleGoal,
    );

    // Row 4: Boss key, Music, Listen
    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        sx + 10,
        135,
        148,
        24,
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
        sx + 164,
        135,
        192,
        24,
        &format!("Music: {mus_name}"),
        rgba(0x1d, 0x39, 0x2b, 255),
        rgba(0xf7, 0xf0, 0xdd, 255),
        EditorAction::CycleMusic,
    );
    ed_btn(
        c,
        fonts,
        &mut ed.hitboxes,
        sx + 362,
        135,
        82,
        24,
        if ed.listen_track.is_some() { "Stop" } else { "Listen" },
        if ed.listen_track.is_some() { rgba(0xc4, 0x45, 0x36, 255) } else { rgba(0x2e, 0x6b, 0x4f, 255) },
        rgba(255, 255, 255, 255),
        EditorAction::ToggleListen,
    );

    // Row 5: Dedicated always-visible ed.note / active tile desc strip!
    c.fill_rect(sx + 10, 164, 434, 21, rgba(0x0b, 0x16, 0x10, 220));
    c.stroke_rect(sx + 10, 164, 434, 21, 1, rgba(59, 99, 74, 160));
    let (note_raw, note_col) = if !ed.note.is_empty() {
        (ed.note.clone(), rgba(0xff, 0xd2, 0x3f, 255))
    } else if let Some(info) = ed_tile_info(ed.active_char) {
        (format!("{} ({}): {}", info.label, info.ch, info.desc), rgba(0xa9, 0xcb, 0xb4, 255))
    } else {
        ("Ready.".to_string(), rgba(0xa9, 0xcb, 0xb4, 255))
    };
    let note_txt = clip_text(fonts, &note_raw, 422.0, 11);
    c.draw_text(fonts, &note_txt, (sx + 16) as f32, 174.0, 11, note_col, TextAlign::Left, 1.0);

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

    // Lower right panel (y=226..532, h=306)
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
        // Drawing tool strip
        for (i, tool) in EditorTool::ALL.iter().enumerate() {
            let sel = ed.tool == *tool;
            ed_btn(
                c,
                fonts,
                &mut ed.hitboxes,
                sx + 10 + i as i32 * 88,
                233,
                82,
                22,
                tool.label(),
                if sel { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0x1a, 0x34, 0x27, 255) },
                if sel { INK } else { rgba(0xf7, 0xf0, 0xdd, 255) },
                EditorAction::SetTool(*tool),
            );
        }

        let cols = 3usize;
        let chip_w = 140i32;
        let chip_h = 20i32;
        for (i, item) in ED_PALETTE.iter().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let cx = sx + 10 + col as i32 * (chip_w + 7);
            let cy = 259 + row as i32 * (chip_h + 3);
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
            c.fill_rect(cx + 2, cy + 3, 3, chip_h - 6, category_accent(item.ch));
            c.fill_rect(cx + 8, cy + 3, 14, 14, hex_color(info_col(item)));
            draw_tile_pattern(c, cx + 8, cy + 3, 14, 14, item);
            c.stroke_rect(cx + 8, cy + 3, 14, 14, 1, rgba(255, 255, 255, 90));
            let mut s_buf = [0u8; 4];
            let ch_s = item.ch.encode_utf8(&mut s_buf);
            c.draw_text(
                fonts,
                &format!("{ch_s} {}", item.label),
                (cx + 27) as f32,
                (cy + 10) as f32,
                12,
                if sel { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(0xf7, 0xf0, 0xdd, 255) },
                TextAlign::Left,
                1.0,
            );
            ed.hitboxes.push(EditorHitbox {
                rect,
                action: EditorAction::SelectTile(item.ch),
            });
        }
        let hint = if gs.pad_on {
            "Stick move • A paint • X erase • LB/RB brush • Y focus • Start test"
        } else {
            "Alt/Mid-click pick • Ctrl+Z undo • Drag Room/Rect • Tab focus • F5 test"
        };
        c.draw_text(fonts, hint, (sx + 10) as f32, 519.0, 11, rgba(0xa9, 0xcb, 0xb4, 255), TextAlign::Left, 1.0);
    } else {
        // Triggers editor panel
        ed_btn(c, fonts, &mut ed.hitboxes, sx + 12, 236, 102, 24, "+ Add Trigger", rgba(0x4f, 0xa6, 0x57, 255), rgba(255, 255, 255, 255), EditorAction::AddTrigger);
        if !lvl.triggers.is_empty() {
            ed_btn(c, fonts, &mut ed.hitboxes, sx + 344, 236, 98, 24, "Delete", rgba(0x5a, 0x26, 0x26, 255), rgba(0xff, 0xc8, 0xc8, 255), EditorAction::DeleteTrigger);
        }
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

            // Only show/activate relevant trigger controls!
            let after_lbl = tr
                .after_id
                .map(|id| format!("After: T{id}"))
                .unwrap_or_else(|| "After: none".to_string());
            if tr.cond == TriggerCond::AfterTrigger {
                ed_btn(c, fonts, &mut ed.hitboxes, sx + 12, 376, 150, 28, &after_lbl, rgba(0x28, 0x45, 0x36, 255), rgba(0xc7, 0x92, 0xea, 255), EditorAction::TrCycleAfter);
            } else {
                c.fill_rect(sx + 12, 376, 150, 28, rgba(0x0f, 0x1e, 0x16, 190));
                c.stroke_rect(sx + 12, 376, 150, 28, 1, rgba(90, 110, 95, 90));
                c.draw_text(fonts, &after_lbl, (sx + 87) as f32, 390.0, 12, rgba(120, 135, 125, 150), TextAlign::Center, 1.0);
            }
            if tr.cond == TriggerCond::KillEnemy {
                ed_btn(c, fonts, &mut ed.hitboxes, sx + 170, 376, 132, 28, &format!("Target ({},{})", tr.target_x, tr.target_y), rgba(0x28, 0x45, 0x36, 255), rgba(0xff, 0xd2, 0x3f, 255), EditorAction::TrPickTarget);
            } else {
                c.fill_rect(sx + 170, 376, 132, 28, rgba(0x0f, 0x1e, 0x16, 190));
                c.stroke_rect(sx + 170, 376, 132, 28, 1, rgba(90, 110, 95, 90));
                c.draw_text(fonts, "Target: n/a", (sx + 236) as f32, 390.0, 12, rgba(120, 135, 125, 150), TextAlign::Center, 1.0);
            }
            if tr.at == SpawnAt::Tile {
                ed_btn(c, fonts, &mut ed.hitboxes, sx + 310, 376, 132, 28, &format!("Spawn ({},{})", tr.spawn_x, tr.spawn_y), rgba(0x28, 0x45, 0x36, 255), rgba(0x6e, 0xe0, 0xf5, 255), EditorAction::TrPickSpawn);
            } else {
                c.fill_rect(sx + 310, 376, 132, 28, rgba(0x0f, 0x1e, 0x16, 190));
                c.stroke_rect(sx + 310, 376, 132, 28, 1, rgba(90, 110, 95, 90));
                c.draw_text(fonts, "Spawn: auto", (sx + 376) as f32, 390.0, 12, rgba(120, 135, 125, 150), TextAlign::Center, 1.0);
            }

            // Editable trigger message input
            let msg_rect = Rect::new(sx + 12, 416, 430, 26);
            c.fill_rounded_rect(msg_rect.x, msg_rect.y, msg_rect.w, msg_rect.h, 5, rgba(0x0b, 0x15, 0x10, 255));
            c.stroke_rounded_rect(
                msg_rect.x,
                msg_rect.y,
                msg_rect.w,
                msg_rect.h,
                5,
                1,
                if ed.text_edit == EditorTextEdit::TriggerMsg { rgba(0xff, 0xd2, 0x3f, 255) } else { rgba(255, 255, 255, 45) },
            );
            let shown_msg = if ed.text_edit == EditorTextEdit::TriggerMsg {
                format!("Msg: {}|", tr.msg)
            } else if tr.msg.is_empty() {
                "Msg: (click to add toast message)".to_string()
            } else {
                format!("Msg: {}", tr.msg)
            };
            let clipped_msg = clip_text(fonts, &shown_msg, 416.0, 12);
            let msg_fg = if tr.msg.is_empty() && ed.text_edit != EditorTextEdit::TriggerMsg {
                rgba(155, 175, 162, 190)
            } else {
                rgba(0xa9, 0xcb, 0xb4, 255)
            };
            c.draw_text(fonts, &clipped_msg, (msg_rect.x + 8) as f32, (msg_rect.y + 13) as f32, 12, msg_fg, TextAlign::Left, 1.0);
            ed.hitboxes.push(EditorHitbox { rect: msg_rect, action: EditorAction::FocusTriggerMsg });

            c.draw_text(fonts, "Cyan line = target -> spawn • Lavender = AfterTrigger chain.", (sx + 14) as f32, 464.0, 11, rgba(0xc9, 0xd8, 0xcc, 255), TextAlign::Left, 1.0);
            c.draw_text(fonts, "Triggered bosses/eggs are included in floor goals & rank.", (sx + 14) as f32, 484.0, 11, rgba(0xa9, 0xcb, 0xb4, 255), TextAlign::Left, 1.0);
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
        let (msg, yes_lbl, yes_act) = match ed.confirm {
            EditorConfirm::Reset => (
                "Reset this floor to its built-in default?".to_string(),
                "Reset floor".to_string(),
                EditorAction::ConfirmReset,
            ),
            EditorConfirm::PlaytestWithErrors => (
                "This floor has validation errors. Playtest anyway?".to_string(),
                "Playtest anyway".to_string(),
                EditorAction::ConfirmPlaytest,
            ),
            EditorConfirm::ShrinkSize => {
                let (nw, nh) = ed.pending_resize.unwrap_or((MIN_MAP, MIN_MAP));
                (
                    format!("Shrinking to {nw}x{nh} will crop outer tiles. Continue?"),
                    "Shrink & crop".to_string(),
                    EditorAction::ConfirmResize,
                )
            }
            EditorConfirm::None => unreachable!(),
        };

        let modal_w = 620i32;
        let modal_x = (UW as i32 - modal_w) / 2;
        let mut err_lines: Vec<String> = Vec::new();
        if ed.confirm == EditorConfirm::PlaytestWithErrors {
            let max_show = 5usize;
            for e in val.errors.iter().take(max_show) {
                err_lines.push(format!("• {e}"));
            }
            if val.errors.len() > max_show {
                err_lines.push(format!("+ {} more error(s)", val.errors.len() - max_show));
            }
            if err_lines.is_empty() {
                err_lines.push("• Unknown validation error".to_string());
            }
        }
        let list_h = if err_lines.is_empty() {
            0
        } else {
            err_lines.len() as i32 * 19 + 16
        };
        let modal_h = if err_lines.is_empty() { 152 } else { 126 + list_h };
        let modal_y = (UH as i32 - modal_h) / 2;

        c.fill_pixel_panel(
            modal_x,
            modal_y,
            modal_w,
            modal_h,
            rgba(0x13, 0x2b, 0x1f, 255),
            rgba(59, 99, 74, 220),
            rgba(8, 18, 13, 250),
            rgba(0xff, 0xd2, 0x3f, 255),
        );

        let title_y = modal_y + if err_lines.is_empty() { 46 } else { 34 };
        c.draw_text(
            fonts,
            &msg,
            (UW / 2) as f32,
            title_y as f32,
            14,
            rgba(0xf7, 0xf0, 0xdd, 255),
            TextAlign::Center,
            1.0,
        );

        if !err_lines.is_empty() {
            let bx = modal_x + 24;
            let by = modal_y + 56;
            let bw = modal_w - 48;
            c.fill_rect(bx, by, bw, list_h, rgba(0x0b, 0x1a, 0x13, 240));
            c.stroke_rect(bx, by, bw, list_h, 1, rgba(0xd9, 0x62, 0x52, 185));
            let max_txt_w = (bw - 24) as f32;
            for (li, raw_line) in err_lines.iter().enumerate() {
                let mut line = raw_line.clone();
                if fonts.measure(&line, 11) > max_txt_w {
                    while !line.is_empty() && fonts.measure(&format!("{line}..."), 11) > max_txt_w {
                        line.pop();
                    }
                    line.push_str("...");
                }
                c.draw_text(
                    fonts,
                    &line,
                    (bx + 12) as f32,
                    (by + 16 + li as i32 * 19) as f32,
                    11,
                    rgba(0xff, 0x9b, 0x8a, 255),
                    TextAlign::Left,
                    1.0,
                );
            }
        }

        let btn_w = 160i32;
        let btn_h = 36i32;
        let btn_gap = 28i32;
        let yes_x = (UW as i32 - (btn_w * 2 + btn_gap)) / 2;
        let no_x = yes_x + btn_w + btn_gap;
        let btn_y = modal_y + modal_h - 52;
        ed_btn(c, fonts, &mut ed.hitboxes, yes_x, btn_y, btn_w, btn_h, &yes_lbl, rgba(0xff, 0xd2, 0x3f, 255), INK, yes_act);
        ed_btn(c, fonts, &mut ed.hitboxes, no_x, btn_y, btn_w, btn_h, "Cancel", rgba(0x20, 0x42, 0x31, 255), rgba(0xf7, 0xf0, 0xdd, 255), EditorAction::CancelConfirm);
        let fx = if ed.confirm_yes { yes_x } else { no_x };
        c.draw_focus_brackets(Rect::new(fx, btn_y, btn_w, btn_h), rgba(0xa8, 0xdd, 0x6a, 255), 0.0);
    }
}

fn info_col(item: &EdTileInfo) -> u32 {
    item.color
}
