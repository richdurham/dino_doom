use std::collections::HashSet;

use crate::assets::{decode_roar_mp3, ArtBank};
use crate::audio::AudioEngine;
use crate::constants::{rgba, MAX_RW, PAD_LOOK_DEAD, PAD_MOVE_DEAD, RH, RW, SENS};
use crate::events::{AudioEvent, SfxKind};
use crate::levels::load_factory_levels;
use crate::math::clamp;
use crate::render::{camera, render_world_sized, TitleShowcase};
use crate::storage::{
    custom_levels_to_json, load_custom_levels_from_str, take_levels_dirty, take_settings_dirty,
    BindAction, Settings,
};
use crate::ui::editor::{
    draw_editor, EditorAction, EditorConfirm, EditorFocus, EditorModal, EditorState, EditorTextEdit,
    EditorTool, GridPickMode,
};
use crate::ui::hud::draw_hud;
use crate::ui::menus::{draw_menu, spatial_menu_move, MenuState, UiAction};
use crate::ui::{blend_u32, Canvas, FontCache, Rect, UH, UW};
use crate::world::{AttackKind, GameMode, GameState};

pub const FLAG_WANT_LOCK: u32 = 1 << 0;
pub const FLAG_TOGGLE_FULLSCREEN: u32 = 1 << 1;
pub const FLAG_EXPORT_JSON: u32 = 1 << 2;
pub const FLAG_IMPORT_JSON: u32 = 1 << 3;
pub const FLAG_SETTINGS_DIRTY: u32 = 1 << 4;
pub const FLAG_LEVELS_DIRTY: u32 = 1 << 5;
pub const FLAG_RUMBLE: u32 = 1 << 6;
pub const FLAG_OPEN_URL: u32 = 1 << 7;
pub const FLAG_TEXT_INPUT: u32 = 1 << 8;

const BTN_A: u32 = 1 << 0;
const BTN_B: u32 = 1 << 1;
const BTN_X: u32 = 1 << 2;
const BTN_Y: u32 = 1 << 3;
const BTN_LB: u32 = 1 << 4;
const BTN_RB: u32 = 1 << 5;
const BTN_BACK: u32 = 1 << 8;
const BTN_START: u32 = 1 << 9;
const BTN_LS: u32 = 1 << 10;
const BTN_RS: u32 = 1 << 11;
const BTN_UP: u32 = 1 << 12;
const BTN_DOWN: u32 = 1 << 13;
const BTN_LEFT: u32 = 1 << 14;
const BTN_RIGHT: u32 = 1 << 15;

#[inline]
fn finite_clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { 0.0 }
}

fn pad_stick(x: f32, y: f32, dead: f32) -> (f32, f32) {
    if !x.is_finite() || !y.is_finite() {
        return (0.0, 0.0);
    }
    let m = x.hypot(y);
    if !m.is_finite() || m <= dead {
        return (0.0, 0.0);
    }
    let k = ((m - dead) / (1.0 - dead)).min(1.0) / m;
    (x * k, y * k)
}

fn is_bindable_key(name: &str) -> bool {
    matches!(
        name,
        "A" | "B"
            | "C"
            | "D"
            | "E"
            | "F"
            | "G"
            | "H"
            | "I"
            | "J"
            | "K"
            | "L"
            | "M"
            | "N"
            | "O"
            | "P"
            | "Q"
            | "R"
            | "S"
            | "T"
            | "U"
            | "V"
            | "W"
            | "X"
            | "Y"
            | "Z"
            | "0"
            | "1"
            | "2"
            | "3"
            | "4"
            | "5"
            | "6"
            | "7"
            | "8"
            | "9"
            | "Space"
            | "Return"
            | "Tab"
            | "Backspace"
            | "Delete"
            | "Insert"
            | "Home"
            | "End"
            | "PageUp"
            | "PageDown"
            | "Up"
            | "Down"
            | "Left"
            | "Right"
            | "Shift"
            | "LShift"
            | "RShift"
            | "LCtrl"
            | "RCtrl"
            | "LAlt"
            | "RAlt"
            | "Minus"
            | "Equals"
            | "LeftBracket"
            | "RightBracket"
            | "Backslash"
            | "Semicolon"
            | "Quote"
            | "Comma"
            | "Period"
            | "Slash"
            | "Backquote"
            | "F1"
            | "F2"
            | "F3"
            | "F4"
            | "F5"
            | "F6"
            | "F7"
            | "F8"
            | "F9"
            | "F10"
            | "F12"
    )
}

pub struct WebApp {
    art: ArtBank,
    fonts: FontCache,
    audio: AudioEngine,
    pub gs: GameState,
    rw: usize,
    world_buf: Vec<u32>,
    zbuf: Vec<f32>,
    pub ui_cv: Canvas,
    menu_cv: Canvas,
    frozen_bg: Vec<u32>,
    title_bg: TitleShowcase,
    pub ms: MenuState,
    pub ed: EditorState,
    held_keys: HashSet<String>,
    dragging_slider: Option<usize>,
    frozen: bool,
    last_mode: GameMode,
    lt_was: bool,
    rt_was: bool,
    pad_buttons_prev: u32,
    pad_connected: bool,
    pad_lx: f32,
    pad_ly: f32,
    pad_rx: f32,
    pad_ry: f32,
    pad_lt: f32,
    pad_rt: f32,
    pad_buttons_cur: u32,
    pad_menu_dir: i8,
    pad_menu_repeat: f32,
    ed_dir: i8,
    ed_repeat: f32,
    touch_fwd: f32,
    touch_strafe: f32,
    audio_buf: Vec<f32>,
    audio_rendered: bool,
    pub settings_json_buf: String,
    pub levels_json_buf: String,
    pub export_json_buf: String,
    pub open_url_buf: String,
    pending_flags: u32,
    pub rumble_weak: f32,
    pub rumble_strong: f32,
    pub rumble_ms: u32,
}

impl WebApp {
    pub fn new() -> Result<Self, String> {
        let art = ArtBank::load_embedded()?;
        let (roar, roar_sr) = decode_roar_mp3()?;
        let fonts = FontCache::new();
        let factory = load_factory_levels();
        let mut set = Settings::default();
        set.sanitize(factory.len(), 3);
        let gs = GameState::new(factory.clone(), set, 0x5EED_1234);
        let title_bg = TitleShowcase::new(&factory[0]);
        let audio = AudioEngine::new(roar, roar_sr);
        let _ = take_settings_dirty();
        let _ = take_levels_dirty();

        Ok(Self {
            art,
            fonts,
            audio,
            last_mode: gs.mode,
            gs,
            rw: RW,
            world_buf: vec![0u32; RW * RH],
            zbuf: vec![0.0f32; RW],
            ui_cv: Canvas::new(UW, UH),
            menu_cv: Canvas::new(UW, UH),
            frozen_bg: vec![0u32; UW * UH],
            title_bg,
            ms: MenuState::default(),
            ed: EditorState::default(),
            held_keys: HashSet::new(),
            dragging_slider: None,
            frozen: false,
            lt_was: false,
            rt_was: false,
            pad_buttons_prev: 0,
            pad_connected: false,
            pad_lx: 0.0,
            pad_ly: 0.0,
            pad_rx: 0.0,
            pad_ry: 0.0,
            pad_lt: 0.0,
            pad_rt: 0.0,
            pad_buttons_cur: 0,
            pad_menu_dir: 0,
            pad_menu_repeat: 0.0,
            ed_dir: 0,
            ed_repeat: 0.0,
            touch_fwd: 0.0,
            touch_strafe: 0.0,
            audio_buf: Vec::new(),
            audio_rendered: false,
            settings_json_buf: String::new(),
            levels_json_buf: String::new(),
            export_json_buf: String::new(),
            open_url_buf: String::new(),
            pending_flags: 0,
            rumble_weak: 0.0,
            rumble_strong: 0.0,
            rumble_ms: 0,
        })
    }

    pub fn load_settings_json(&mut self, raw: &str) {
        let count = self.gs.factory_levels.len();
        self.gs.set = Settings::from_json_str(raw, count, 3);
        let _ = take_settings_dirty();
    }

    pub fn load_custom_levels_json(&mut self, raw: &str) {
        load_custom_levels_from_str(raw, &mut self.gs.levels, &self.gs.factory_levels);
        let _ = take_levels_dirty();
    }

    pub fn set_fullscreen_state(&mut self, is_fs: bool) {
        if self.gs.set.fullscreen != is_fs {
            self.gs.set.fullscreen = is_fs;
            self.gs.save_set();
        }
    }

    pub fn set_touch_mode(&mut self, on: bool) {
        self.gs.touch_on = on;
    }

    pub fn hud_roars(&self) -> (i32, i32) {
        (self.gs.player.roars, self.gs.player.max_roars)
    }

    pub fn set_render_width(&mut self, new_rw: usize) -> usize {
        let rw = (new_rw.clamp(RW, MAX_RW)) & !1;
        if rw != self.rw {
            self.rw = rw;
            let uw = rw * 2;
            self.world_buf.resize(rw * RH, 0);
            self.zbuf.resize(rw, 0.0);
            self.ui_cv.resize(uw, UH);
            self.frozen_bg.resize(uw * UH, 0);
            self.frozen = false;
        }
        self.ui_cv.w
    }

    fn menu_offset_x(&self) -> i32 {
        (self.ui_cv.w as i32 - UW as i32) / 2
    }

    pub fn wants_lock(&self) -> bool {
        self.gs.mode == GameMode::Play
    }

    fn key_matches(&self, a: BindAction, key_name: &str) -> bool {
        self.gs.set.keys.matches_key(a, key_name)
    }

    fn held(&self, key_name: &str) -> bool {
        self.held_keys.contains(key_name)
    }

    fn held_act(&self, a: BindAction) -> bool {
        let bound = self.gs.set.keys.get(a);
        if bound.eq_ignore_ascii_case("Shift")
            || bound.eq_ignore_ascii_case("LShift")
            || bound.eq_ignore_ascii_case("RShift")
        {
            self.held("Shift") || self.held("LShift") || self.held("RShift")
        } else {
            self.held_keys.iter().any(|k| k.eq_ignore_ascii_case(bound))
        }
    }

    fn apply_slider_at(&mut self, w: &crate::ui::menus::UiWidget, ux: i32) {
        let t = ((ux - w.rect.x - 10) as f32 / (w.rect.w - 20).max(1) as f32).clamp(0.0, 1.0);
        match w.action {
            UiAction::AdjustLook(_) => self.gs.set.sens = clamp((0.3 + t * 3.1) * SENS, 0.0008, 0.009),
            UiAction::AdjustStick(_) => self.gs.set.pad_sens = clamp(0.3 + t * 2.2, 0.3, 2.5),
            UiAction::AdjustBehindDist(_) => {
                let d = clamp(
                    crate::constants::BEHIND_BACK_MIN
                        + t * (crate::constants::BEHIND_BACK_MAX - crate::constants::BEHIND_BACK_MIN),
                    crate::constants::BEHIND_BACK_MIN,
                    crate::constants::BEHIND_BACK_MAX,
                );
                self.gs.set.behind_dist = d;
                self.gs.player.desired_back = d;
                self.gs.player.cam_back = if matches!(
                    self.gs.set.behind_cam_mode,
                    crate::storage::BehindCamMode::Translucent
                        | crate::storage::BehindCamMode::Peephole
                ) {
                    d
                } else {
                    self.gs.player.cam_back.min(d)
                };
            }
            UiAction::AdjustMusicVol(_) => {
                self.gs.set.music_vol = t;
                self.gs.set.music = true;
            }
            UiAction::AdjustSfxVol(_) => self.gs.set.sfx_vol = t,
            _ => {}
        }
        self.gs.save_set();
    }

    fn menu_step_dir(&mut self, dir: i8) {
        match dir {
            1 | 2 => {
                let prev = self.ms.focus;
                self.ms.focus = spatial_menu_move(&self.ms.widgets, self.ms.focus, dir);
                if self.ms.focus != prev {
                    self.gs.push_sfx(SfxKind::UiMove);
                }
            }
            3 | 4 => {
                let sign = if dir == 3 { -1.0 } else { 1.0 };
                let adjusted = if self.gs.mode == GameMode::Settings {
                    self.ms.widgets.get(self.ms.focus).and_then(|w| {
                        if !w.is_slider {
                            return None;
                        }
                        match w.action {
                            UiAction::AdjustLook(_) => Some(UiAction::AdjustLook(0.1 * sign)),
                            UiAction::AdjustStick(_) => Some(UiAction::AdjustStick(0.1 * sign)),
                            UiAction::AdjustBehindDist(_) => Some(UiAction::AdjustBehindDist(0.07 * sign)),
                            UiAction::AdjustMusicVol(_) => Some(UiAction::AdjustMusicVol(0.05 * sign)),
                            UiAction::AdjustSfxVol(_) => Some(UiAction::AdjustSfxVol(0.05 * sign)),
                            _ => None,
                        }
                    })
                } else {
                    None
                };
                if let Some(a) = adjusted {
                    self.apply_menu_action(a);
                } else {
                    let prev = self.ms.focus;
                    self.ms.focus = spatial_menu_move(&self.ms.widgets, self.ms.focus, dir);
                    if self.ms.focus != prev {
                        self.gs.push_sfx(SfxKind::UiMove);
                    }
                }
            }
            _ => {}
        }
    }

    fn run_editor_action(
        &mut self,
        action: EditorAction,
        ux_opt: Option<(i32, Rect)>,
        from_key_or_pad: bool,
    ) {
        match action {
            EditorAction::ExportJson => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.ed.open_export_modal(&self.gs);
                self.export_json_buf = self.ed.export_code.clone();
                self.pending_flags |= FLAG_EXPORT_JSON;
            }
            EditorAction::CopyShareCode => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.export_json_buf = self.ed.export_code.clone();
                self.ed.modal_status = "Copied share code to clipboard!".to_string();
                self.ed.modal_status_ok = true;
                self.pending_flags |= FLAG_EXPORT_JSON;
            }
            EditorAction::CopyShareUrl => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.export_json_buf = self.ed.export_url.clone();
                self.ed.modal_status = "Copied playable web link to clipboard!".to_string();
                self.ed.modal_status_ok = true;
                self.pending_flags |= FLAG_EXPORT_JSON;
            }
            EditorAction::CopyShareJson => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.export_json_buf = self.ed.export_json(&self.gs);
                self.ed.modal_status = "Copied full level JSON to clipboard!".to_string();
                self.ed.modal_status_ok = true;
                self.pending_flags |= FLAG_EXPORT_JSON;
            }
            EditorAction::ImportJson => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.ed.open_import_modal();
            }
            EditorAction::PasteImportCode => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.pending_flags |= FLAG_IMPORT_JSON;
            }
            EditorAction::ConfirmImportCode => {
                let ok = self.ed.confirm_import_modal(&mut self.gs);
                self.gs.push_sfx(if ok { SfxKind::UiConfirm } else { SfxKind::UiBack });
            }
            EditorAction::CloseModal => {
                self.gs.push_sfx(SfxKind::UiBack);
                self.ed.close_modal();
            }
            EditorAction::AdjustCeilH(v) => {
                if let Some((ux, rect)) = ux_opt {
                    let t = ((ux - rect.x) as f32 / rect.w.max(1) as f32).clamp(0.0, 1.0);
                    self.ed
                        .apply_action(&mut self.gs, EditorAction::AdjustCeilH(1.0 + t * 3.0));
                } else {
                    self.gs.push_sfx(SfxKind::UiMove);
                    self.ed
                        .apply_action(&mut self.gs, EditorAction::AdjustCeilH(v + 0.25));
                }
            }
            EditorAction::SelectTile(ch) => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.ed.apply_action(&mut self.gs, EditorAction::SelectTile(ch));
                if from_key_or_pad {
                    self.ed.focus = EditorFocus::Grid;
                }
            }
            EditorAction::SelectFloorPaint(ch) => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.ed.apply_action(&mut self.gs, EditorAction::SelectFloorPaint(ch));
                if from_key_or_pad {
                    self.ed.focus = EditorFocus::Grid;
                }
            }
            EditorAction::Close | EditorAction::CancelConfirm => {
                self.gs.push_sfx(SfxKind::UiBack);
                self.ed.apply_action(&mut self.gs, action);
            }
            EditorAction::Paint { .. } => self.ed.apply_action(&mut self.gs, action),
            other => {
                self.gs.push_sfx(SfxKind::UiConfirm);
                self.ed.apply_action(&mut self.gs, other);
            }
        }
    }

    fn step_editor_dir(&mut self, dir: i8, paint_held: bool, erase_held: bool) {
        if self.ed.has_blocking_overlay() {
            if self.ed.confirm != EditorConfirm::None && (dir == 3 || dir == 4) {
                self.ed.confirm_yes = !self.ed.confirm_yes;
                self.gs.push_sfx(SfxKind::UiMove);
            }
            return;
        }
        match self.ed.focus {
            EditorFocus::Grid => {
                self.ed.move_cursor(dir);
                let (cx, cy) = self.ed.cursor;
                if paint_held {
                    let ch = self.ed.effective_paint_char(false);
                    self.ed.paint_cell(&mut self.gs, cx, cy, ch);
                } else if erase_held {
                    self.ed.paint_cell(&mut self.gs, cx, cy, '.');
                }
            }
            EditorFocus::Ui => {
                if dir == 3 || dir == 4 {
                    if let Some(hb) = self.ed.hitboxes.get(self.ed.ui_focus) {
                        if let EditorAction::AdjustCeilH(v) = hb.action {
                            let delta = if dir == 3 { -0.1 } else { 0.1 };
                            self.ed
                                .apply_action(&mut self.gs, EditorAction::AdjustCeilH(v + delta));
                            self.gs.push_sfx(SfxKind::UiMove);
                            return;
                        }
                    }
                }
                let prev = self.ed.ui_focus;
                self.ed.move_ui_focus(dir);
                if self.ed.ui_focus != prev {
                    self.gs.push_sfx(SfxKind::UiMove);
                }
            }
        }
    }

    fn apply_menu_action(&mut self, action: UiAction) {
        match &action {
            UiAction::PressStart | UiAction::OpenUrl(_) | UiAction::Quit => {}
            UiAction::Back | UiAction::ToTitle => self.gs.push_sfx(SfxKind::UiBack),
            UiAction::AdjustLook(_)
            | UiAction::AdjustStick(_)
            | UiAction::AdjustBehindDist(_)
            | UiAction::AdjustMusicVol(_)
            | UiAction::AdjustSfxVol(_) => self.gs.push_sfx(SfxKind::UiMove),
            _ => self.gs.push_sfx(SfxKind::UiConfirm),
        }
        match action {
            UiAction::PressStart => {
                self.gs.push_sfx(SfxKind::Roar);
                if self.gs.shared_level.is_some() && !self.gs.shared_prompted {
                    self.gs.shared_prompted = true;
                    self.gs.mode = GameMode::SharedPreview;
                } else {
                    self.gs.mode = GameMode::Title;
                }
                self.ms.focus = 0;
            }
            UiAction::Continue => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                self.gs.continue_game();
            }
            UiAction::NewGame(easy) => {
                if self.gs.set.run.is_some() {
                    self.ms.pending_easy = easy;
                    self.gs.mode = GameMode::ConfirmNew;
                    self.ms.focus = 0;
                } else {
                    self.ms.back_stack.clear();
                    self.ms.rebinding = None;
                    self.gs.start_game(easy);
                }
            }
            UiAction::StartGame(easy) => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                self.gs.start_game(easy);
            }
            UiAction::OpenEditor(floor_idx) => {
                self.ms.rebinding = None;
                self.ed.open(&mut self.gs, floor_idx);
            }
            UiAction::OpenSettings => {
                self.ms.back_stack.push(self.gs.mode);
                self.ms.rebinding = None;
                self.gs.mode = GameMode::Settings;
                self.ms.focus = 0;
            }
            UiAction::OpenControls => {
                self.ms.back_stack.push(self.gs.mode);
                self.ms.controls_pad_tab = self.gs.pad_on;
                self.ms.rebinding = None;
                self.gs.mode = GameMode::Controls;
                self.ms.focus = 0;
            }
            UiAction::ControlsTab(pad) => {
                self.ms.controls_pad_tab = pad;
                self.ms.rebinding = None;
                self.ms.focus = if pad { 1 } else { 0 };
            }
            UiAction::StartRebind(act) => {
                self.ms.rebinding = Some(act);
            }
            UiAction::ResetBindings => {
                self.gs.set.keys.reset_defaults();
                self.gs.save_set();
                self.ms.rebinding = None;
            }
            UiAction::OpenCredits => {
                self.ms.back_stack.push(self.gs.mode);
                self.ms.rebinding = None;
                self.gs.mode = GameMode::Credits;
                self.ms.focus = 0;
            }
            UiAction::Back => {
                self.gs.save_set();
                self.ms.rebinding = None;
                self.gs.mode = self.ms.back_stack.pop().unwrap_or(GameMode::Title);
                self.ms.focus = 0;
            }
            UiAction::Resume => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                self.gs.mode = GameMode::Play;
                self.gs.status_sub = None;
            }
            UiAction::RestartFloor => {
                self.gs.load_level(self.gs.cur_level, true);
            }
            UiAction::ToggleMusic => self.gs.toggle_music(),
            UiAction::ToggleBehind => {
                self.gs.toggle_view();
                if !self.gs.set.behind
                    && self.ms.widgets.len() > 5
                    && self.ms.focus >= self.ms.widgets.len() - 5
                {
                    self.ms.focus = self.ms.focus.saturating_sub(5);
                }
            }
            UiAction::SetBehindCamMode(mode) => {
                self.gs.set.behind_cam_mode = mode;
                self.gs.sync_cam_opts();
                self.gs.save_set();
            }
            UiAction::ToggleInvert => {
                self.gs.set.invert = !self.gs.set.invert;
                self.gs.save_set();
            }
            UiAction::ToggleRumble => {
                self.gs.set.rumble = !self.gs.set.rumble;
                self.gs.save_set();
                self.gs.push_rumble(0.35, 0.75, 250);
            }
            UiAction::ToggleFullscreen => {
                self.pending_flags |= FLAG_TOGGLE_FULLSCREEN;
            }
            UiAction::AdjustLook(delta) => {
                self.gs.set.sens = clamp(self.gs.set.sens + delta * SENS, 0.0008, 0.009);
                self.gs.save_set();
            }
            UiAction::AdjustStick(delta) => {
                self.gs.set.pad_sens = clamp(self.gs.set.pad_sens + delta, 0.3, 2.5);
                self.gs.save_set();
            }
            UiAction::AdjustBehindDist(delta) => {
                self.gs.set.behind_dist = clamp(
                    self.gs.set.behind_dist + delta,
                    crate::constants::BEHIND_BACK_MIN,
                    crate::constants::BEHIND_BACK_MAX,
                );
                self.gs.player.desired_back = self.gs.set.behind_dist;
                self.gs.player.cam_back = self.gs.set.behind_dist;
                self.gs.save_set();
            }
            UiAction::AdjustMusicVol(delta) => {
                self.gs.set.music_vol = clamp(self.gs.set.music_vol + delta, 0.0, 1.0);
                self.gs.set.music = true;
                self.gs.save_set();
            }
            UiAction::AdjustSfxVol(delta) => {
                self.gs.set.sfx_vol = clamp(self.gs.set.sfx_vol + delta, 0.0, 1.0);
                self.gs.save_set();
            }
            UiAction::NextFloor => {
                let next = (self.gs.cur_level + 1).min(self.gs.levels.len().saturating_sub(1));
                self.gs.load_level(next, false);
            }
            UiAction::OpenFloorSelect => {
                self.ms.back_stack.push(self.gs.mode);
                self.ms.rebinding = None;
                self.gs.mode = GameMode::FloorSelect;
                self.ms.focus = 0;
            }
            UiAction::PlayFloorSelect(idx) => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                self.gs.start_floor_select(idx);
            }
            UiAction::OpenVictory => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                self.gs.mode = GameMode::Victory;
                self.ms.focus = 0;
            }
            UiAction::OpenSharedPreview => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                self.gs.mode = GameMode::SharedPreview;
                self.ms.focus = 0;
            }
            UiAction::PlaySharedLevel => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                self.gs.start_shared_level();
            }
            UiAction::ImportSharedToEditor => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                if let Some(lvl) = self.gs.shared_level.clone() {
                    self.gs.levels[0] = lvl;
                    self.ed.open(&mut self.gs, 0);
                    self.ed.save_current(&mut self.gs);
                    self.ed.note = format!("Loaded shared floor \"{}\" into Floor 1.", self.gs.levels[0].name);
                }
            }
            UiAction::ToTitle => {
                self.ms.back_stack.clear();
                self.ms.rebinding = None;
                self.gs.mode = GameMode::Title;
                self.gs.status_sub = None;
                self.ms.focus = 0;
            }
            UiAction::BackToEditor => {
                let floor = self.gs.cur_level;
                self.ed.open(&mut self.gs, floor);
            }
            UiAction::OpenUrl(url) => {
                self.open_url_buf = url.to_string();
                self.pending_flags |= FLAG_OPEN_URL;
            }
            UiAction::OpenUpdate
            | UiAction::CheckUpdates
            | UiAction::InstallUpdate
            | UiAction::OpenReleasePage
            | UiAction::ToggleCheckUpdates => {}
            UiAction::Quit => {}
        }
    }

    pub fn on_key(&mut self, key_name: &str, down: bool, shift: bool, repeat: bool) {
        if !down {
            self.held_keys.remove(key_name);
            if self.gs.mode == GameMode::Editor
                && matches!(key_name, "Space" | "Backspace" | "Delete" | "X")
            {
                self.ed.end_stroke(&mut self.gs);
            }
            return;
        }

        self.gs.pad_on = false;

        if !repeat && key_name == "F11" {
            self.apply_menu_action(UiAction::ToggleFullscreen);
            return;
        }

        if self.gs.mode == GameMode::Controls {
            if let Some(act) = self.ms.rebinding {
                if !repeat {
                    if key_name == "Escape" {
                        self.ms.rebinding = None;
                    } else if is_bindable_key(key_name) {
                        self.gs.set.keys.set_or_swap(act, key_name.to_string());
                        self.gs.save_set();
                        self.ms.rebinding = None;
                    }
                }
                return;
            }
        }

        if self.gs.mode == GameMode::Editor && self.ed.is_text_editing() {
            match key_name {
                "Backspace" => match self.ed.text_edit {
                    EditorTextEdit::FloorName => { self.gs.levels[self.ed.floor_idx].name.pop(); }
                    EditorTextEdit::FloorSub => { self.gs.levels[self.ed.floor_idx].sub.pop(); }
                    EditorTextEdit::TriggerMsg => {
                        if let Some(tr) = self.gs.levels[self.ed.floor_idx].triggers.get_mut(self.ed.selected_trigger) {
                            tr.msg.pop();
                        }
                    }
                    EditorTextEdit::ImportCode => {
                        self.ed.import_buf.pop();
                        self.ed.modal_status.clear();
                    }
                    EditorTextEdit::None => {}
                },
                "Return" => {
                    if self.ed.text_edit == EditorTextEdit::ImportCode {
                        let _ = self.ed.confirm_import_modal(&mut self.gs);
                    } else {
                        self.ed.text_edit = EditorTextEdit::None;
                        self.ed.save_current(&mut self.gs);
                    }
                }
                "Escape" => {
                    if self.ed.text_edit == EditorTextEdit::ImportCode {
                        self.ed.close_modal();
                    } else {
                        self.ed.text_edit = EditorTextEdit::None;
                        self.ed.save_current(&mut self.gs);
                    }
                }
                _ => {}
            }
            return;
        }

        if self.gs.mode == GameMode::Press {
            if !repeat {
                self.apply_menu_action(UiAction::PressStart);
            }
            return;
        }

        self.held_keys.insert(key_name.to_string());
        if repeat {
            return;
        }

        let dismiss_blocked =
            matches!(self.gs.mode, GameMode::Clear | GameMode::Dead) && self.gs.clear_wait > 0.0;

        if key_name == "Escape" {
            if self.gs.mode == GameMode::Editor {
                if self.ed.modal != EditorModal::None {
                    self.ed.close_modal();
                    self.gs.push_sfx(SfxKind::UiBack);
                } else if self.ed.confirm != EditorConfirm::None {
                    self.ed.confirm = EditorConfirm::None;
                    self.gs.push_sfx(SfxKind::UiBack);
                } else if self.ed.focus == EditorFocus::Ui {
                    self.ed.focus = EditorFocus::Grid;
                    self.ed.text_edit = EditorTextEdit::None;
                    self.gs.push_sfx(SfxKind::UiMove);
                } else {
                    self.gs.push_sfx(SfxKind::UiBack);
                    self.ed.close(&mut self.gs);
                }
            } else if matches!(
                self.gs.mode,
                GameMode::Settings | GameMode::Controls | GameMode::Credits | GameMode::FloorSelect
            ) {
                self.apply_menu_action(UiAction::Back);
            } else if matches!(self.gs.mode, GameMode::Victory | GameMode::SharedPreview) {
                self.apply_menu_action(UiAction::ToTitle);
            } else if self.gs.mode == GameMode::Play {
                self.gs.mode = GameMode::Paused;
                self.ms.focus = 0;
            } else if self.gs.mode == GameMode::Paused {
                self.gs.mode = GameMode::Play;
            }
        } else if self.gs.mode == GameMode::Editor {
            if self.ed.modal == EditorModal::Export {
                if key_name == "Return" || key_name == "Space" {
                    self.ed.close_modal();
                    self.gs.push_sfx(SfxKind::UiBack);
                }
            } else if self.ed.confirm != EditorConfirm::None {
                match key_name {
                    "Left" | "Right" | "A" | "D" | "Tab" => {
                        self.ed.confirm_yes = !self.ed.confirm_yes;
                        self.gs.push_sfx(SfxKind::UiMove);
                    }
                    "Return" | "Space" => {
                        let act = match (self.ed.confirm_yes, self.ed.confirm) {
                            (true, EditorConfirm::Reset) => EditorAction::ConfirmReset,
                            (true, EditorConfirm::PlaytestWithErrors) => {
                                EditorAction::ConfirmPlaytest
                            }
                            (true, EditorConfirm::ShrinkSize) => EditorAction::ConfirmResize,
                            _ => EditorAction::CancelConfirm,
                        };
                        self.gs.push_sfx(if matches!(act, EditorAction::CancelConfirm) {
                            SfxKind::UiBack
                        } else {
                            SfxKind::UiConfirm
                        });
                        self.ed.apply_action(&mut self.gs, act);
                    }
                    _ => {}
                }
            } else {
                let paint_held = self.held("Space");
                let erase_held =
                    self.held("Backspace") || self.held("Delete");
                match key_name {
                    "Tab" => {
                        self.ed.toggle_focus();
                        self.gs.push_sfx(SfxKind::UiMove);
                    }
                    "F5" => {
                        self.gs.push_sfx(SfxKind::UiConfirm);
                        self.ed.apply_action(&mut self.gs, EditorAction::Playtest);
                    }
                    "LeftBracket" | "Q" => {
                        self.ed.cycle_brush(-1);
                        self.gs.push_sfx(SfxKind::UiMove);
                    }
                    "RightBracket" | "E" => {
                        self.ed.cycle_brush(1);
                        self.gs.push_sfx(SfxKind::UiMove);
                    }
                    "0" => { self.gs.push_sfx(SfxKind::UiConfirm); self.ed.apply_action(&mut self.gs, EditorAction::SelectFloor(0)); }
                    "1" => { self.gs.push_sfx(SfxKind::UiConfirm); self.ed.apply_action(&mut self.gs, EditorAction::SelectFloor(1)); }
                    "2" => { self.gs.push_sfx(SfxKind::UiConfirm); self.ed.apply_action(&mut self.gs, EditorAction::SelectFloor(2)); }
                    "3" => { self.gs.push_sfx(SfxKind::UiConfirm); self.ed.apply_action(&mut self.gs, EditorAction::SelectFloor(3)); }
                    "4" => { self.gs.push_sfx(SfxKind::UiConfirm); self.ed.apply_action(&mut self.gs, EditorAction::SelectFloor(4)); }
                    "5" => { self.gs.push_sfx(SfxKind::UiConfirm); self.ed.apply_action(&mut self.gs, EditorAction::SelectFloor(5)); }
                    "6" => { self.gs.push_sfx(SfxKind::UiConfirm); self.ed.apply_action(&mut self.gs, EditorAction::SelectFloor(6)); }
                    "Up" | "W" => self.step_editor_dir(1, paint_held, erase_held),
                    "Down" | "S" => self.step_editor_dir(2, paint_held, erase_held),
                    "Left" | "A" => self.step_editor_dir(3, paint_held, erase_held),
                    "Right" | "D" => self.step_editor_dir(4, paint_held, erase_held),
                    "Space" | "Return" => {
                        if self.ed.focus == EditorFocus::Grid {
                            let (cx, cy) = self.ed.cursor;
                            let ch = self.ed.effective_paint_char(false);
                            match self.ed.tool {
                                EditorTool::Pick => self.ed.pick_at(cx, cy),
                                EditorTool::Fill => self.ed.flood_fill(&mut self.gs, cx, cy, ch),
                                _ => {
                                    self.ed.push_undo(&self.gs);
                                    self.ed.paint_cell(&mut self.gs, cx, cy, ch);
                                    self.ed.end_stroke(&mut self.gs);
                                }
                            }
                        } else if let Some(hb) = self.ed.hitboxes.get(self.ed.ui_focus).cloned() {
                            self.run_editor_action(hb.action, None, true);
                        }
                    }
                    "Backspace" | "Delete" => {
                        if self.ed.focus == EditorFocus::Grid {
                            let (cx, cy) = self.ed.cursor;
                            self.ed.push_undo(&self.gs);
                            self.ed.paint_cell(&mut self.gs, cx, cy, '.');
                            self.ed.end_stroke(&mut self.gs);
                        }
                    }
                    "B" => { self.ed.apply_action(&mut self.gs, EditorAction::SetTool(EditorTool::Brush)); self.gs.push_sfx(SfxKind::UiMove); }
                    "X" => { self.ed.apply_action(&mut self.gs, EditorAction::SetTool(EditorTool::Erase)); self.gs.push_sfx(SfxKind::UiMove); }
                    "O" => { self.ed.apply_action(&mut self.gs, EditorAction::SetTool(EditorTool::Room)); self.gs.push_sfx(SfxKind::UiMove); }
                    "R" => { self.ed.apply_action(&mut self.gs, EditorAction::SetTool(EditorTool::Rect)); self.gs.push_sfx(SfxKind::UiMove); }
                    "F" => { self.ed.apply_action(&mut self.gs, EditorAction::SetTool(EditorTool::Fill)); self.gs.push_sfx(SfxKind::UiMove); }
                    "I" => self.ed.pick_under_cursor(),
                    _ => {}
                }
            }
        } else if self.gs.mode == GameMode::Play {
            if self.key_matches(BindAction::ToggleMusic, key_name) {
                self.gs.toggle_music();
            } else if self.key_matches(BindAction::ToggleView, key_name) {
                self.gs.toggle_view();
            } else if self.key_matches(BindAction::Pause, key_name) {
                self.gs.mode = GameMode::Paused;
                self.ms.focus = 0;
            } else if self.key_matches(BindAction::Claw, key_name) {
                crate::combat::attack(&mut self.gs, AttackKind::Claw);
            } else if self.key_matches(BindAction::Bite, key_name) {
                crate::combat::attack(&mut self.gs, AttackKind::Bite);
            } else if self.key_matches(BindAction::Roar, key_name) {
                crate::combat::do_roar(&mut self.gs);
            } else if key_name == "Home" {
                self.gs.input.pitch_center = true;
            }
        } else if self.key_matches(BindAction::Pause, key_name) {
            if matches!(
                self.gs.mode,
                GameMode::Settings | GameMode::Controls | GameMode::Credits
            ) {
                self.apply_menu_action(UiAction::Back);
            } else if self.gs.mode == GameMode::Paused {
                self.gs.mode = GameMode::Play;
            }
        } else if self.key_matches(BindAction::ToggleMusic, key_name) {
            self.gs.toggle_music();
        } else {
            match key_name {
                "Up" | "W" => self.menu_step_dir(1),
                "Down" | "S" => self.menu_step_dir(2),
                "Tab" => {
                    if !self.ms.widgets.is_empty() {
                        let len = self.ms.widgets.len();
                        let prev = self.ms.focus;
                        self.ms.focus = if shift {
                            (self.ms.focus + len - 1) % len
                        } else {
                            (self.ms.focus + 1) % len
                        };
                        if self.ms.focus != prev {
                            self.gs.push_sfx(SfxKind::UiMove);
                        }
                    }
                }
                "Left" | "A" => self.menu_step_dir(3),
                "Right" | "D" => self.menu_step_dir(4),
                "Return" | "Space" => {
                    if !dismiss_blocked {
                        if self.gs.mode == GameMode::Clear && !self.gs.clear_tally.done {
                            self.gs.skip_clear_tally();
                        } else if let Some(w) = self.ms.widgets.get(self.ms.focus).cloned() {
                            if !w.is_slider {
                                self.apply_menu_action(w.action);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub fn on_text(&mut self, text: &str) {
        if self.gs.mode == GameMode::Editor && self.ed.is_text_editing() {
            match self.ed.text_edit {
                EditorTextEdit::FloorName => {
                    let name = &mut self.gs.levels[self.ed.floor_idx].name;
                    for ch in text.chars() {
                        if name.chars().count() < 28 && !ch.is_control() {
                            name.push(ch);
                        }
                    }
                }
                EditorTextEdit::FloorSub => {
                    let sub = &mut self.gs.levels[self.ed.floor_idx].sub;
                    for ch in text.chars() {
                        if sub.chars().count() < 64 && !ch.is_control() {
                            sub.push(ch);
                        }
                    }
                }
                EditorTextEdit::TriggerMsg => {
                    if let Some(tr) = self.gs.levels[self.ed.floor_idx].triggers.get_mut(self.ed.selected_trigger) {
                        for ch in text.chars() {
                            if tr.msg.chars().count() < 56 && !ch.is_control() {
                                tr.msg.push(ch);
                            }
                        }
                    }
                }
                EditorTextEdit::ImportCode => {
                    for ch in text.chars() {
                        if self.ed.import_buf.chars().count() < 16384 && !ch.is_control() {
                            self.ed.import_buf.push(ch);
                        }
                    }
                    self.ed.modal_status.clear();
                }
                EditorTextEdit::None => {}
            }
        }
    }

    pub fn on_mouse_move(&mut self, ux: i32, uy: i32, dx: f32, dy: f32, locked: bool) {
        let mux = ux - self.menu_offset_x();
        if self.gs.mode == GameMode::Play {
            if locked {
                self.gs.pad_on = false;
                self.gs.input.look_dx += clamp(dx, -150.0, 150.0);
                self.gs.input.look_dy += clamp(dy, -150.0, 150.0);
            }
        } else if self.gs.mode == GameMode::Editor {
            self.ed.hover = self.ed.cell_from_point(mux, uy);
            if !self.ed.has_blocking_overlay() && self.ed.drawing && self.ed.drag_start.is_none() {
                if let Some((gx, gy)) = self.ed.hover {
                    let ch = self.ed.effective_paint_char(self.ed.erase);
                    if let Some((lx, ly)) = self.ed.last_cell {
                        self.ed.paint_line(&mut self.gs, lx, ly, gx, gy, ch);
                    } else {
                        self.ed.paint_cell(&mut self.gs, gx, gy, ch);
                    }
                    self.ed.last_cell = Some((gx, gy));
                }
            }
        } else {
            if self.gs.mode == GameMode::Settings {
                if let Some(idx) = self.dragging_slider {
                    if let Some(w) = self.ms.widgets.get(idx).cloned() {
                        if w.is_slider {
                            self.ms.focus = idx;
                            self.apply_slider_at(&w, mux);
                        }
                    }
                    return;
                }
            }
            for (i, w) in self.ms.widgets.iter().enumerate() {
                if w.rect.contains(mux, uy) {
                    if self.ms.focus != i {
                        self.ms.focus = i;
                        self.gs.push_sfx(SfxKind::UiMove);
                    }
                    break;
                }
            }
        }
    }

    pub fn on_mouse_button(&mut self, btn: u32, down: bool, ux: i32, uy: i32) {
        if !down {
            self.dragging_slider = None;
            if self.gs.mode == GameMode::Editor {
                if let Some((x0, y0)) = self.ed.drag_start.take() {
                    let mux = ux - self.menu_offset_x();
                    let (x1, y1) = self.ed.cell_from_point(mux, uy).or(self.ed.hover).unwrap_or(self.ed.cursor);
                    let ch = self.ed.effective_paint_char(self.ed.erase);
                    let hollow = self.ed.tool == EditorTool::Room;
                    self.ed.paint_rect(&mut self.gs, x0, y0, x1, y1, ch, hollow);
                } else {
                    self.ed.end_stroke(&mut self.gs);
                }
            }
            return;
        }

        self.gs.pad_on = false;
        let mux = ux - self.menu_offset_x();
        let dismiss_blocked =
            matches!(self.gs.mode, GameMode::Clear | GameMode::Dead) && self.gs.clear_wait > 0.0;

        if self.gs.mode == GameMode::Play {
            match btn {
                0 => crate::combat::attack(&mut self.gs, AttackKind::Claw),
                2 => crate::combat::attack(&mut self.gs, AttackKind::Bite),
                _ => {}
            }
        } else if self.gs.mode == GameMode::Press && btn == 0 {
            self.apply_menu_action(UiAction::PressStart);
        } else if self.gs.mode == GameMode::Editor {
            if self.ed.has_blocking_overlay() {
                if btn == 0 {
                    let hit = self
                        .ed
                        .hitboxes
                        .iter()
                        .find(|h| h.rect.contains(mux, uy))
                        .cloned();
                    if let Some(hb) = hit {
                        self.run_editor_action(hb.action, Some((mux, hb.rect)), false);
                    }
                }
            } else if let Some((gx, gy)) = self.ed.cell_from_point(mux, uy) {
                self.ed.focus = EditorFocus::Grid;
                self.ed.cursor = (gx, gy);
                self.ed.text_edit = EditorTextEdit::None;
                if btn == 1 {
                    self.ed.pick_at(gx, gy);
                    self.gs.push_sfx(SfxKind::UiMove);
                } else if self.ed.pick_mode != GridPickMode::None {
                    self.ed.handle_grid_pick(&mut self.gs, gx, gy);
                    self.gs.push_sfx(SfxKind::UiConfirm);
                } else if btn == 0 && self.ed.tool == EditorTool::Pick {
                    self.ed.pick_at(gx, gy);
                    self.gs.push_sfx(SfxKind::UiMove);
                } else if self.ed.tool == EditorTool::Fill {
                    let ch = self.ed.effective_paint_char(btn == 2);
                    self.ed.flood_fill(&mut self.gs, gx, gy, ch);
                    self.gs.push_sfx(SfxKind::UiConfirm);
                } else if matches!(self.ed.tool, EditorTool::Room | EditorTool::Rect) {
                    self.ed.drag_start = Some((gx, gy));
                    self.ed.drawing = true;
                    self.ed.erase = btn == 2;
                } else {
                    self.ed.push_undo(&self.gs);
                    self.ed.drawing = true;
                    self.ed.erase = btn == 2;
                    let ch = self.ed.effective_paint_char(self.ed.erase);
                    self.ed.paint_cell(&mut self.gs, gx, gy, ch);
                    self.ed.last_cell = Some((gx, gy));
                }
            } else if btn == 0 {
                let hit = self
                    .ed
                    .hitboxes
                    .iter()
                    .find(|h| h.rect.contains(mux, uy))
                    .cloned();
                if let Some(hb) = hit {
                    self.run_editor_action(hb.action, Some((mux, hb.rect)), false);
                }
            }
        } else if btn == 0 && !dismiss_blocked {
            if self.gs.mode == GameMode::Clear && !self.gs.clear_tally.done {
                self.gs.skip_clear_tally();
            } else {
                let hit = self
                    .ms
                    .widgets
                    .iter()
                    .enumerate()
                    .find(|(_, w)| w.rect.contains(mux, uy))
                    .map(|(i, w)| (i, w.clone()));
                if let Some((i, w)) = hit {
                    self.ms.focus = i;
                    if w.is_slider {
                        self.ms.rebinding = None;
                        self.dragging_slider = Some(i);
                        self.apply_slider_at(&w, mux);
                    } else {
                        if !matches!(w.action, UiAction::StartRebind(_)) {
                            self.ms.rebinding = None;
                        }
                        self.apply_menu_action(w.action);
                    }
                } else {
                    self.ms.rebinding = None;
                }
            }
        }
    }

    pub fn on_blur(&mut self) {
        self.held_keys.clear();
        self.touch_fwd = 0.0;
        self.touch_strafe = 0.0;
        self.pad_buttons_cur = 0;
        self.pad_buttons_prev = 0;
        self.pad_lx = 0.0;
        self.pad_ly = 0.0;
        self.pad_rx = 0.0;
        self.pad_ry = 0.0;
        self.pad_lt = 0.0;
        self.pad_rt = 0.0;
        self.lt_was = false;
        self.rt_was = false;
        self.ed_dir = 0;
        self.ed_repeat = 0.0;
        self.pad_menu_dir = 0;
        self.pad_menu_repeat = 0.0;
        self.dragging_slider = None;
        self.ed.end_stroke(&mut self.gs);
        if self.gs.mode == GameMode::Play {
            self.gs.mode = GameMode::Paused;
            self.ms.focus = 0;
        }
    }

    pub fn on_touch_move(&mut self, fwd: f32, strafe: f32) {
        self.gs.pad_on = false;
        self.touch_fwd = finite_clamp(fwd, -1.0, 1.0);
        self.touch_strafe = finite_clamp(strafe, -1.0, 1.0);
    }

    pub fn on_touch_look(&mut self, dx: f32, dy: f32) {
        if self.gs.mode == GameMode::Play {
            self.gs.pad_on = false;
            self.gs.input.look_dx += finite_clamp(dx, -150.0, 150.0);
            self.gs.input.look_dy += finite_clamp(dy, -150.0, 150.0);
        }
    }

    pub fn on_touch_action(&mut self, action: u32) {
        self.gs.pad_on = false;
        match action {
            0 => {
                if self.gs.mode == GameMode::Play {
                    crate::combat::attack(&mut self.gs, AttackKind::Claw);
                }
            }
            1 => {
                if self.gs.mode == GameMode::Play {
                    crate::combat::attack(&mut self.gs, AttackKind::Bite);
                }
            }
            2 => {
                if self.gs.mode == GameMode::Play {
                    crate::combat::do_roar(&mut self.gs);
                }
            }
            3 => {
                if self.gs.mode == GameMode::Play {
                    self.gs.mode = GameMode::Paused;
                    self.ms.focus = 0;
                    self.touch_fwd = 0.0;
                    self.touch_strafe = 0.0;
                } else if self.gs.mode == GameMode::Paused {
                    self.gs.mode = GameMode::Play;
                }
            }
            4 => {
                if self.gs.mode == GameMode::Play {
                    self.gs.toggle_view();
                }
            }
            _ => {}
        }
    }

    pub fn on_pointer_lock_lost(&mut self) {
        self.held_keys.clear();
        if self.gs.mode == GameMode::Play {
            self.gs.mode = GameMode::Paused;
            self.ms.focus = 0;
        }
    }

    pub fn import_editor_json(&mut self, raw: &str) {
        if let Err(err) = self.ed.import_from_str(&mut self.gs, raw) {
            self.ed.note = err.to_string();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_gamepad(
        &mut self,
        connected: bool,
        lx: f32,
        ly: f32,
        rx: f32,
        ry: f32,
        lt: f32,
        rt: f32,
        buttons: u32,
    ) {
        if !connected {
            if self.pad_connected && self.gs.pad_on && self.gs.mode == GameMode::Play {
                self.gs.mode = GameMode::Paused;
                self.ms.focus = 0;
                self.ed.end_stroke(&mut self.gs);
                self.gs.status_sub = Some("Your controller disconnected.".to_string());
            }
            self.pad_connected = false;
            self.gs.pad_connected = false;
            self.pad_buttons_prev = 0;
            self.pad_buttons_cur = 0;
            self.pad_lx = 0.0;
            self.pad_ly = 0.0;
            self.pad_rx = 0.0;
            self.pad_ry = 0.0;
            self.pad_lt = 0.0;
            self.pad_rt = 0.0;
            self.lt_was = false;
            self.rt_was = false;
            self.ed_dir = 0;
            self.pad_menu_dir = 0;
            return;
        }

        self.pad_connected = true;
        self.gs.pad_connected = true;
        self.pad_lx = finite_clamp(lx, -1.0, 1.0);
        self.pad_ly = finite_clamp(ly, -1.0, 1.0);
        self.pad_rx = finite_clamp(rx, -1.0, 1.0);
        self.pad_ry = finite_clamp(ry, -1.0, 1.0);
        self.pad_lt = finite_clamp(lt, 0.0, 1.0);
        self.pad_rt = finite_clamp(rt, 0.0, 1.0);
        self.pad_buttons_cur = buttons;

        let pressed = buttons & !self.pad_buttons_prev;
        let released = self.pad_buttons_prev & !buttons;
        self.pad_buttons_prev = buttons;

        let dismiss_blocked =
            matches!(self.gs.mode, GameMode::Clear | GameMode::Dead) && self.gs.clear_wait > 0.0;

        if pressed != 0 {
            self.gs.pad_on = true;
            self.gs.pad_seen = true;
            match self.gs.mode {
                GameMode::Press => self.apply_menu_action(UiAction::PressStart),
                GameMode::Play => {
                    if (pressed & (BTN_A | BTN_LB)) != 0 {
                        crate::combat::attack(&mut self.gs, AttackKind::Bite);
                    }
                    if (pressed & (BTN_X | BTN_RB)) != 0 {
                        crate::combat::attack(&mut self.gs, AttackKind::Claw);
                    }
                    if (pressed & BTN_Y) != 0 {
                        crate::combat::do_roar(&mut self.gs);
                    }
                    if (pressed & BTN_BACK) != 0 {
                        self.gs.toggle_music();
                    }
                    if (pressed & BTN_START) != 0 {
                        self.gs.mode = GameMode::Paused;
                        self.ms.focus = 0;
                    }
                    if (pressed & BTN_LS) != 0 {
                        self.gs.toggle_view();
                    }
                    if (pressed & BTN_RS) != 0 {
                        self.gs.input.pitch_center = true;
                    }
                }
                GameMode::Editor => {
                    if self.ed.modal != EditorModal::None {
                        if (pressed & (BTN_B | BTN_START)) != 0 {
                            self.gs.push_sfx(SfxKind::UiBack);
                            self.ed.close_modal();
                        }
                    } else if self.ed.confirm != EditorConfirm::None {
                        if (pressed & (BTN_LEFT | BTN_RIGHT)) != 0 {
                            self.ed.confirm_yes = !self.ed.confirm_yes;
                            self.gs.push_sfx(SfxKind::UiMove);
                        }
                        if (pressed & (BTN_A | BTN_START)) != 0 {
                            let act = match (self.ed.confirm_yes, self.ed.confirm) {
                                (true, EditorConfirm::Reset) => EditorAction::ConfirmReset,
                                (true, EditorConfirm::PlaytestWithErrors) => {
                                    EditorAction::ConfirmPlaytest
                                }
                                (true, EditorConfirm::ShrinkSize) => EditorAction::ConfirmResize,
                                _ => EditorAction::CancelConfirm,
                            };
                            self.gs.push_sfx(if matches!(act, EditorAction::CancelConfirm) {
                                SfxKind::UiBack
                            } else {
                                SfxKind::UiConfirm
                            });
                            self.ed.apply_action(&mut self.gs, act);
                        } else if (pressed & BTN_B) != 0 {
                            self.gs.push_sfx(SfxKind::UiBack);
                            self.ed
                                .apply_action(&mut self.gs, EditorAction::CancelConfirm);
                        }
                    } else {
                        if (pressed & BTN_B) != 0 {
                            if self.ed.focus == EditorFocus::Ui {
                                self.ed.focus = EditorFocus::Grid;
                                self.ed.text_edit = EditorTextEdit::None;
                                self.gs.push_sfx(SfxKind::UiMove);
                            } else {
                                self.gs.push_sfx(SfxKind::UiBack);
                                self.ed.close(&mut self.gs);
                            }
                        }
                        if (pressed & BTN_Y) != 0 {
                            self.ed.toggle_focus();
                            self.gs.push_sfx(SfxKind::UiMove);
                        }
                        if (pressed & BTN_LB) != 0 {
                            self.ed.cycle_brush(-1);
                            self.gs.push_sfx(SfxKind::UiMove);
                        }
                        if (pressed & BTN_RB) != 0 {
                            self.ed.cycle_brush(1);
                            self.gs.push_sfx(SfxKind::UiMove);
                        }
                        if (pressed & BTN_START) != 0 {
                            self.ed.apply_action(&mut self.gs, EditorAction::Playtest);
                        }
                        if (pressed & BTN_RS) != 0 {
                            self.ed.pick_under_cursor();
                        }
                        if (pressed & BTN_UP) != 0 {
                            self.step_editor_dir(1, false, false);
                        }
                        if (pressed & BTN_DOWN) != 0 {
                            self.step_editor_dir(2, false, false);
                        }
                        if (pressed & BTN_LEFT) != 0 {
                            self.step_editor_dir(3, false, false);
                        }
                        if (pressed & BTN_RIGHT) != 0 {
                            self.step_editor_dir(4, false, false);
                        }
                        if (pressed & BTN_A) != 0 {
                            if self.ed.focus == EditorFocus::Grid {
                                let (cx, cy) = self.ed.cursor;
                                let ch = self.ed.active_char;
                                self.ed.paint_cell(&mut self.gs, cx, cy, ch);
                                self.ed.end_stroke(&mut self.gs);
                            } else if let Some(hb) =
                                self.ed.hitboxes.get(self.ed.ui_focus).cloned()
                            {
                                self.run_editor_action(hb.action, None, true);
                            }
                        }
                        if (pressed & BTN_X) != 0 && self.ed.focus == EditorFocus::Grid {
                            let (cx, cy) = self.ed.cursor;
                            self.ed.paint_cell(&mut self.gs, cx, cy, '.');
                            self.ed.end_stroke(&mut self.gs);
                        }
                    }
                }
                _ => {
                    if (pressed & BTN_UP) != 0 {
                        self.menu_step_dir(1);
                    }
                    if (pressed & BTN_DOWN) != 0 {
                        self.menu_step_dir(2);
                    }
                    if (pressed & BTN_LEFT) != 0 {
                        self.menu_step_dir(3);
                    }
                    if (pressed & BTN_RIGHT) != 0 {
                        self.menu_step_dir(4);
                    }
                    if (pressed & (BTN_A | BTN_START)) != 0 && !dismiss_blocked {
                        if self.gs.mode == GameMode::Clear && !self.gs.clear_tally.done {
                            self.gs.skip_clear_tally();
                        } else if let Some(w) = self.ms.widgets.get(self.ms.focus).cloned() {
                            if !w.is_slider {
                                self.apply_menu_action(w.action);
                            }
                        }
                    }
                    if (pressed & BTN_B) != 0 {
                        if self.gs.mode == GameMode::Controls && self.ms.rebinding.is_some() {
                            self.ms.rebinding = None;
                        } else if matches!(
                            self.gs.mode,
                            GameMode::Settings | GameMode::Controls | GameMode::Credits
                        ) {
                            self.apply_menu_action(UiAction::Back);
                        } else if self.gs.mode == GameMode::Paused {
                            self.apply_menu_action(UiAction::Resume);
                        }
                    }
                    if (pressed & BTN_BACK) != 0 {
                        self.gs.toggle_music();
                    }
                }
            }
        }

        if self.gs.mode == GameMode::Editor && (released & (BTN_A | BTN_X)) != 0 {
            self.ed.end_stroke(&mut self.gs);
        }
    }

    pub fn tick(&mut self, raw_dt: f32) -> u32 {
        let dt = finite_clamp(raw_dt, 0.0, 0.05);
        self.ms.time += dt;
        self.gs.clear_wait = (self.gs.clear_wait - dt).max(0.0);

        // Update keyboard + touch input vector
        if self.gs.mode != GameMode::Play {
            self.touch_fwd = 0.0;
            self.touch_strafe = 0.0;
        }
        let kb_fwd = (if self.held_act(BindAction::MoveForward)
            || (!self.gs.set.keys.is_bound("Up") && self.held("Up"))
        {
            1.0
        } else {
            0.0
        }) - (if self.held_act(BindAction::MoveBack)
            || (!self.gs.set.keys.is_bound("Down") && self.held("Down"))
        {
            1.0
        } else {
            0.0
        });
        let kb_strafe = (if self.held_act(BindAction::StrafeRight) {
            1.0
        } else {
            0.0
        }) - (if self.held_act(BindAction::StrafeLeft) {
            1.0
        } else {
            0.0
        });
        self.gs.input.fwd = clamp(kb_fwd + self.touch_fwd, -1.0, 1.0);
        self.gs.input.strafe = clamp(kb_strafe + self.touch_strafe, -1.0, 1.0);
        self.gs.input.turn_key = (if self.held_act(BindAction::TurnRight)
            || (!self.gs.set.keys.is_bound("Right") && self.held("Right"))
        {
            1.0
        } else {
            0.0
        }) - (if self.held_act(BindAction::TurnLeft)
            || (!self.gs.set.keys.is_bound("Left") && self.held("Left"))
        {
            1.0
        } else {
            0.0
        });
        self.gs.input.pitch_key = (if self.held("PageUp")
            || (!self.gs.set.keys.is_bound("I") && self.held("I"))
        {
            1.0
        } else {
            0.0
        }) - (if self.held("PageDown")
            || (!self.gs.set.keys.is_bound("K") && self.held("K"))
        {
            1.0
        } else {
            0.0
        });

        // Update gamepad axes
        self.gs.input.pad_fwd = 0.0;
        self.gs.input.pad_strafe = 0.0;
        self.gs.input.pad_lx = 0.0;
        self.gs.input.pad_ly = 0.0;
        let mut stick_menu_dir: i8 = 0;
        if self.pad_connected {
            let (mx, my) = pad_stick(self.pad_lx, self.pad_ly, PAD_MOVE_DEAD);
            let (lx, ly) = pad_stick(self.pad_rx, self.pad_ry, PAD_LOOK_DEAD);
            let l_len = lx.hypot(ly);
            let b = self.pad_buttons_cur;
            let d_up = if (b & BTN_UP) != 0 { 1.0 } else { 0.0 };
            let d_dn = if (b & BTN_DOWN) != 0 { 1.0 } else { 0.0 };
            let d_lt = if (b & BTN_LEFT) != 0 { 1.0 } else { 0.0 };
            let d_rt = if (b & BTN_RIGHT) != 0 { 1.0 } else { 0.0 };
            self.gs.input.pad_fwd = -my + d_up - d_dn;
            self.gs.input.pad_strafe = mx + d_rt - d_lt;
            self.gs.input.pad_lx = lx * l_len;
            self.gs.input.pad_ly = ly * l_len;
            if mx.abs() > 0.4 || my.abs() > 0.4 || lx.abs() > 0.4 || ly.abs() > 0.4 {
                self.gs.pad_on = true;
                self.gs.pad_seen = true;
            }
            if self.pad_lx.abs().max(self.pad_ly.abs()) > 0.55 {
                stick_menu_dir = if self.pad_lx.abs() > self.pad_ly.abs() {
                    if self.pad_lx < 0.0 { 3 } else { 4 }
                } else if self.pad_ly < 0.0 {
                    1
                } else {
                    2
                };
            }
            let lt = self.pad_lt > 0.5;
            let rt = self.pad_rt > 0.5;
            if lt || rt {
                self.gs.pad_on = true;
                self.gs.pad_seen = true;
            }
            if self.gs.mode == GameMode::Play {
                if lt && !self.lt_was {
                    crate::combat::attack(&mut self.gs, AttackKind::Bite);
                }
                if rt && !self.rt_was {
                    crate::combat::attack(&mut self.gs, AttackKind::Claw);
                }
            } else if self.gs.mode == GameMode::Editor && self.ed.confirm == EditorConfirm::None {
                if lt && !self.lt_was {
                    self.ed.cycle_floor(&mut self.gs, -1);
                }
                if rt && !self.rt_was {
                    self.ed.cycle_floor(&mut self.gs, 1);
                }
            }
            self.lt_was = lt;
            self.rt_was = rt;
        } else {
            self.lt_was = false;
            self.rt_was = false;
        }

        // Editor & menu stick/d-pad repeat
        if self.gs.mode == GameMode::Editor && !self.ed.is_text_editing() {
            let b = if self.pad_connected {
                self.pad_buttons_cur
            } else {
                0
            };
            let paint_held = self.held("Space") || (b & BTN_A) != 0;
            let erase_held = self.held("Backspace")
                || self.held("Delete")
                || (b & BTN_X) != 0;
            let dpad_dir = if (b & BTN_UP) != 0 {
                1
            } else if (b & BTN_DOWN) != 0 {
                2
            } else if (b & BTN_LEFT) != 0 {
                3
            } else if (b & BTN_RIGHT) != 0 {
                4
            } else {
                0
            };
            let want_dir = if dpad_dir != 0 { dpad_dir } else { stick_menu_dir };
            if want_dir != self.ed_dir {
                self.ed_dir = want_dir;
                self.ed_repeat = if self.ed.focus == EditorFocus::Grid {
                    0.28
                } else {
                    0.35
                };
                if self.ed_dir != 0 && dpad_dir == 0 {
                    self.step_editor_dir(self.ed_dir, paint_held, erase_held);
                }
            } else if self.ed_dir != 0 {
                self.ed_repeat -= dt;
                if self.ed_repeat <= 0.0 {
                    self.ed_repeat = if self.ed.focus == EditorFocus::Grid {
                        0.07
                    } else {
                        0.12
                    };
                    self.step_editor_dir(self.ed_dir, paint_held, erase_held);
                }
            }
        } else {
            self.ed_dir = 0;
            self.ed_repeat = 0.0;
        }

        if !matches!(
            self.gs.mode,
            GameMode::Play | GameMode::Editor | GameMode::Press
        ) {
            if stick_menu_dir != self.pad_menu_dir {
                self.pad_menu_dir = stick_menu_dir;
                self.pad_menu_repeat = 0.40;
                if self.pad_menu_dir != 0 {
                    self.menu_step_dir(self.pad_menu_dir);
                }
            } else if self.pad_menu_dir != 0 {
                self.pad_menu_repeat -= dt;
                if self.pad_menu_repeat <= 0.0 {
                    self.pad_menu_repeat = 0.12;
                    self.menu_step_dir(self.pad_menu_dir);
                }
            }
        } else {
            self.pad_menu_dir = 0;
            self.pad_menu_repeat = 0.0;
        }

        if self.gs.mode != self.last_mode {
            self.frozen = false;
            self.last_mode = self.gs.mode;
        }

        if self.gs.mode == GameMode::Play {
            self.gs.update(dt);
            self.frozen = false;
        } else if self.gs.mode == GameMode::Clear {
            self.gs.tick_clear(dt);
        }

        // Sync audio and drain rumble (avoid accumulating pre-unlock voices before audio renders)
        self.audio.ed_listen_to(if self.gs.mode == GameMode::Editor {
            self.ed.listen_track
        } else {
            None
        });
        if self.audio_rendered || !cfg!(target_arch = "wasm32") {
            self.audio.sync_from_game(&mut self.gs, dt);
        } else {
            self.audio.music_enabled = self.gs.set.music;
            self.audio.sfx_enabled = self.gs.set.sfx;
            self.audio.sfx_vol = self.gs.set.sfx_vol;
            self.audio.music_vol = self.gs.set.music_vol;
        }

        let mut flags = self.pending_flags;
        self.pending_flags = 0;

        for ev in self.gs.audio_events.drain(..) {
            if let AudioEvent::Rumble {
                weak,
                strong,
                ms: dur,
            } = ev
            {
                if self.gs.pad_on && self.gs.set.rumble {
                    self.rumble_weak = weak;
                    self.rumble_strong = strong;
                    self.rumble_ms = dur;
                    flags |= FLAG_RUMBLE;
                }
            }
        }

        // Render frame
        let still =
            matches!(self.gs.mode, GameMode::Paused | GameMode::Clear | GameMode::Dead)
                && !self.frozen;
        if self.gs.mode == GameMode::Play || still {
            if let Some(ref w) = self.gs.world {
                let cam = camera(&self.gs.player, w, self.gs.roar_fx);
                render_world_sized(
                    w,
                    &self.gs.player,
                    &cam,
                    &self.art,
                    &mut self.world_buf,
                    &mut self.zbuf,
                    self.rw,
                );
                self.ui_cv.blit_world_2x_sized(&self.world_buf, self.rw);
                draw_hud(&mut self.ui_cv, &mut self.fonts, &self.art, &self.gs);
                if still {
                    self.frozen_bg.copy_from_slice(&self.ui_cv.buf);
                    self.frozen = true;
                }
            }
        }

        if self.gs.mode == GameMode::Editor {
            if self.ui_cv.w == UW {
                draw_editor(&mut self.ui_cv, &mut self.fonts, &self.gs, &mut self.ed);
            } else {
                self.ui_cv.clear(rgba(0x09, 0x14, 0x0f, 255));
                draw_editor(&mut self.menu_cv, &mut self.fonts, &self.gs, &mut self.ed);
                let ox = (self.ui_cv.w - UW) / 2;
                let uw = self.ui_cv.w;
                for y in 0..UH {
                    let s = &self.menu_cv.buf[y * UW..(y + 1) * UW];
                    let d = &mut self.ui_cv.buf[y * uw + ox..y * uw + ox + UW];
                    d.copy_from_slice(s);
                }
            }
        } else if self.gs.mode != GameMode::Play {
            if matches!(self.gs.mode, GameMode::Paused | GameMode::Clear | GameMode::Dead)
                && self.frozen
            {
                self.ui_cv.buf.copy_from_slice(&self.frozen_bg);
            } else if matches!(
                self.gs.mode,
                GameMode::Press
                    | GameMode::Title
                    | GameMode::Settings
                    | GameMode::Controls
                    | GameMode::Credits
                    | GameMode::ConfirmNew
                    | GameMode::FloorSelect
                    | GameMode::Victory
                    | GameMode::SharedPreview
            ) {
                self.title_bg.update(dt);
                self.title_bg
                    .render_sized(&self.art, &mut self.world_buf, &mut self.zbuf, self.rw);
                self.ui_cv.blit_world_2x_sized(&self.world_buf, self.rw);
            }
            if self.ui_cv.w == UW {
                draw_menu(&mut self.ui_cv, &mut self.fonts, &self.gs, &mut self.ms);
            } else {
                let ox = (self.ui_cv.w - UW) / 2;
                let uw = self.ui_cv.w;
                // Copy center strip into menu_cv before tinting wings so the center isn't double-tinted.
                for y in 0..UH {
                    let s = &self.ui_cv.buf[y * uw + ox..y * uw + ox + UW];
                    let d = &mut self.menu_cv.buf[y * UW..(y + 1) * UW];
                    d.copy_from_slice(s);
                }
                let wing_tint = match self.gs.mode {
                    GameMode::Press => rgba(10, 24, 18, 64),
                    GameMode::Title => rgba(10, 24, 18, 148),
                    GameMode::Settings | GameMode::Controls | GameMode::Credits => rgba(13, 31, 24, 210),
                    _ => rgba(10, 24, 18, 188),
                };
                for y in 0..UH {
                    let row = &mut self.ui_cv.buf[y * uw..(y + 1) * uw];
                    for px in &mut row[..ox] {
                        *px = blend_u32(*px, wing_tint, 1.0);
                    }
                    for px in &mut row[ox + UW..] {
                        *px = blend_u32(*px, wing_tint, 1.0);
                    }
                }
                draw_menu(&mut self.menu_cv, &mut self.fonts, &self.gs, &mut self.ms);
                for y in 0..UH {
                    let s = &self.menu_cv.buf[y * UW..(y + 1) * UW];
                    let d = &mut self.ui_cv.buf[y * uw + ox..y * uw + ox + UW];
                    d.copy_from_slice(s);
                }
            }
        }

        if take_settings_dirty() {
            if let Ok(json) = serde_json::to_string(&self.gs.set) {
                self.settings_json_buf = json;
                flags |= FLAG_SETTINGS_DIRTY;
            }
        }
        if take_levels_dirty() {
            self.levels_json_buf =
                custom_levels_to_json(&self.gs.levels, &self.gs.factory_levels)
                    .unwrap_or_default();
            flags |= FLAG_LEVELS_DIRTY;
        }
        if self.gs.mode == GameMode::Play {
            flags |= FLAG_WANT_LOCK;
        }
        if self.gs.mode == GameMode::Editor && self.ed.is_text_editing() {
            flags |= FLAG_TEXT_INPUT;
        }
        flags
    }

    pub fn render_audio(&mut self, frames: usize) -> &[f32] {
        self.audio_rendered = true;
        let len = frames.min(16384).saturating_mul(2);
        if self.audio_buf.len() != len {
            self.audio_buf.resize(len, 0.0);
        }
        self.audio.render_interleaved(&mut self.audio_buf);
        &self.audio_buf
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_api {
    use std::alloc::{alloc, dealloc, Layout};
    use std::cell::RefCell;
    use std::slice;

    use super::WebApp;

    const MAX_FFI_ALLOC: usize = 1024 * 1024;

    thread_local! {
        static APP: RefCell<Option<WebApp>> = const { RefCell::new(None) };
    }

    unsafe fn slice_to_str<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
        if len == 0 {
            return Some("");
        }
        if ptr.is_null() || len > MAX_FFI_ALLOC || (ptr as usize).checked_add(len).is_none() {
            return None;
        }
        let bytes = slice::from_raw_parts(ptr, len);
        std::str::from_utf8(bytes).ok()
    }

    #[no_mangle]
    pub extern "C" fn rex_alloc(len: usize) -> *mut u8 {
        if len == 0 || len > MAX_FFI_ALLOC {
            return std::ptr::null_mut();
        }
        let Ok(layout) = Layout::from_size_align(len, 1) else {
            return std::ptr::null_mut();
        };
        unsafe { alloc(layout) }
    }

    #[no_mangle]
    pub extern "C" fn rex_dealloc(ptr: *mut u8, len: usize) {
        if ptr.is_null() || len == 0 || len > MAX_FFI_ALLOC {
            return;
        }
        if let Ok(layout) = Layout::from_size_align(len, 1) {
            unsafe {
                dealloc(ptr, layout);
            }
        }
    }

    #[no_mangle]
    pub extern "C" fn rex_init() -> u32 {
        match WebApp::new() {
            Ok(app) => {
                APP.with(|cell| {
                    *cell.borrow_mut() = Some(app);
                });
                1
            }
            Err(_) => 0,
        }
    }

    #[no_mangle]
    pub extern "C" fn rex_frame_ptr() -> *const u8 {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.ui_cv.buf.as_ptr() as *const u8)
                .unwrap_or(std::ptr::null())
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_frame_len() -> usize {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.ui_cv.buf.len() * 4)
                .unwrap_or(0)
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_render_audio(frames: usize) -> usize {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.render_audio(frames).len()
            } else {
                0
            }
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_audio_ptr() -> *const f32 {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.audio_buf.as_ptr())
                .unwrap_or(std::ptr::null())
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_tick(dt: f32) -> u32 {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.tick(dt)
            } else {
                0
            }
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_wants_lock() -> u32 {
        APP.with(|cell| {
            if cell.borrow().as_ref().is_some_and(|a| a.wants_lock()) {
                1
            } else {
                0
            }
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_is_title_screen() -> u32 {
        APP.with(|cell| {
            if cell.borrow().as_ref().is_some_and(|a| {
                matches!(a.gs.mode, super::GameMode::Title | super::GameMode::Press)
            }) {
                1
            } else {
                0
            }
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_on_key(ptr: *const u8, len: usize, down: u32, shift: u32, repeat: u32) {
        let Some(name) = (unsafe { slice_to_str(ptr, len) }) else {
            return;
        };
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_key(name, down != 0, shift != 0, repeat != 0);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_on_text(ptr: *const u8, len: usize) {
        let Some(text) = (unsafe { slice_to_str(ptr, len) }) else {
            return;
        };
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_text(text);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_on_mouse_move(ux: i32, uy: i32, dx: f32, dy: f32, locked: u32) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_mouse_move(ux, uy, dx, dy, locked != 0);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_on_mouse_button(btn: u32, down: u32, ux: i32, uy: i32) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_mouse_button(btn, down != 0, ux, uy);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_on_blur() {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_blur();
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_on_touch_move(fwd: f32, strafe: f32) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_touch_move(fwd, strafe);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_on_touch_look(dx: f32, dy: f32) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_touch_look(dx, dy);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_on_touch_action(action: u32) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_touch_action(action);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_on_pointer_lock_lost() {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_pointer_lock_lost();
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_set_fullscreen(is_fs: u32) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.set_fullscreen_state(is_fs != 0);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_set_touch_mode(on: u32) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.set_touch_mode(on != 0);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_set_render_width(rw: usize) -> usize {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.set_render_width(rw)
            } else {
                crate::ui::UW
            }
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_frame_w() -> usize {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.ui_cv.w)
                .unwrap_or(crate::ui::UW)
        })
    }

    #[no_mangle]
    #[allow(clippy::too_many_arguments)]
    pub extern "C" fn rex_on_gamepad(
        connected: u32,
        lx: f32,
        ly: f32,
        rx: f32,
        ry: f32,
        lt: f32,
        rt: f32,
        buttons: u32,
    ) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.on_gamepad(connected != 0, lx, ly, rx, ry, lt, rt, buttons);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_load_settings(ptr: *const u8, len: usize) {
        let Some(raw) = (unsafe { slice_to_str(ptr, len) }) else {
            return;
        };
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.load_settings_json(raw);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_settings_ptr() -> *const u8 {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.settings_json_buf.as_ptr())
                .unwrap_or(std::ptr::null())
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_settings_len() -> usize {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.settings_json_buf.len())
                .unwrap_or(0)
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_load_custom_levels(ptr: *const u8, len: usize) {
        let Some(raw) = (unsafe { slice_to_str(ptr, len) }) else {
            return;
        };
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.load_custom_levels_json(raw);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_custom_levels_ptr() -> *const u8 {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.levels_json_buf.as_ptr())
                .unwrap_or(std::ptr::null())
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_custom_levels_len() -> usize {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.levels_json_buf.len())
                .unwrap_or(0)
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_export_ptr() -> *const u8 {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.export_json_buf.as_ptr())
                .unwrap_or(std::ptr::null())
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_export_len() -> usize {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.export_json_buf.len())
                .unwrap_or(0)
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_import_editor(ptr: *const u8, len: usize) {
        let Some(raw) = (unsafe { slice_to_str(ptr, len) }) else {
            return;
        };
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.import_editor_json(raw);
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_take_pending_flags() -> u32 {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                let immediate = super::FLAG_EXPORT_JSON
                    | super::FLAG_IMPORT_JSON
                    | super::FLAG_TOGGLE_FULLSCREEN
                    | super::FLAG_OPEN_URL;
                let out = app.pending_flags & immediate;
                app.pending_flags &= !immediate;
                out
            } else {
                0
            }
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_on_paste(ptr: *const u8, len: usize) {
        let Some(raw) = (unsafe { slice_to_str(ptr, len) }) else {
            return;
        };
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                if app.gs.mode == super::GameMode::Editor
                    && app.ed.modal == super::EditorModal::Import
                {
                    app.ed.set_import_text(raw);
                } else if app.gs.mode == super::GameMode::Editor && app.ed.is_text_editing() {
                    app.on_text(raw);
                }
            }
        });
    }

    #[no_mangle]
    pub extern "C" fn rex_load_shared_level(ptr: *const u8, len: usize) -> u32 {
        let Some(raw) = (unsafe { slice_to_str(ptr, len) }) else {
            return 0;
        };
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                if app.gs.load_shared_level(raw) { 1 } else { 0 }
            } else {
                0
            }
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_open_url_ptr() -> *const u8 {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.open_url_buf.as_ptr())
                .unwrap_or(std::ptr::null())
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_open_url_len() -> usize {
        APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|a| a.open_url_buf.len())
                .unwrap_or(0)
        })
    }

    #[no_mangle]
    pub extern "C" fn rex_rumble_weak() -> f32 {
        APP.with(|cell| cell.borrow().as_ref().map(|a| a.rumble_weak).unwrap_or(0.0))
    }

    #[no_mangle]
    pub extern "C" fn rex_rumble_strong() -> f32 {
        APP.with(|cell| cell.borrow().as_ref().map(|a| a.rumble_strong).unwrap_or(0.0))
    }

    #[no_mangle]
    pub extern "C" fn rex_rumble_ms() -> u32 {
        APP.with(|cell| cell.borrow().as_ref().map(|a| a.rumble_ms).unwrap_or(0))
    }

    #[no_mangle]
    pub extern "C" fn rex_hud_roars() -> i32 {
        APP.with(|cell| cell.borrow().as_ref().map(|a| a.hud_roars().0).unwrap_or(0))
    }

    #[no_mangle]
    pub extern "C" fn rex_hud_max_roars() -> i32 {
        APP.with(|cell| cell.borrow().as_ref().map(|a| a.hud_roars().1).unwrap_or(3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static DIRTY_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn webapp_boots_transitions_renders_and_outputs_audio() {
        let _guard = DIRTY_TEST_LOCK.lock().unwrap();
        let mut app = WebApp::new().expect("WebApp init");
        app.gs.persist_saves = false;
        assert_eq!(app.gs.mode, GameMode::Press);

        let _ = app.tick(1.0 / 60.0);
        assert!(app.ui_cv.buf.iter().any(|&px| px != 0 && px != 0xff00_0000));

        // Press -> Title
        app.on_key("Space", true, false, false);
        app.on_key("Space", false, false, false);
        assert_eq!(app.gs.mode, GameMode::Title);
        let _ = app.tick(1.0 / 60.0);

        // Title -> Play via Enter on focused first button ("Start stomping")
        app.on_key("Return", true, false, false);
        app.on_key("Return", false, false, false);
        assert_eq!(app.gs.mode, GameMode::Play);
        let flags = app.tick(1.0 / 60.0);
        assert_ne!(flags & FLAG_WANT_LOCK, 0);
        assert!(app.ui_cv.buf.iter().any(|&px| px != 0xff07_0f0b));

        let pcm = app.render_audio(1024);
        assert_eq!(pcm.len(), 2048);
        assert!(pcm.iter().all(|s| s.is_finite()));

        // Pointer lock loss pauses Play
        app.on_pointer_lock_lost();
        assert_eq!(app.gs.mode, GameMode::Paused);
    }

    #[test]
    fn webapp_settings_roundtrip_and_editor_export_import() {
        let _guard = DIRTY_TEST_LOCK.lock().unwrap();
        let mut app = WebApp::new().expect("WebApp init");
        app.gs.persist_saves = true;
        let _ = take_settings_dirty();

        app.load_settings_json(r#"{"musicVol":0.42,"invert":true}"#);
        assert!((app.gs.set.music_vol - 0.42).abs() < 1e-4);
        assert!(app.gs.set.invert);

        // Toggle music marks settings dirty
        app.gs.toggle_music();
        let flags = app.tick(1.0 / 60.0);
        assert_ne!(flags & FLAG_SETTINGS_DIRTY, 0);
        assert!(app.settings_json_buf.contains("\"music\":false"));

        // Editor export & import roundtrip
        app.ed.open(&mut app.gs, 0);
        app.gs.levels[0].name = "Test Web Floor".to_string();
        let json = app.ed.export_to_disk(&app.gs);
        assert!(json.contains("Test Web Floor"));
        app.gs.levels[0].name = "Other".to_string();
        app.import_editor_json(&json);
        assert_eq!(app.gs.levels[0].name, "Test Web Floor");
    }

    #[test]
    fn webapp_touch_controls_work_without_pointer_lock() {
        let _guard = DIRTY_TEST_LOCK.lock().unwrap();
        let mut app = WebApp::new().expect("WebApp init");
        app.gs.persist_saves = false;

        // Enter Play mode directly
        app.on_key("Space", true, false, false);
        app.on_key("Space", false, false, false);
        let _ = app.tick(1.0 / 60.0);
        app.on_key("Return", true, false, false);
        app.on_key("Return", false, false, false);
        assert_eq!(app.gs.mode, GameMode::Play);

        let x0 = app.gs.player.x;
        let y0 = app.gs.player.y;
        let ang0 = app.gs.player.ang;
        app.on_touch_move(1.0, 0.25);
        app.on_touch_look(40.0, -10.0);
        for _ in 0..10 {
            let _ = app.tick(1.0 / 60.0);
        }
        assert!(
            (app.gs.player.x - x0).hypot(app.gs.player.y - y0) > 0.05,
            "touch move should advance player"
        );
        assert!(
            (app.gs.player.ang - ang0).abs() > 0.01,
            "touch look should turn player without pointer lock"
        );

        // Claw, Bite, Roar, Toggle View
        app.on_touch_action(0);
        assert!(app.gs.player.atk.is_some());
        app.gs.player.atk = None;
        app.on_touch_action(1);
        assert!(app.gs.player.atk.is_some());
        let roars_before = app.gs.player.roars;
        assert_eq!(app.hud_roars(), (roars_before, app.gs.player.max_roars));
        app.on_touch_action(2);
        assert!(app.gs.player.roars <= roars_before);
        let behind_before = app.gs.set.behind;
        app.on_touch_action(4);
        assert_ne!(app.gs.set.behind, behind_before);

        // Pause & resume via touch action 3, verifying stick clears on pause
        app.on_touch_action(3);
        assert_eq!(app.gs.mode, GameMode::Paused);
        assert_eq!(app.touch_fwd, 0.0);
        assert_eq!(app.touch_strafe, 0.0);
        app.on_touch_action(3);
        assert_eq!(app.gs.mode, GameMode::Play);
    }

    #[test]
    fn webapp_ultrawide_renders_and_translates_menu_clicks() {
        let _guard = DIRTY_TEST_LOCK.lock().unwrap();
        let mut app = WebApp::new().expect("WebApp init");
        app.gs.persist_saves = false;
        let uw = app.set_render_width(640);
        assert_eq!(uw, 1280);
        assert_eq!(app.ui_cv.w, 1280);
        assert_eq!(app.ui_cv.h, UH);

        // Press screen fills full ultrawide width and accepts click anywhere
        let _ = app.tick(1.0 / 60.0);
        assert!(app.ui_cv.buf[270 * 1280 + 10] != 0xff00_0000);
        assert!(app.ui_cv.buf[270 * 1280 + 1270] != 0xff00_0000);
        app.on_mouse_button(0, true, 40, 100);
        app.on_mouse_button(0, false, 40, 100);
        assert_eq!(app.gs.mode, GameMode::Title);

        // Title click translates by menu_offset_x = 160 so clicking Start stomping enters Play
        let _ = app.tick(1.0 / 60.0);
        let first_rect = app.ms.widgets[0].rect;
        let click_x = first_rect.x + first_rect.w / 2 + 160;
        let click_y = first_rect.y + first_rect.h / 2;
        app.on_mouse_button(0, true, click_x, click_y);
        app.on_mouse_button(0, false, click_x, click_y);
        assert_eq!(app.gs.mode, GameMode::Play);
        let _ = app.tick(1.0 / 60.0);
        assert!(app.ui_cv.buf[400 * 1280 + 5] != 0xff07_0f0b);
        assert!(app.ui_cv.buf[400 * 1280 + 1275] != 0xff07_0f0b);
    }
}
