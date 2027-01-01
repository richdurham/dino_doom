use crate::audio::music::track_meta;
use crate::constants::{rgba, BEHIND_BACK_MAX, BEHIND_BACK_MIN, INK, SENS};
use crate::math::clamp;
use crate::storage::{BehindCamMode, BindAction, KeyBindings};
use crate::ui::{Canvas, FontCache, Rect, TextAlign, UH, UW};
use crate::world::{GameMode, GameState};

const EGG: u32 = rgba(0xff, 0xd2, 0x3f, 255);
const EGG_HI: u32 = rgba(0xff, 0xf1, 0xa8, 255);
const EGG_LO: u32 = rgba(0xc9, 0x7b, 0x16, 255);
const BONE: u32 = rgba(0xf7, 0xf0, 0xdd, 255);
const BONE_TRIM: u32 = rgba(0xc9, 0xbd, 0xa2, 210);
const LIME: u32 = rgba(0xa8, 0xdd, 0x6a, 255);
const MUTED: u32 = rgba(0xa9, 0xcb, 0xb4, 255);
const BODY: u32 = rgba(0xd8, 0xe8, 0xdc, 255);
const STONE_BG: u32 = rgba(0x10, 0x24, 0x1b, 232);
const STONE_HI: u32 = rgba(0x3b, 0x63, 0x4a, 230);
const STONE_LO: u32 = rgba(0x08, 0x14, 0x0e, 245);
const BTN_GHOST_BG: u32 = rgba(0x19, 0x36, 0x28, 240);
const BTN_GHOST_HI: u32 = rgba(0x2d, 0x59, 0x42, 240);
const BTN_GHOST_LO: u32 = rgba(0x0d, 0x1e, 0x16, 245);

#[derive(Debug, Clone)]
pub enum UiAction {
    PressStart,
    Continue,
    NewGame(bool),
    StartGame(bool),
    OpenEditor(usize),
    OpenSettings,
    OpenControls,
    ControlsTab(bool),
    StartRebind(BindAction),
    ResetBindings,
    OpenCredits,
    OpenUpdate,
    CheckUpdates,
    InstallUpdate,
    OpenReleasePage,
    Back,
    Resume,
    RestartFloor,
    ToggleMusic,
    ToggleBehind,
    SetBehindCamMode(BehindCamMode),
    ToggleInvert,
    ToggleRumble,
    ToggleFullscreen,
    ToggleCheckUpdates,
    AdjustLook(f32),
    AdjustStick(f32),
    AdjustBehindDist(f32),
    AdjustMusicVol(f32),
    AdjustSfxVol(f32),
    NextFloor,
    OpenFloorSelect,
    PlayFloorSelect(usize),
    OpenVictory,
    OpenSharedPreview,
    PlaySharedLevel,
    ImportSharedToEditor,
    ToTitle,
    BackToEditor,
    OpenUrl(&'static str),
    Quit,
}

#[derive(Debug, Clone)]
pub struct UiWidget {
    pub rect: Rect,
    pub action: UiAction,
    pub is_slider: bool,
}

/// Move menu focus visually to the nearest widget in the given direction:
/// `1` = Up, `2` = Down, `3` = Left, `4` = Right.
pub fn spatial_menu_move(widgets: &[UiWidget], focus: usize, dir: i8) -> usize {
    if widgets.is_empty() || focus >= widgets.len() {
        return 0;
    }
    let a = widgets[focus].rect;
    let ax = a.x as f32 + a.w as f32 * 0.5;
    let ay = a.y as f32 + a.h as f32 * 0.5;
    let side = dir == 3 || dir == 4;
    let sign = if dir == 1 || dir == 3 { -1.0 } else { 1.0 };

    let mut best: Option<usize> = None;
    let mut best_score = f32::INFINITY;
    for (i, w) in widgets.iter().enumerate() {
        if i == focus {
            continue;
        }
        let b = w.rect;
        let bx = b.x as f32 + b.w as f32 * 0.5;
        let by = b.y as f32 + b.h as f32 * 0.5;
        let dx = bx - ax;
        let dy = by - ay;
        let along = if side { dx * sign } else { dy * sign };
        let off = if side { dy.abs() } else { dx.abs() };
        if along < 6.0 || (side && off > (a.h.max(b.h) as f32) * 0.6) {
            continue;
        }
        let score = along * 3.0 + off;
        if score < best_score {
            best_score = score;
            best = Some(i);
        }
    }
    best.unwrap_or(focus)
}

pub struct MenuState {
    pub back_stack: Vec<GameMode>,
    pub focus: usize,
    pub widgets: Vec<UiWidget>,
    pub time: f32,
    pub pending_easy: bool,
    pub controls_pad_tab: bool,
    pub rebinding: Option<BindAction>,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            back_stack: Vec::new(),
            focus: 0,
            widgets: Vec::new(),
            time: 0.0,
            pending_easy: false,
            controls_pad_tab: false,
            rebinding: None,
        }
    }
}

fn draw_button(
    c: &mut Canvas,
    fonts: &mut FontCache,
    rect: Rect,
    label: &str,
    ghost: bool,
    small: bool,
    focused: bool,
    time: f32,
) {
    let r = if focused {
        Rect::new(rect.x, rect.y - 1, rect.w, rect.h)
    } else {
        rect
    };
    // Hard 16-bit drop lip underneath button
    c.fill_rect(r.x + 2, r.y + r.h, r.w - 4, 3, INK);
    if ghost {
        c.fill_pixel_bevel_rect(r.x, r.y, r.w, r.h, BTN_GHOST_BG, BTN_GHOST_HI, BTN_GHOST_LO, BONE_TRIM);
    } else {
        c.fill_pixel_bevel_rect(r.x, r.y, r.w, r.h, EGG, EGG_HI, EGG_LO, INK);
    }
    if focused {
        c.draw_focus_brackets(r, LIME, time);
    }
    let fpx = if small { 16 } else { 20 };
    let lx = r.x as f32 + r.w as f32 * 0.5;
    let ly = r.y as f32 + r.h as f32 * 0.5 - 1.0;
    if ghost {
        c.draw_text(fonts, label, lx, ly + 2.0, fpx, INK, TextAlign::Center, 0.9);
        c.draw_text(fonts, label, lx, ly, fpx, BONE, TextAlign::Center, 1.0);
    } else {
        c.draw_text(fonts, label, lx, ly, fpx, INK, TextAlign::Center, 1.0);
    }
}

fn draw_nav_footer(c: &mut Canvas, fonts: &mut FontCache, gs: &GameState, extra: Option<&str>) {
    if gs.touch_on {
        return;
    }
    let text = if let Some(e) = extra {
        e.to_string()
    } else if gs.pad_on {
        "D-Pad / L-Stick Move  •  A Select  •  B Back".to_string()
    } else {
        "Arrows / WASD Move  •  Enter Select  •  Esc Back".to_string()
    };
    let pw = fonts.measure(&text, 13).ceil() as i32 + 28;
    let px = (UW as i32 - pw) / 2;
    c.fill_rect(px, 507, pw, 22, rgba(10, 22, 17, 175));
    c.stroke_rect(px, 507, pw, 22, 1, rgba(216, 204, 176, 80));
    c.draw_text(fonts, &text, 480.0, 518.0, 13, MUTED, TextAlign::Center, 1.0);
}

fn draw_title_claws(c: &mut Canvas, fonts: &mut FontCache, title: &str, sub: &str, ty: f32) {
    let tw = fonts.measure(title, 62).max(260.0);
    let x0 = (480.0 - tw * 0.5 - 30.0) as i32;
    let y0 = (ty - 24.0) as i32;
    let span = (tw as i32 + 56).max(280);
    for k in 0..3 {
        let oy = y0 + k * 14;
        for step in 0..(span / 8) {
            let sx = x0 + k * 12 + step * 8;
            let sy = oy + (step * 2) / 5;
            c.fill_rect(sx, sy, 8, 4, rgba(0xf7, 0xf0, 0xdd, 46));
        }
    }
    c.draw_text_arcade(
        fonts,
        title,
        480.0,
        ty,
        62,
        rgba(0xff, 0xf5, 0xb8, 255),
        rgba(0xff, 0xd2, 0x3f, 255),
        rgba(0xe8, 0x8c, 0x1e, 255),
        INK,
        TextAlign::Center,
        1.0,
    );
    if !sub.is_empty() {
        c.draw_text_outlined(fonts, sub, 480.0, ty + 48.0, 18, MUTED, INK, 2, TextAlign::Center, 1.0);
    }
}

fn draw_slider_row(
    c: &mut Canvas,
    fonts: &mut FontCache,
    y: i32,
    label: &str,
    value_text: &str,
    t: f32,
    focused: bool,
    time: f32,
) -> Rect {
    let rx = 186;
    let track = Rect::new(426, y + 6, 236, 12);
    let row_rect = Rect::new(178, y - 1, 604, 26);
    if focused {
        c.fill_rect(row_rect.x, row_rect.y, row_rect.w, row_rect.h, rgba(168, 221, 106, 26));
        c.draw_focus_brackets(row_rect, LIME, time);
    }
    c.draw_text(fonts, label, rx as f32, y as f32 + 12.0, 15, BONE, TextAlign::Left, 1.0);
    c.fill_pixel_bevel_rect(
        track.x,
        track.y,
        track.w,
        track.h,
        rgba(8, 18, 13, 240),
        rgba(20, 42, 31, 220),
        rgba(4, 10, 7, 255),
        rgba(120, 140, 126, 170),
    );
    let fill_max = track.w - 4;
    let fw = (fill_max as f32 * clamp(t, 0.0, 1.0)) as i32;
    if fw > 0 {
        c.fill_rect(track.x + 2, track.y + 2, fw, 2, EGG_HI);
        c.fill_rect(track.x + 2, track.y + 4, fw, track.h - 8, EGG);
        c.fill_rect(track.x + 2, track.y + track.h - 4, fw, 2, EGG_LO);
    }
    let kx = (track.x + 2 + (fill_max as f32 * clamp(t, 0.0, 1.0)) as i32).clamp(track.x + 4, track.x + track.w - 4);
    c.fill_pixel_bevel_rect(kx - 7, track.y - 3, 14, 18, BONE, rgba(255, 255, 255, 255), EGG, INK);
    c.draw_text(
        fonts,
        value_text,
        774.0,
        y as f32 + 12.0,
        15,
        EGG,
        TextAlign::Right,
        1.0,
    );
    Rect::new(track.x - 10, y - 1, track.w + 20, 26)
}

fn draw_range_slider_row(
    c: &mut Canvas,
    fonts: &mut FontCache,
    y: i32,
    label: &str,
    left_label: &str,
    right_label: &str,
    t: f32,
    active: bool,
    focused: bool,
    time: f32,
) -> Rect {
    let rx = 186;
    let track = Rect::new(426, y + 6, 236, 12);
    let row_rect = Rect::new(178, y - 1, 604, 26);
    if active && focused {
        c.fill_rect(row_rect.x, row_rect.y, row_rect.w, row_rect.h, rgba(168, 221, 106, 26));
        c.draw_focus_brackets(row_rect, LIME, time);
    }
    let label_col = if active { BONE } else { rgba(140, 158, 148, 120) };
    let end_col = if active { MUTED } else { rgba(140, 158, 148, 100) };
    c.draw_text(fonts, label, rx as f32, y as f32 + 12.0, 14, label_col, TextAlign::Left, 1.0);
    c.draw_text(fonts, left_label, 418.0, y as f32 + 12.0, 13, end_col, TextAlign::Right, 1.0);
    c.fill_pixel_bevel_rect(
        track.x,
        track.y,
        track.w,
        track.h,
        if active { rgba(8, 18, 13, 240) } else { rgba(8, 18, 13, 130) },
        if active { rgba(20, 42, 31, 220) } else { rgba(20, 42, 31, 110) },
        if active { rgba(4, 10, 7, 255) } else { rgba(4, 10, 7, 130) },
        if active { rgba(120, 140, 126, 170) } else { rgba(90, 108, 98, 90) },
    );
    let fill_max = track.w - 4;
    let tc = clamp(t, 0.0, 1.0);
    let fw = (fill_max as f32 * tc) as i32;
    if fw > 0 {
        if active {
            c.fill_rect(track.x + 2, track.y + 2, fw, 2, EGG_HI);
            c.fill_rect(track.x + 2, track.y + 4, fw, track.h - 8, EGG);
            c.fill_rect(track.x + 2, track.y + track.h - 4, fw, 2, EGG_LO);
        } else {
            c.fill_rect(track.x + 2, track.y + 3, fw, track.h - 6, rgba(120, 132, 110, 110));
        }
    }
    let kx = (track.x + 2 + (fill_max as f32 * tc) as i32).clamp(track.x + 4, track.x + track.w - 4);
    if active {
        c.fill_pixel_bevel_rect(kx - 7, track.y - 3, 14, 18, BONE, rgba(255, 255, 255, 255), EGG, INK);
    } else {
        c.fill_pixel_bevel_rect(
            kx - 7,
            track.y - 3,
            14,
            18,
            rgba(110, 122, 116, 160),
            rgba(136, 148, 142, 150),
            rgba(74, 84, 80, 160),
            rgba(32, 20, 15, 140),
        );
    }
    c.draw_text(fonts, right_label, 672.0, y as f32 + 12.0, 13, end_col, TextAlign::Left, 1.0);
    Rect::new(track.x - 10, y - 1, track.w + 20, 26)
}

fn draw_toggle_row(
    c: &mut Canvas,
    fonts: &mut FontCache,
    y: i32,
    label: &str,
    on: bool,
    focused: bool,
    time: f32,
) -> Rect {
    let rx = 186;
    let row_rect = Rect::new(178, y - 1, 604, 26);
    if focused {
        c.fill_rect(row_rect.x, row_rect.y, row_rect.w, row_rect.h, rgba(168, 221, 106, 26));
        c.draw_focus_brackets(row_rect, LIME, time);
    }
    c.draw_text(fonts, label, rx as f32, y as f32 + 12.0, 15, BONE, TextAlign::Left, 1.0);
    let sx = 426;
    let sy = y + 1;
    let sw = 88;
    let sh = 22;
    if on {
        c.fill_pixel_bevel_rect(sx, sy, sw, sh, EGG, EGG_HI, EGG_LO, INK);
        c.draw_text(fonts, "ON", (sx + sw / 2) as f32, (sy + sh / 2) as f32, 14, INK, TextAlign::Center, 1.0);
    } else {
        c.fill_pixel_bevel_rect(sx, sy, sw, sh, BTN_GHOST_BG, BTN_GHOST_HI, BTN_GHOST_LO, rgba(120, 140, 126, 170));
        c.draw_text(fonts, "OFF", (sx + sw / 2) as f32, (sy + sh / 2) as f32, 14, MUTED, TextAlign::Center, 1.0);
    }
    Rect::new(180, y - 1, 600, 26)
}

#[allow(clippy::too_many_arguments)]
fn draw_compact_toggle_cell(
    c: &mut Canvas,
    fonts: &mut FontCache,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    on: bool,
    active: bool,
    focused: bool,
    time: f32,
) -> Rect {
    let row_rect = Rect::new(x, y - 1, w, 26);
    if active && focused {
        c.fill_rect(row_rect.x, row_rect.y, row_rect.w, row_rect.h, rgba(168, 221, 106, 26));
        c.draw_focus_brackets(row_rect, LIME, time);
    }
    let label_col = if active { BONE } else { rgba(140, 158, 148, 120) };
    c.draw_text(fonts, label, (x + 10) as f32, y as f32 + 12.0, 14, label_col, TextAlign::Left, 1.0);
    let sw = 56;
    let sh = 22;
    let sx = x + w - 62;
    let sy = y + 1;
    if !active {
        c.fill_pixel_bevel_rect(
            sx,
            sy,
            sw,
            sh,
            rgba(18, 34, 27, 130),
            rgba(28, 48, 38, 110),
            rgba(10, 20, 15, 130),
            rgba(90, 108, 98, 90),
        );
        c.draw_text(
            fonts,
            if on { "ON" } else { "OFF" },
            (sx + sw / 2) as f32,
            (sy + sh / 2) as f32,
            13,
            rgba(140, 158, 148, 100),
            TextAlign::Center,
            1.0,
        );
    } else if on {
        c.fill_pixel_bevel_rect(sx, sy, sw, sh, EGG, EGG_HI, EGG_LO, INK);
        c.draw_text(fonts, "ON", (sx + sw / 2) as f32, (sy + sh / 2) as f32, 13, INK, TextAlign::Center, 1.0);
    } else {
        c.fill_pixel_bevel_rect(sx, sy, sw, sh, BTN_GHOST_BG, BTN_GHOST_HI, BTN_GHOST_LO, rgba(120, 140, 126, 170));
        c.draw_text(fonts, "OFF", (sx + sw / 2) as f32, (sy + sh / 2) as f32, 13, MUTED, TextAlign::Center, 1.0);
    }
    row_rect
}

fn layout_button_row(
    c: &mut Canvas,
    fonts: &mut FontCache,
    ms: &mut MenuState,
    y: i32,
    items: &[(&str, bool, bool, UiAction)],
) {
    let gap = 14i32;
    let mut widths_arr = [0i32; 8];
    let mut total_w = gap * (items.len().saturating_sub(1) as i32);
    for (i, (label, _, small, _)) in items.iter().enumerate() {
        let fpx = if *small { 16 } else { 20 };
        let tw = fonts.measure(label, fpx) as i32;
        let w = (tw + if *small { 34 } else { 48 }).max(if *small { 104 } else { 150 });
        if i < widths_arr.len() {
            widths_arr[i] = w;
        }
        total_w += w;
    }
    let mut x = (UW as i32 - total_w) / 2;
    let time = ms.time;
    for (i, (label, ghost, small, action)) in items.iter().enumerate() {
        let h = if *small { 38 } else { 46 };
        let w = if i < widths_arr.len() { widths_arr[i] } else { 120 };
        let rect = Rect::new(x, y, w, h);
        let idx = ms.widgets.len();
        draw_button(c, fonts, rect, label, *ghost, *small, ms.focus == idx, time);
        ms.widgets.push(UiWidget {
            rect,
            action: action.clone(),
            is_slider: false,
        });
        x += w + gap;
    }
}

pub fn draw_menu(c: &mut Canvas, fonts: &mut FontCache, gs: &GameState, ms: &mut MenuState) {
    ms.widgets.clear();
    match gs.mode {
        GameMode::Press => {
            c.fill_rect(0, 0, UW as i32, UH as i32, rgba(10, 24, 18, 56));
            c.fill_gradient_v(0, 0, UW as i32, 120, rgba(10, 22, 17, 118), rgba(10, 22, 17, 0));
            c.fill_gradient_v(0, 390, UW as i32, 150, rgba(10, 22, 17, 0), rgba(10, 22, 17, 150));
        }
        GameMode::Title => {
            c.fill_rect(0, 0, UW as i32, UH as i32, rgba(10, 24, 18, 84));
            c.fill_gradient_v(0, 0, UW as i32, 150, rgba(10, 22, 17, 130), rgba(10, 22, 17, 0));
            c.fill_gradient_v(0, 300, UW as i32, 240, rgba(10, 22, 17, 0), rgba(10, 22, 17, 185));
        }
        GameMode::Paused
        | GameMode::Clear
        | GameMode::Dead
        | GameMode::Victory
        | GameMode::FloorSelect
        | GameMode::SharedPreview => {
            c.fill_rect(0, 0, UW as i32, UH as i32, rgba(10, 24, 18, 200));
        }
        _ => {
            c.fill_rect(0, 0, UW as i32, UH as i32, rgba(10, 24, 18, 176));
        }
    }

    match gs.mode {
        GameMode::Press => {
            c.draw_logo(fonts, 480.0, 186.0, ms.time);
            let pulse = 0.68 + 0.32 * (ms.time * 3.7).sin().abs();
            let rect = Rect::new(296, 444, 368, 48);
            c.fill_pixel_panel(rect.x, rect.y, rect.w, rect.h, rgba(13, 31, 24, 218), STONE_HI, STONE_LO, BONE_TRIM);
            c.draw_text(
                fonts,
                "Click or press any button",
                480.0,
                468.0,
                20,
                BONE,
                TextAlign::Center,
                pulse,
            );
            ms.widgets.push(UiWidget {
                rect: Rect::new(0, 0, UW as i32, UH as i32),
                action: UiAction::PressStart,
                is_slider: false,
            });
        }
        GameMode::Title => {
            draw_title_claws(
                c,
                fonts,
                "Rex Rumble",
                "Seven floors of trouble. One very short pair of arms.",
                96.0,
            );

            let update_avail = if cfg!(not(target_arch = "wasm32")) {
                match gs.update_status {
                    crate::updater::UpdateStatus::Available(ref info) => Some(info.tag.clone()),
                    _ => None,
                }
            } else {
                None
            };
            let s_ranks = gs.s_rank_count();
            let has_any_rank = gs.set.floor_best.iter().any(|b| !b.rank.is_empty());
            if let Some(tag) = update_avail {
                let upd_lbl = format!("Update {tag} available!");
                let uw = (fonts.measure(&upd_lbl, 16).ceil() as i32 + 36).max(220);
                if gs.set.best > 0 {
                    let best_txt = format!("BEST: {}", gs.set.best);
                    let bw = fonts.measure(&best_txt, 16).ceil() as i32 + 28;
                    let total = bw + 12 + uw;
                    let bx = (UW as i32 - total) / 2;
                    c.fill_pixel_bevel_rect(bx, 254, bw, 30, rgba(16, 36, 27, 224), STONE_HI, STONE_LO, BONE_TRIM);
                    c.draw_text(fonts, &best_txt, (bx + bw / 2) as f32, 269.0, 16, EGG, TextAlign::Center, 1.0);
                    let ur = Rect::new(bx + bw + 12, 250, uw, 36);
                    let idx = ms.widgets.len();
                    draw_button(c, fonts, ur, &upd_lbl, false, true, ms.focus == idx, ms.time);
                    ms.widgets.push(UiWidget { rect: ur, action: UiAction::OpenUpdate, is_slider: false });
                } else {
                    let ur = Rect::new((UW as i32 - uw) / 2, 250, uw, 36);
                    let idx = ms.widgets.len();
                    draw_button(c, fonts, ur, &upd_lbl, false, true, ms.focus == idx, ms.time);
                    ms.widgets.push(UiWidget { rect: ur, action: UiAction::OpenUpdate, is_slider: false });
                }
            } else if gs.set.best > 0 || has_any_rank {
                let mut pills: Vec<(String, u32, u32)> = Vec::new();
                if gs.set.best > 0 {
                    pills.push((format!("BEST SCORE: {}", gs.set.best), EGG, EGG));
                }
                if has_any_rank {
                    let s_col = if s_ranks >= gs.levels.len() { EGG } else { LIME };
                    pills.push((format!("S-RANKS: {}/{}", s_ranks, gs.levels.len()), s_col, s_col));
                }
                let widths: Vec<i32> = pills
                    .iter()
                    .map(|(t, _, _)| fonts.measure(t, 16).ceil() as i32 + 30)
                    .collect();
                let gap = 12i32;
                let total_w: i32 = widths.iter().sum::<i32>() + gap * (widths.len() as i32 - 1);
                let mut px = (UW as i32 - total_w) / 2;
                for ((txt, fg, border), bw) in pills.iter().zip(widths.iter()) {
                    c.fill_pixel_bevel_rect(px, 254, *bw, 30, rgba(16, 36, 27, 224), STONE_HI, STONE_LO, *border);
                    c.draw_text(fonts, txt, (px + bw / 2) as f32, 269.0, 16, *fg, TextAlign::Center, 1.0);
                    px += bw + gap;
                }
            }

            // One crisp, platform- and binding-aware control line (full reference lives in Controls)
            let one_line = if gs.touch_on {
                "Left thumb: Move  •  Right drag: Look  •  Buttons: Claw / Bite / Roar".to_string()
            } else if gs.pad_on {
                "L-Stick Move  •  R-Stick Look  •  RT/X Claw  •  LT/A Bite  •  Y Roar".to_string()
            } else {
                let k = &gs.set.keys;
                format!(
                    "{}/{}/{}/{} Move  •  Mouse Look  •  LMB/{} Claw  •  RMB/{} Bite  •  {} Roar",
                    KeyBindings::display_key(&k.move_forward),
                    KeyBindings::display_key(&k.strafe_left),
                    KeyBindings::display_key(&k.move_back),
                    KeyBindings::display_key(&k.strafe_right),
                    KeyBindings::display_key(&k.claw),
                    KeyBindings::display_key(&k.bite),
                    KeyBindings::display_key(&k.roar),
                )
            };
            let line_sz = if fonts.measure(&one_line, 15) <= 850.0 { 15 } else { 13 };
            let lw = (fonts.measure(&one_line, line_sz).ceil() as i32 + 32).min(912);
            let lx = (UW as i32 - lw) / 2;
            c.fill_pixel_panel(lx, 300, lw, 30, rgba(12, 26, 20, 210), STONE_HI, STONE_LO, rgba(180, 170, 145, 130));
            c.draw_text(fonts, &one_line, 480.0, 315.0, line_sz, BODY, TextAlign::Center, 1.0);

            let mut row1 = Vec::new();
            if gs.set.run.is_some() {
                row1.push(("Continue", false, false, UiAction::Continue));
                row1.push(("New game", true, false, UiAction::NewGame(false)));
                row1.push(("Easier", true, false, UiAction::NewGame(true)));
                row1.push(("Floor Select", true, false, UiAction::OpenFloorSelect));
            } else {
                row1.push(("Start stomping", false, false, UiAction::NewGame(false)));
                row1.push(("Easier mode", true, false, UiAction::NewGame(true)));
                row1.push(("Floor Select", true, false, UiAction::OpenFloorSelect));
            }
            if gs.shared_level.is_some() {
                row1.push(("Shared Floor", false, false, UiAction::OpenSharedPreview));
            }
            layout_button_row(c, fonts, ms, 352, &row1);
            if let Some(ref run) = gs.set.run {
                if let Some(l) = gs.levels.get(run.floor) {
                    c.draw_text_outlined(
                        fonts,
                        &format!("Saved at {} ({} pts)", l.name, run.score),
                        480.0,
                        412.0,
                        14,
                        MUTED,
                        INK,
                        1,
                        TextAlign::Center,
                        1.0,
                    );
                }
            }
            let secondary: &[(&str, bool, bool, UiAction)] = if cfg!(target_arch = "wasm32") {
                &[
                    ("Level Editor", true, true, UiAction::OpenEditor(0)),
                    ("Controls", true, true, UiAction::OpenControls),
                    ("Settings", true, true, UiAction::OpenSettings),
                    ("Credits", true, true, UiAction::OpenCredits),
                ]
            } else {
                &[
                    ("Level Editor", true, true, UiAction::OpenEditor(0)),
                    ("Controls", true, true, UiAction::OpenControls),
                    ("Settings", true, true, UiAction::OpenSettings),
                    ("Credits", true, true, UiAction::OpenCredits),
                    ("Quit", true, true, UiAction::Quit),
                ]
            };
            layout_button_row(c, fonts, ms, 434, secondary);
            #[cfg(not(target_arch = "wasm32"))]
            c.draw_text_outlined(
                fonts,
                &format!("v{}", crate::updater::current_version()),
                944.0,
                520.0,
                13,
                MUTED,
                INK,
                1,
                TextAlign::Right,
                0.9,
            );
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::ConfirmNew => {
            c.fill_pixel_panel(140, 146, 680, 224, STONE_BG, STONE_HI, STONE_LO, EGG);
            let sub = if let Some(ref run) = gs.set.run {
                format!(
                    "Saved at {} ({} pts). A new game replaces it.",
                    gs.levels.get(run.floor).map(|l| l.name.as_str()).unwrap_or("a floor"),
                    run.score
                )
            } else {
                String::new()
            };
            draw_title_claws(c, fonts, "Start over?", &sub, 200.0);
            layout_button_row(
                c,
                fonts,
                ms,
                292,
                &[
                    ("Keep my run", false, false, UiAction::ToTitle),
                    ("Start a new game", true, false, UiAction::StartGame(ms.pending_easy)),
                ],
            );
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::Paused => {
            let sub = gs.status_sub.as_deref().unwrap_or("Catch your breath.");
            c.fill_pixel_panel(120, 158, 720, 304, STONE_BG, STONE_HI, STONE_LO, BONE_TRIM);
            draw_title_claws(c, fonts, "Paused", sub, 80.0);
            if let Some(ref w) = gs.world {
                let floor_prefix = if gs.playing_shared {
                    w.def.name.clone()
                } else {
                    format!("Floor {}: {}", gs.cur_level + 1, w.def.name)
                };
                let summary = format!(
                    "{floor_prefix}   •   Eggs {}/{}   •   Dinos {}/{}",
                    w.eggs, w.eggs_total, w.scared, w.dinos_total
                );
                let sum_sz = if fonts.measure(&summary, 16) <= 660.0 { 16 } else { 15 };
                c.draw_text(fonts, &summary, 480.0, 184.0, sum_sz, BODY, TextAlign::Center, 1.0);

                let (goal_txt, goal_ready) = w.objective_text(gs.player.keys);
                let goal_col = if goal_ready { LIME } else { EGG };
                let goal_sz = if fonts.measure(&goal_txt, 17) <= 660.0 { 17 } else { 15 };
                c.draw_text(fonts, &goal_txt, 480.0, 214.0, goal_sz, goal_col, TextAlign::Center, 1.0);

                if let Some(tm) = track_meta(&w.def.music) {
                    c.draw_text(
                        fonts,
                        &format!("Music: {}", tm.name),
                        480.0,
                        242.0,
                        15,
                        BODY,
                        TextAlign::Center,
                        1.0,
                    );
                }
                if gs.ed_edited_running {
                    c.draw_text(
                        fonts,
                        "Floor edited — restart to play changes.",
                        480.0,
                        266.0,
                        14,
                        EGG,
                        TextAlign::Center,
                        1.0,
                    );
                }
            }
            let ctrl_hint = if gs.touch_on {
                "Left thumb: Move  •  Right drag: Look  •  Buttons: Claw / Bite / Roar".to_string()
            } else if gs.pad_on {
                "RT/X Claw  •  LT/A Bite  •  Y Roar  •  L3 View  •  Back Music".to_string()
            } else {
                let k = &gs.set.keys;
                format!(
                    "LMB/{} Claw  •  RMB/{} Bite  •  {} Roar  •  {} View  •  {} Music",
                    KeyBindings::display_key(&k.claw),
                    KeyBindings::display_key(&k.bite),
                    KeyBindings::display_key(&k.roar),
                    KeyBindings::display_key(&k.toggle_view),
                    KeyBindings::display_key(&k.toggle_music),
                )
            };
            let hint_sz = if fonts.measure(&ctrl_hint, 14) <= 660.0 { 14 } else { 13 };
            c.draw_text(fonts, &ctrl_hint, 480.0, 294.0, hint_sz, MUTED, TextAlign::Center, 1.0);
            layout_button_row(
                c,
                fonts,
                ms,
                326,
                &[
                    ("Keep stomping", false, false, UiAction::Resume),
                    ("Restart floor", true, false, UiAction::RestartFloor),
                    (
                        "Edit this floor",
                        true,
                        false,
                        if gs.playing_shared {
                            UiAction::ImportSharedToEditor
                        } else {
                            UiAction::OpenEditor(gs.cur_level)
                        },
                    ),
                ],
            );
            let pause_bottom: &[(&str, bool, bool, UiAction)] = if cfg!(target_arch = "wasm32") {
                &[
                    ("Controls", true, true, UiAction::OpenControls),
                    ("Settings", true, true, UiAction::OpenSettings),
                    (
                        if gs.set.music { "Music: ON" } else { "Music: OFF" },
                        true,
                        true,
                        UiAction::ToggleMusic,
                    ),
                    ("Title", true, true, UiAction::ToTitle),
                ]
            } else {
                &[
                    ("Controls", true, true, UiAction::OpenControls),
                    ("Settings", true, true, UiAction::OpenSettings),
                    (
                        if gs.set.music { "Music: ON" } else { "Music: OFF" },
                        true,
                        true,
                        UiAction::ToggleMusic,
                    ),
                    ("Title", true, true, UiAction::ToTitle),
                    ("Quit", true, true, UiAction::Quit),
                ]
            };
            layout_button_row(c, fonts, ms, 396, pause_bottom);
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::Settings => {
            draw_title_claws(c, fonts, "Settings", "", 36.0);
            c.fill_pixel_panel(152, 72, 656, 376, STONE_BG, STONE_HI, STONE_LO, BONE_TRIM);
            let time = ms.time;
            let desktop = !cfg!(target_arch = "wasm32");
            let mut y = if desktop { 80 } else { 84 };
            let step = if desktop { 28 } else { 30 };
            let look_x = gs.set.sens / SENS;
            let r = draw_slider_row(c, fonts, y, "Look speed", &format!("{look_x:.1}x"), (look_x - 0.3) / 3.1, ms.focus == ms.widgets.len(), time);
            ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustLook(0.0), is_slider: true });
            y += step;

            let r = draw_slider_row(c, fonts, y, "Stick speed", &format!("{:.1}x", gs.set.pad_sens), (gs.set.pad_sens - 0.3) / 2.2, ms.focus == ms.widgets.len(), time);
            ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustStick(0.0), is_slider: true });
            y += step;

            let r = draw_toggle_row(c, fonts, y, "Rumble", gs.set.rumble, ms.focus == ms.widgets.len(), time);
            ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleRumble, is_slider: false });
            y += step;

            let r = draw_toggle_row(c, fonts, y, "See from behind", gs.set.behind, ms.focus == ms.widgets.len(), time);
            ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleBehind, is_slider: false });
            y += step;

            let dist_t = (gs.set.behind_dist - BEHIND_BACK_MIN) / (BEHIND_BACK_MAX - BEHIND_BACK_MIN);
            let r = draw_range_slider_row(
                c,
                fonts,
                y,
                "Camera distance",
                "Close",
                "Far",
                dist_t,
                gs.set.behind,
                gs.set.behind && ms.focus == ms.widgets.len(),
                time,
            );
            if gs.set.behind {
                ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustBehindDist(0.0), is_slider: true });
            }
            y += step;

            let accent_col = if gs.set.behind {
                rgba(168, 221, 106, 130)
            } else {
                rgba(120, 140, 126, 70)
            };
            c.fill_rect(180, y + 1, 2, step + 22, accent_col);

            let behind = gs.set.behind;
            let mode = gs.set.behind_cam_mode;
            let r = draw_compact_toggle_cell(
                c,
                fonts,
                186,
                y,
                294,
                "Spring arm",
                mode == BehindCamMode::SpringArm,
                behind,
                behind && ms.focus == ms.widgets.len(),
                time,
            );
            if behind {
                ms.widgets.push(UiWidget {
                    rect: r,
                    action: UiAction::SetBehindCamMode(BehindCamMode::SpringArm),
                    is_slider: false,
                });
            }
            let r = draw_compact_toggle_cell(
                c,
                fonts,
                490,
                y,
                294,
                "Steady arm",
                mode == BehindCamMode::SteadyArm,
                behind,
                behind && ms.focus == ms.widgets.len(),
                time,
            );
            if behind {
                ms.widgets.push(UiWidget {
                    rect: r,
                    action: UiAction::SetBehindCamMode(BehindCamMode::SteadyArm),
                    is_slider: false,
                });
            }
            y += step;

            let r = draw_compact_toggle_cell(
                c,
                fonts,
                186,
                y,
                294,
                "Translucent",
                mode == BehindCamMode::Translucent,
                behind,
                behind && ms.focus == ms.widgets.len(),
                time,
            );
            if behind {
                ms.widgets.push(UiWidget {
                    rect: r,
                    action: UiAction::SetBehindCamMode(BehindCamMode::Translucent),
                    is_slider: false,
                });
            }
            let r = draw_compact_toggle_cell(
                c,
                fonts,
                490,
                y,
                294,
                "Peephole",
                mode == BehindCamMode::Peephole,
                behind,
                behind && ms.focus == ms.widgets.len(),
                time,
            );
            if behind {
                ms.widgets.push(UiWidget {
                    rect: r,
                    action: UiAction::SetBehindCamMode(BehindCamMode::Peephole),
                    is_slider: false,
                });
            }
            y += step;

            let r = draw_toggle_row(c, fonts, y, "Flip up / down", gs.set.invert, ms.focus == ms.widgets.len(), time);
            ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleInvert, is_slider: false });
            y += step;

            let r = draw_toggle_row(c, fonts, y, "Fullscreen (F11)", gs.set.fullscreen, ms.focus == ms.widgets.len(), time);
            ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleFullscreen, is_slider: false });
            y += step;

            if desktop {
                let r = draw_toggle_row(c, fonts, y, "Check updates", gs.set.check_updates, ms.focus == ms.widgets.len(), time);
                ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleCheckUpdates, is_slider: false });
                y += step;
            }

            let mus_txt = if gs.set.music { format!("{}%", (gs.set.music_vol * 100.0).round() as i32) } else { "Off".to_string() };
            let r = draw_slider_row(c, fonts, y, "Music", &mus_txt, gs.set.music_vol, ms.focus == ms.widgets.len(), time);
            ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustMusicVol(0.0), is_slider: true });
            y += step;

            let sfx_txt = format!("{}%", (gs.set.sfx_vol * 100.0).round() as i32);
            let r = draw_slider_row(c, fonts, y, "Sound effects", &sfx_txt, gs.set.sfx_vol, ms.focus == ms.widgets.len(), time);
            ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustSfxVol(0.0), is_slider: true });

            c.draw_text(
                fonts,
                "Gamepad plug-and-play supported  •  Keyboard controls are remappable",
                480.0,
                432.0,
                13,
                MUTED,
                TextAlign::Center,
                1.0,
            );
            let btns: &[(&str, bool, bool, UiAction)] = if desktop {
                &[
                    ("Controls & Keybinds", true, false, UiAction::OpenControls),
                    ("Updates", true, false, UiAction::OpenUpdate),
                    ("Done", false, false, UiAction::Back),
                ]
            } else {
                &[
                    ("Controls & Keybinds", true, false, UiAction::OpenControls),
                    ("Done", false, false, UiAction::Back),
                ]
            };
            layout_button_row(c, fonts, ms, 456, btns);
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::Controls => {
            draw_title_claws(c, fonts, "Controls", "", 48.0);
            layout_button_row(
                c,
                fonts,
                ms,
                90,
                &[
                    ("Keyboard & Mouse", ms.controls_pad_tab, true, UiAction::ControlsTab(false)),
                    ("Gamepad", !ms.controls_pad_tab, true, UiAction::ControlsTab(true)),
                ],
            );
            c.fill_pixel_panel(48, 138, 864, 294, STONE_BG, STONE_HI, STONE_LO, BONE_TRIM);
            if !ms.controls_pad_tab {
                if let Some(act) = ms.rebinding {
                    c.draw_text(
                        fonts,
                        &format!("Press a key for {}...  (Esc to cancel)", act.label()),
                        480.0,
                        156.0,
                        16,
                        EGG,
                        TextAlign::Center,
                        1.0,
                    );
                } else {
                    c.draw_text(
                        fonts,
                        "Click an action (or press Enter) to rebind  •  LMB = Claw  •  RMB = Bite",
                        480.0,
                        156.0,
                        13,
                        BODY,
                        TextAlign::Center,
                        1.0,
                    );
                }
                for (i, act) in BindAction::ALL.into_iter().enumerate() {
                    let col = i / 6;
                    let row = i % 6;
                    let rx = if col == 0 { 70 } else { 500 };
                    let ry = 176 + row as i32 * 37;
                    let rect = Rect::new(rx, ry, 390, 32);
                    let idx = ms.widgets.len();
                    let is_rebinding = ms.rebinding == Some(act);
                    let is_focused = ms.focus == idx;
                    c.fill_pixel_bevel_rect(
                        rect.x,
                        rect.y,
                        rect.w,
                        rect.h,
                        rgba(0x16, 0x30, 0x24, 235),
                        rgba(0x28, 0x4d, 0x3a, 220),
                        rgba(0x0b, 0x1a, 0x13, 245),
                        if is_rebinding { EGG } else { rgba(216, 204, 176, 100) },
                    );
                    if is_rebinding {
                        c.draw_focus_brackets(rect, EGG, ms.time);
                    } else if is_focused {
                        c.draw_focus_brackets(rect, LIME, ms.time);
                    }
                    c.draw_text(
                        fonts,
                        act.label(),
                        (rect.x + 14) as f32,
                        (rect.y + 16) as f32,
                        16,
                        BONE,
                        TextAlign::Left,
                        1.0,
                    );
                    let pill = Rect::new(rect.x + rect.w - 134, rect.y + 3, 126, 26);
                    if is_rebinding {
                        c.fill_pixel_bevel_rect(pill.x, pill.y, pill.w, pill.h, EGG, EGG_HI, EGG_LO, INK);
                    } else {
                        c.fill_pixel_bevel_rect(
                            pill.x,
                            pill.y,
                            pill.w,
                            pill.h,
                            rgba(0x22, 0x42, 0x32, 240),
                            rgba(0x3a, 0x66, 0x4f, 230),
                            rgba(0x10, 0x21, 0x19, 250),
                            BONE_TRIM,
                        );
                    }
                    let key_label = if is_rebinding {
                        "Key...".to_string()
                    } else {
                        KeyBindings::display_key(gs.set.keys.get(act))
                    };
                    let ksz = if fonts.measure(&key_label, 16) <= 112.0 { 16 } else { 13 };
                    c.draw_text(
                        fonts,
                        &key_label,
                        (pill.x + pill.w / 2) as f32,
                        (pill.y + 13) as f32,
                        ksz,
                        if is_rebinding { INK } else { EGG },
                        TextAlign::Center,
                        1.0,
                    );
                    ms.widgets.push(UiWidget {
                        rect,
                        action: UiAction::StartRebind(act),
                        is_slider: false,
                    });
                }
                c.draw_text(
                    fonts,
                    "Also: Arrows move/turn  •  PgUp/PgDn/Home pitch  •  Esc pauses  •  F11 fullscreen",
                    480.0,
                    414.0,
                    13,
                    MUTED,
                    TextAlign::Center,
                    1.0,
                );
                layout_button_row(
                    c,
                    fonts,
                    ms,
                    444,
                    &[
                        ("Reset defaults", true, false, UiAction::ResetBindings),
                        ("Back", false, false, UiAction::Back),
                    ],
                );
            } else {
                let (status_text, status_col) = if gs.pad_connected {
                    let text = match gs.pad_name.as_deref() {
                        Some(n) if !n.trim().is_empty() => format!("Controller connected: {n}"),
                        _ => "Controller connected (plug & play)".to_string(),
                    };
                    (text, LIME)
                } else {
                    (
                        "No controller detected — plug in Xbox, PlayStation, or generic gamepad anytime".to_string(),
                        MUTED,
                    )
                };
                c.draw_text(fonts, &status_text, 480.0, 158.0, 13, status_col, TextAlign::Center, 1.0);
                let pad_rows = [
                    ("Move", "L-Stick / D-Pad"),
                    ("Look", "R-Stick"),
                    ("Level View", "R3"),
                    ("Change View", "L3"),
                    ("Menus", "D-Pad + A/B"),
                    ("Claw (fast)", "RT / RB / X"),
                    ("Bite (heavy)", "LT / LB / A"),
                    ("Roar", "Y"),
                    ("Pause", "Start"),
                    ("Music", "Back / Select"),
                ];
                for (i, (lbl, btn)) in pad_rows.iter().enumerate() {
                    let col = i / 5;
                    let row = i % 5;
                    let rx = if col == 0 { 70 } else { 500 };
                    let ry = 186 + row as i32 * 41;
                    c.fill_pixel_bevel_rect(
                        rx,
                        ry,
                        390,
                        34,
                        rgba(0x16, 0x30, 0x24, 235),
                        rgba(0x28, 0x4d, 0x3a, 220),
                        rgba(0x0b, 0x1a, 0x13, 245),
                        rgba(216, 204, 176, 100),
                    );
                    c.draw_text(fonts, lbl, (rx + 14) as f32, (ry + 17) as f32, 16, BONE, TextAlign::Left, 1.0);
                    c.draw_text(fonts, btn, (rx + 376) as f32, (ry + 17) as f32, 16, EGG, TextAlign::Right, 1.0);
                }
                c.draw_text(
                    fonts,
                    "Adjust Stick speed & Rumble in Settings. Switching input mode is automatic.",
                    480.0,
                    414.0,
                    13,
                    MUTED,
                    TextAlign::Center,
                    1.0,
                );
                layout_button_row(c, fonts, ms, 444, &[("Back", false, false, UiAction::Back)]);
            }
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::Credits => {
            draw_title_claws(c, fonts, "Credits", "", 68.0);
            c.fill_pixel_panel(110, 122, 740, 304, STONE_BG, STONE_HI, STONE_LO, BONE_TRIM);
            c.draw_text(fonts, "Game", 480.0, 146.0, 16, LIME, TextAlign::Center, 1.0);
            c.draw_text(fonts, "Design, code and floors by Rich Durham (Rust + Wasm / SDL2)", 480.0, 172.0, 16, BODY, TextAlign::Center, 1.0);
            c.draw_text(fonts, "Art, music and sound effects", 480.0, 206.0, 16, LIME, TextAlign::Center, 1.0);
            c.draw_text(fonts, "Pixel-retro art & real-time pure-Rust audio synthesizer", 480.0, 232.0, 16, BODY, TextAlign::Center, 1.0);

            let link_rows: [(&str, i32, &str, &'static str); 3] = [
                ("T. rex roar (CC BY 3.0)", 268, "BESTROFLMAN on FreeSound >", "https://freesound.org/people/BESTROFLMAN/sounds/212433/"),
                ("Lettering", 322, "Custom 16-bit Pixel Arcade Font", "https://github.com/richdurham/dino_doom"),
                ("Source code", 376, "GitHub (MIT License) >", "https://github.com/richdurham/dino_doom"),
            ];
            for (heading, y, label, url) in link_rows {
                c.draw_text(fonts, heading, 480.0, y as f32, 16, LIME, TextAlign::Center, 1.0);
                let lw = (fonts.measure(label, 16).ceil() as i32 + 32).max(280);
                let r = Rect::new((UW as i32 - lw) / 2, y + 12, lw, 28);
                let is_focused = ms.focus == ms.widgets.len();
                c.fill_pixel_bevel_rect(r.x, r.y, r.w, r.h, BTN_GHOST_BG, BTN_GHOST_HI, BTN_GHOST_LO, if is_focused { LIME } else { EGG });
                if is_focused {
                    c.draw_focus_brackets(r, LIME, ms.time);
                }
                c.draw_text(fonts, label, 480.0, (r.y + 14) as f32, 16, EGG, TextAlign::Center, 1.0);
                ms.widgets.push(UiWidget {
                    rect: r,
                    action: UiAction::OpenUrl(url),
                    is_slider: false,
                });
            }
            layout_button_row(c, fonts, ms, 444, &[("Back", false, false, UiAction::Back)]);
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::Update => {
            draw_title_claws(c, fonts, "Updates", "", 54.0);
            c.fill_pixel_panel(110, 108, 740, 316, STONE_BG, STONE_HI, STONE_LO, BONE_TRIM);
            c.draw_text(
                fonts,
                &format!("Installed version: v{}", crate::updater::current_version()),
                480.0,
                142.0,
                16,
                MUTED,
                TextAlign::Center,
                1.0,
            );
            c.fill_rect(144, 162, 672, 2, rgba(216, 204, 176, 56));

            let draw_bar = |c: &mut Canvas, time: f32| {
                let bx = 260i32;
                let by = 248i32;
                let bw = 440i32;
                let bh = 20i32;
                c.fill_pixel_bevel_rect(bx, by, bw, bh, rgba(8, 18, 13, 240), STONE_HI, STONE_LO, BONE_TRIM);
                let seg_w = 120i32;
                let travel = bw - 8 - seg_w;
                let t = 0.5 + 0.5 * (time * 3.2).sin();
                let sx = bx + 4 + (travel as f32 * t) as i32;
                c.fill_rect(sx, by + 4, seg_w, 3, EGG_HI);
                c.fill_rect(sx, by + 7, seg_w, bh - 14, EGG);
                c.fill_rect(sx, by + bh - 7, seg_w, 3, EGG_LO);
            };

            match &gs.update_status {
                crate::updater::UpdateStatus::Idle => {
                    c.draw_text(fonts, "Check GitHub Releases for a newer desktop build.", 480.0, 248.0, 16, BODY, TextAlign::Center, 1.0);
                    c.draw_text(fonts, "Updates are SHA-256 verified before replacing the app.", 480.0, 286.0, 13, MUTED, TextAlign::Center, 1.0);
                    layout_button_row(c, fonts, ms, 444, &[("Check now", false, false, UiAction::CheckUpdates), ("Back", true, false, UiAction::Back)]);
                }
                crate::updater::UpdateStatus::UpToDate => {
                    c.draw_text(fonts, "You are on the latest release!", 480.0, 248.0, 20, LIME, TextAlign::Center, 1.0);
                    c.draw_text(fonts, "No newer desktop build was found on GitHub.", 480.0, 286.0, 14, BODY, TextAlign::Center, 1.0);
                    layout_button_row(c, fonts, ms, 444, &[("Check again", true, false, UiAction::CheckUpdates), ("Back", false, false, UiAction::Back)]);
                }
                crate::updater::UpdateStatus::Checking => {
                    c.draw_text(fonts, "Checking GitHub Releases...", 480.0, 212.0, 18, EGG, TextAlign::Center, 1.0);
                    draw_bar(c, ms.time);
                    layout_button_row(c, fonts, ms, 444, &[("Back", true, false, UiAction::Back)]);
                }
                crate::updater::UpdateStatus::Available(info) => {
                    c.draw_text_arcade(
                        fonts,
                        &format!("New version {} available!", info.tag),
                        480.0,
                        198.0,
                        22,
                        EGG_HI,
                        EGG,
                        EGG_LO,
                        INK,
                        TextAlign::Center,
                        1.0,
                    );
                    if info.notes.is_empty() {
                        c.draw_text(fonts, "Includes the latest fixes and improvements.", 480.0, 260.0, 16, BODY, TextAlign::Center, 1.0);
                    } else {
                        for (i, line) in info.notes.iter().take(4).enumerate() {
                            c.draw_text(fonts, line, 480.0, 246.0 + i as f32 * 28.0, 14, BODY, TextAlign::Center, 1.0);
                        }
                    }
                    if info.asset_size > 0 {
                        let mb = info.asset_size as f32 / (1024.0 * 1024.0);
                        c.draw_text(
                            fonts,
                            &format!("Package size: {mb:.1} MB  •  SHA-256 verified"),
                            480.0,
                            392.0,
                            13,
                            MUTED,
                            TextAlign::Center,
                            1.0,
                        );
                    }
                    if info.asset_url.is_some() && info.checksums_url.is_some() {
                        layout_button_row(
                            c,
                            fonts,
                            ms,
                            444,
                            &[
                                ("Download & Update", false, false, UiAction::InstallUpdate),
                                ("Release page", true, false, UiAction::OpenReleasePage),
                                ("Back", true, false, UiAction::Back),
                            ],
                        );
                    } else {
                        layout_button_row(
                            c,
                            fonts,
                            ms,
                            444,
                            &[
                                ("Open release page", false, false, UiAction::OpenReleasePage),
                                ("Back", true, false, UiAction::Back),
                            ],
                        );
                    }
                }
                crate::updater::UpdateStatus::Downloading { tag, step } => {
                    c.draw_text(fonts, &format!("Updating to {tag}..."), 480.0, 212.0, 18, EGG, TextAlign::Center, 1.0);
                    draw_bar(c, ms.time);
                    c.draw_text(fonts, &step, 480.0, 294.0, 16, BODY, TextAlign::Center, 1.0);
                    c.draw_text(fonts, "Please keep Rex Rumble open until relaunch.", 480.0, 386.0, 13, MUTED, TextAlign::Center, 1.0);
                }
                crate::updater::UpdateStatus::ReadyToRestart { tag } => {
                    c.draw_text(fonts, &format!("Update {tag} installed!"), 480.0, 244.0, 22, LIME, TextAlign::Center, 1.0);
                    c.draw_text(fonts, "Restarting into the new version...", 480.0, 286.0, 16, BODY, TextAlign::Center, 1.0);
                }
                crate::updater::UpdateStatus::DownloadedToFolder { tag, path } => {
                    c.draw_text(fonts, &format!("Verified {tag} saved to Downloads!"), 480.0, 232.0, 18, LIME, TextAlign::Center, 1.0);
                    let mut shown = path.clone();
                    while fonts.measure(&shown, 13) > 660.0 && shown.chars().count() > 16 {
                        shown.remove(0);
                    }
                    c.draw_text(fonts, &shown, 480.0, 274.0, 13, BODY, TextAlign::Center, 1.0);
                    c.draw_text(fonts, "Replace your app manually (install folder is read-only).", 480.0, 314.0, 13, MUTED, TextAlign::Center, 1.0);
                    layout_button_row(
                        c,
                        fonts,
                        ms,
                        444,
                        &[
                            ("Open release page", true, false, UiAction::OpenReleasePage),
                            ("Back", false, false, UiAction::Back),
                        ],
                    );
                }
                crate::updater::UpdateStatus::Error(msg) => {
                    c.draw_text(fonts, "Update failed", 480.0, 222.0, 20, rgba(0xff, 0x6b, 0x6b, 255), TextAlign::Center, 1.0);
                    let mut shown = msg.clone();
                    while fonts.measure(&shown, 14) > 660.0 && shown.chars().count() > 12 {
                        shown.pop();
                    }
                    c.draw_text(fonts, &shown, 480.0, 266.0, 14, BODY, TextAlign::Center, 1.0);
                    layout_button_row(
                        c,
                        fonts,
                        ms,
                        444,
                        &[
                            ("Try again", false, false, UiAction::CheckUpdates),
                            ("Release page", true, false, UiAction::OpenReleasePage),
                            ("Back", true, false, UiAction::Back),
                        ],
                    );
                }
            }
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::Clear => {
            let last = gs.cur_level >= gs.levels.len() - 1;
            let sub = if last {
                "The Robo-Spinosaurus is scrap metal.".to_string()
            } else if let Some(ref r) = gs.last_report {
                format!("Floor {}: {}", r.floor_idx + 1, r.floor_name)
            } else {
                "Stairs down. Keep going.".to_string()
            };
            draw_title_claws(
                c,
                fonts,
                if last { "You made it out!" } else { "Floor cleared" },
                &sub,
                64.0,
            );

            // Spacious 2-column 16-bit arcade score card
            let card = Rect::new(76, 136, 808, 290);
            c.fill_pixel_panel(card.x, card.y, card.w, card.h, STONE_BG, STONE_HI, STONE_LO, EGG);
            c.fill_rect(648, card.y + 18, 2, card.h - 36, rgba(216, 204, 176, 72));

            let tally = &gs.clear_tally;
            if let Some(ref r) = gs.last_report {
                let mins = (r.time_secs / 60.0) as u32;
                let secs = (r.time_secs % 60.0) as u32;
                let pm = (r.par_secs / 60.0) as u32;
                let ps = (r.par_secs % 60.0) as u32;
                let coral = rgba(0xff, 0x6b, 0x6b, 255);
                let egg_detail = if r.all_eggs_bonus > 0 {
                    format!("{}/{} ALL!", r.eggs, r.eggs_total)
                } else {
                    format!("{}/{}", r.eggs, r.eggs_total)
                };
                let dino_detail = if r.meat_pts > 0 {
                    format!("{}/{} (+{} snack)", r.scared, r.dinos_total, r.meat_pts)
                } else {
                    format!("{}/{}", r.scared, r.dinos_total)
                };
                let (taken_detail, taken_col) = if r.dmg_taken == 0 {
                    ("Untouched!".to_string(), LIME)
                } else {
                    (format!("{} dmg", r.dmg_taken), coral)
                };
                let parry_detail = if r.interrupts == 1 {
                    "1 parry".to_string()
                } else {
                    format!("{} parries", r.interrupts)
                };
                let chomp_detail = if r.punish_bites == 1 {
                    "1 chomp".to_string()
                } else {
                    format!("{} chomps", r.punish_bites)
                };
                let rows: [(&str, String, u32); 8] = [
                    ("Golden eggs", egg_detail, EGG),
                    ("Dinos scared", dino_detail, EGG),
                    ("Damage dealt", format!("{} dmg", r.dmg_dealt), BONE),
                    ("Damage taken", taken_detail, taken_col),
                    ("Attack interrupts", parry_detail, LIME),
                    ("Punish bites", chomp_detail, EGG),
                    ("Roar stuns", format!("{} frozen", r.roar_stuns), rgba(0x6e, 0xe0, 0xf5, 255)),
                    ("Clear time", format!("{mins}:{secs:02} (par {pm}:{ps:02})"), BONE),
                ];

                for (i, (label, detail, pcol)) in rows.iter().enumerate() {
                    let visible = tally.done || (tally.intro_t <= 0.0 && i <= tally.active_row.min(7));
                    let ry = 160.0 + i as f32 * 31.0;
                    if visible {
                        let is_active = !tally.done && tally.intro_t <= 0.0 && i == tally.active_row;
                        if is_active {
                            c.fill_rounded_rect(90, ry as i32 - 12, 544, 24, 4, rgba(255, 210, 63, 34));
                        }
                        if tally.row_flash[i] > 0.0 {
                            let fa = (tally.row_flash[i] * 78.0).clamp(0.0, 255.0) as u8;
                            c.fill_rounded_rect(90, ry as i32 - 12, 544, 24, 4, rgba(255, 245, 184, fa));
                        }
                        let shown = tally.row_shown_pts[i];
                        let pts_txt = if shown < 0 {
                            format!("-{}", shown.unsigned_abs())
                        } else {
                            format!("+{shown}")
                        };
                        c.draw_text(fonts, label, 98.0, ry, 14, BONE, TextAlign::Left, 1.0);
                        c.draw_text(fonts, detail, 340.0, ry, 14, MUTED, TextAlign::Left, 1.0);
                        c.draw_text(fonts, &pts_txt, 626.0, ry, 14, *pcol, TextAlign::Right, 1.0);
                    }
                    if i < rows.len() - 1 {
                        c.fill_rect(98, ry as i32 + 15, 528, 1, rgba(255, 255, 255, 26));
                    }
                }

                // Right column: Rank badge + live rolling Floor/Total scores
                let rcx = 766.0;
                if r.easy {
                    c.draw_text(
                        fonts,
                        "RANK • EASIER x0.6",
                        rcx,
                        160.0,
                        13,
                        rgba(0x6e, 0xe0, 0xf5, 255),
                        TextAlign::Center,
                        1.0,
                    );
                } else {
                    c.draw_text(fonts, "RANK", rcx, 162.0, 18, LIME, TextAlign::Center, 1.0);
                }
                if tally.rank_shown {
                    let (rt, rm, rb) = match r.rank {
                        "S" => (rgba(0xff, 0xf5, 0xb8, 255), rgba(0xff, 0xd2, 0x3f, 255), rgba(0xe8, 0x8c, 0x1e, 255)),
                        "A" => (rgba(0xe6, 0xff, 0xb8, 255), rgba(0xa8, 0xdd, 0x6a, 255), rgba(0x4d, 0xa6, 0x44, 255)),
                        "B" => (rgba(0xe0, 0xfa, 0xff, 255), rgba(0x6e, 0xe0, 0xf5, 255), rgba(0x2b, 0x9e, 0xc2, 255)),
                        "C" => (rgba(0xff, 0xff, 0xff, 255), rgba(0xf7, 0xf0, 0xdd, 255), rgba(0xb8, 0xad, 0x94, 255)),
                        _ => (rgba(0xff, 0xe0, 0xdb, 255), rgba(0xff, 0x7a, 0x6b, 255), rgba(0xc9, 0x3b, 0x3b, 255)),
                    };
                    // Punchy spring slam overshoot on rank reveal
                    let p = tally.rank_pop.clamp(0.0, 1.0);
                    let drop_y = (1.0 - p).powi(3) * -28.0 + (p * std::f32::consts::PI).sin() * -4.0 * (1.0 - p);
                    let rpx = if p < 0.35 { 92 } else { 62 };
                    if p < 0.35 {
                        let ga = ((1.0 - p / 0.35) * 110.0) as u8;
                        c.fill_circle(rcx, 212.0, 48.0, rgba(0xff, 0xf5, 0xb8, ga));
                    }
                    c.draw_text_arcade(fonts, r.rank, rcx, 212.0 + drop_y, rpx, rt, rm, rb, INK, TextAlign::Center, 1.0);
                } else {
                    c.draw_text(fonts, "?", rcx, 212.0, 62, rgba(255, 255, 255, 48), TextAlign::Center, 1.0);
                }

                if tally.new_best_shown {
                    let pulse = 0.85 + 0.15 * (ms.time * 6.0).sin().abs();
                    c.fill_pixel_bevel_rect(
                        704,
                        248,
                        124,
                        24,
                        rgba(0xff, 0xd2, 0x3f, (255.0 * pulse) as u8),
                        EGG_HI,
                        EGG_LO,
                        INK,
                    );
                    c.draw_text(fonts, "NEW BEST!", rcx, 260.0, 13, INK, TextAlign::Center, 1.0);
                }

                let shown_floor = if tally.done { r.floor_total } else { tally.shown_floor_score };
                let shown_total = if tally.done {
                    gs.total_score
                } else {
                    gs.floor_start_score + shown_floor
                };
                let shown_best = if tally.new_best_shown {
                    r.floor_best
                } else if r.is_new_best {
                    r.floor_best.min(shown_floor)
                } else {
                    r.floor_best
                };

                c.draw_text(fonts, "Floor Score", rcx, 292.0, 14, MUTED, TextAlign::Center, 1.0);
                c.draw_text_arcade(
                    fonts,
                    &shown_floor.to_string(),
                    rcx,
                    316.0,
                    26,
                    rgba(0xff, 0xf5, 0xb8, 255),
                    rgba(0xff, 0xd2, 0x3f, 255),
                    rgba(0xe6, 0x9a, 0x1c, 255),
                    INK,
                    TextAlign::Center,
                    1.0,
                );
                c.draw_text(fonts, "Floor Best", rcx, 350.0, 14, MUTED, TextAlign::Center, 1.0);
                c.draw_text(fonts, &shown_best.to_string(), rcx, 369.0, 16, BONE, TextAlign::Center, 1.0);
                c.draw_text(fonts, "Total Run", rcx, 392.0, 14, MUTED, TextAlign::Center, 1.0);
                c.draw_text(fonts, &shown_total.to_string(), rcx, 411.0, 16, EGG, TextAlign::Center, 1.0);
            }

            if !tally.done {
                let pulse = 0.55 + 0.45 * (ms.time * 4.2).sin().abs();
                let skip_txt = if gs.pad_on {
                    "Press A to skip tally"
                } else {
                    "Press Space or Click to skip tally"
                };
                c.draw_text_outlined(fonts, skip_txt, 480.0, 466.0, 16, BONE, INK, 2, TextAlign::Center, pulse);
            } else if gs.playtesting {
                layout_button_row(
                    c,
                    fonts,
                    ms,
                    446,
                    &[
                        ("Back to editor", false, false, UiAction::BackToEditor),
                        ("Title", true, false, UiAction::ToTitle),
                    ],
                );
            } else if gs.playing_shared {
                layout_button_row(
                    c,
                    fonts,
                    ms,
                    446,
                    &[
                        ("Play again", false, false, UiAction::PlaySharedLevel),
                        ("Edit floor", true, false, UiAction::ImportSharedToEditor),
                        ("Title", true, false, UiAction::ToTitle),
                    ],
                );
            } else if gs.single_floor_mode {
                let rank_is_s = gs.last_report.as_ref().is_some_and(|r| r.rank == "S");
                let retry_lbl = if rank_is_s { "Replay floor" } else { "Retry for S" };
                let mut btns = vec![(retry_lbl, false, false, UiAction::RestartFloor)];
                if !last && gs.cur_level + 1 <= gs.set.unlocked_floor {
                    btns.push(("Next floor", true, false, UiAction::PlayFloorSelect(gs.cur_level + 1)));
                }
                btns.push(("Floor Select", true, false, UiAction::OpenFloorSelect));
                btns.push(("Title", true, false, UiAction::ToTitle));
                layout_button_row(c, fonts, ms, 446, &btns);
            } else if last {
                layout_button_row(c, fonts, ms, 446, &[("Campaign Summary", false, false, UiAction::OpenVictory)]);
            } else {
                layout_button_row(c, fonts, ms, 446, &[("Next floor", false, false, UiAction::NextFloor)]);
            }
        }
        GameMode::Victory => {
            let sub = if gs.set.easy {
                "All 7 floors conquered (Easier mode — x0.6 score scale)."
            } else {
                "All 7 floors conquered — the prehistoric crown is yours!"
            };
            draw_title_claws(c, fonts, "Victory!", sub, 54.0);

            let card = Rect::new(56, 122, 848, 302);
            c.fill_pixel_panel(card.x, card.y, card.w, card.h, STONE_BG, STONE_HI, STONE_LO, EGG);
            c.fill_rect(616, card.y + 18, 2, card.h - 36, rgba(216, 204, 176, 72));

            let n = gs.levels.len().min(7);
            for i in 0..n {
                let ry = 148 + i as i32 * 38;
                let lvl = &gs.levels[i];
                let run_entry = gs.run_floors.get(i).and_then(|o| o.as_ref());
                let best_entry = gs.set.floor_best.get(i);
                let rank_str = run_entry
                    .map(|b| b.rank.as_str())
                    .filter(|s| !s.is_empty())
                    .or_else(|| best_entry.map(|b| b.rank.as_str()).filter(|s| !s.is_empty()))
                    .unwrap_or("-");
                let score_val = run_entry
                    .map(|b| b.score)
                    .or_else(|| best_entry.map(|b| b.score).filter(|&s| s > 0))
                    .unwrap_or(0);
                let is_best_s = best_entry.is_some_and(|b| b.rank == "S");

                if i % 2 == 0 {
                    c.fill_rect(70, ry - 14, 534, 30, rgba(255, 255, 255, 10));
                }
                c.fill_pixel_bevel_rect(
                    76,
                    ry - 11,
                    26,
                    22,
                    rgba(0x1f, 0x42, 0x30, 255),
                    STONE_HI,
                    STONE_LO,
                    BONE_TRIM,
                );
                c.draw_text(fonts, &format!("{}", i + 1), 89.0, ry as f32, 13, BONE, TextAlign::Center, 1.0);
                c.draw_text(fonts, &lvl.name, 114.0, ry as f32, 15, BONE, TextAlign::Left, 1.0);
                c.draw_text(
                    fonts,
                    &if score_val > 0 { score_val.to_string() } else { "—".to_string() },
                    468.0,
                    ry as f32,
                    15,
                    EGG,
                    TextAlign::Right,
                    1.0,
                );
                let (rt, rm, rb) = rank_colors(rank_str);
                c.fill_pixel_bevel_rect(492, ry - 12, 34, 24, rgba(14, 26, 20, 240), STONE_HI, STONE_LO, rm);
                c.draw_text_arcade(fonts, rank_str, 509.0, ry as f32, 16, rt, rm, rb, INK, TextAlign::Center, 1.0);
                if is_best_s {
                    c.draw_text(fonts, "BEST S", 566.0, ry as f32, 11, EGG, TextAlign::Center, 1.0);
                } else if let Some(b) = best_entry.filter(|b| !b.rank.is_empty()) {
                    c.draw_text(fonts, &format!("BEST {}", b.rank), 566.0, ry as f32, 11, MUTED, TextAlign::Center, 1.0);
                }
            }

            // Right column: overall campaign rank, total score, S-rank chase pips
            let rcx = 760.0;
            c.draw_text(fonts, "CAMPAIGN RANK", rcx, 154.0, 15, LIME, TextAlign::Center, 1.0);
            let overall = gs.campaign_overall_rank();
            let (rt, rm, rb) = rank_colors(overall);
            c.fill_circle(rcx, 214.0, 44.0, rgba(255, 232, 140, 26));
            c.draw_text_arcade(fonts, overall, rcx, 212.0, 68, rt, rm, rb, INK, TextAlign::Center, 1.0);

            c.draw_text(fonts, "TOTAL RUN SCORE", rcx, 274.0, 13, MUTED, TextAlign::Center, 1.0);
            c.draw_text_arcade(
                fonts,
                &gs.total_score.to_string(),
                rcx,
                302.0,
                28,
                rgba(0xff, 0xf5, 0xb8, 255),
                EGG,
                rgba(0xe6, 0x9a, 0x1c, 255),
                INK,
                TextAlign::Center,
                1.0,
            );
            if gs.victory_new_record {
                let pulse = 0.85 + 0.15 * (ms.time * 6.0).sin().abs();
                c.fill_pixel_bevel_rect(
                    694,
                    328,
                    132,
                    22,
                    rgba(0xff, 0xd2, 0x3f, (255.0 * pulse) as u8),
                    EGG_HI,
                    EGG_LO,
                    INK,
                );
                c.draw_text(fonts, "NEW RECORD!", rcx, 339.0, 12, INK, TextAlign::Center, 1.0);
            }

            let s_cnt = gs.s_rank_count();
            c.draw_text(
                fonts,
                &format!("S-RANKS: {s_cnt} / {}", gs.levels.len()),
                rcx,
                372.0,
                14,
                if s_cnt >= gs.levels.len() { EGG } else { BONE },
                TextAlign::Center,
                1.0,
            );
            let pip_gap = 24i32;
            let pip_start = 760 - (gs.levels.len() as i32 - 1) * pip_gap / 2;
            for i in 0..gs.levels.len() {
                let got_s = gs.set.floor_best.get(i).is_some_and(|b| b.rank == "S");
                let px = pip_start + i as i32 * pip_gap;
                let bg = if got_s { EGG } else { rgba(40, 62, 50, 220) };
                let bd = if got_s { INK } else { rgba(140, 165, 148, 120) };
                c.fill_pixel_bevel_rect(px - 8, 388, 16, 16, bg, if got_s { EGG_HI } else { STONE_HI }, if got_s { EGG_LO } else { STONE_LO }, bd);
                if got_s {
                    c.draw_text(fonts, "S", px as f32, 396.0, 10, INK, TextAlign::Center, 1.0);
                }
            }

            layout_button_row(
                c,
                fonts,
                ms,
                448,
                &[
                    ("Floor Select", false, false, UiAction::OpenFloorSelect),
                    ("New Campaign", true, false, UiAction::NewGame(false)),
                    ("Title", true, false, UiAction::ToTitle),
                ],
            );
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::FloorSelect => {
            let s_cnt = gs.s_rank_count();
            let sub = if s_cnt >= gs.levels.len() {
                "ALL 7 S-RANKED — APEX REX!".to_string()
            } else {
                format!("S-Ranks: {s_cnt} / {}  •  Chase S on every floor!", gs.levels.len())
            };
            draw_title_claws(c, fonts, "Floor Select", &sub, 52.0);

            let card = Rect::new(68, 114, 824, 326);
            c.fill_pixel_panel(card.x, card.y, card.w, card.h, STONE_BG, STONE_HI, STONE_LO, EGG);

            let n = gs.levels.len().min(7);
            for i in 0..n {
                let row_y = 124 + i as i32 * 44;
                let row_r = Rect::new(82, row_y, 796, 38);
                let unlocked = i <= gs.set.unlocked_floor || gs.set.campaign_cleared;
                let idx = ms.widgets.len();
                let focused = unlocked && ms.focus == idx;
                let (bg, hi, lo, border) = if !unlocked {
                    (rgba(14, 24, 19, 175), STONE_LO, STONE_LO, rgba(90, 108, 96, 90))
                } else if focused {
                    (rgba(0x28, 0x52, 0x3b, 255), rgba(0x4b, 0x8a, 0x5c, 255), rgba(0x13, 0x2a, 0x1e, 255), EGG)
                } else {
                    (rgba(0x16, 0x30, 0x24, 245), STONE_HI, STONE_LO, rgba(160, 175, 158, 120))
                };
                c.fill_pixel_bevel_rect(row_r.x, row_r.y, row_r.w, row_r.h, bg, hi, lo, border);

                let lvl = &gs.levels[i];
                let cy = row_r.y as f32 + row_r.h as f32 * 0.5;
                let badge_bg = if unlocked { rgba(0x24, 0x4d, 0x38, 255) } else { rgba(24, 32, 28, 200) };
                c.fill_pixel_bevel_rect(row_r.x + 8, row_r.y + 7, 28, 24, badge_bg, STONE_HI, STONE_LO, BONE_TRIM);
                c.draw_text(fonts, &format!("{}", i + 1), (row_r.x + 22) as f32, cy, 14, if unlocked { BONE } else { MUTED }, TextAlign::Center, 1.0);

                let is_custom = gs
                    .factory_levels
                    .get(i)
                    .is_some_and(|f| f != lvl);
                let title = if is_custom {
                    format!("{} [Custom]", lvl.name)
                } else {
                    lvl.name.clone()
                };
                c.draw_text(
                    fonts,
                    &title,
                    (row_r.x + 48) as f32,
                    cy,
                    16,
                    if unlocked { BONE } else { rgba(145, 160, 150, 160) },
                    TextAlign::Left,
                    1.0,
                );

                let (hp, roars) = GameState::floor_select_loadout(&gs.factory_levels, i);
                let hearts = (hp / 20.0).round() as i32;
                c.draw_text(
                    fonts,
                    &format!("{hearts}H • {roars}R"),
                    (row_r.x + 480) as f32,
                    cy,
                    13,
                    if unlocked { MUTED } else { rgba(115, 130, 120, 130) },
                    TextAlign::Center,
                    1.0,
                );

                if unlocked {
                    let best = gs.set.floor_best.get(i);
                    let score_txt = best
                        .filter(|b| b.score > 0)
                        .map(|b| format!("Best: {}", b.score))
                        .unwrap_or_else(|| "—".to_string());
                    c.draw_text(fonts, &score_txt, (row_r.x + 680) as f32, cy, 14, EGG, TextAlign::Right, 1.0);
                    let r_str = best
                        .map(|b| b.rank.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("-");
                    let (rt, rm, rb) = rank_colors(r_str);
                    c.fill_pixel_bevel_rect(row_r.x + 716, row_r.y + 6, 46, 26, rgba(12, 24, 18, 240), STONE_HI, STONE_LO, rm);
                    c.draw_text_arcade(fonts, r_str, (row_r.x + 739) as f32, cy, 18, rt, rm, rb, INK, TextAlign::Center, 1.0);
                    if focused {
                        c.draw_focus_brackets(row_r, EGG, ms.time);
                    }
                    ms.widgets.push(UiWidget {
                        rect: row_r,
                        action: UiAction::PlayFloorSelect(i),
                        is_slider: false,
                    });
                } else {
                    c.fill_pixel_bevel_rect(row_r.x + 684, row_r.y + 7, 94, 24, rgba(28, 34, 30, 220), STONE_LO, STONE_LO, rgba(110, 125, 115, 120));
                    c.draw_text(fonts, "LOCKED", (row_r.x + 731) as f32, cy, 12, rgba(150, 165, 155, 190), TextAlign::Center, 1.0);
                }
            }

            layout_button_row(c, fonts, ms, 458, &[("Back", true, false, UiAction::Back)]);
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::SharedPreview => {
            c.fill_pixel_panel(130, 118, 700, 294, STONE_BG, STONE_HI, STONE_LO, EGG);
            if let Some(ref lvl) = gs.shared_level {
                let sub = if lvl.sub.is_empty() {
                    "Shared custom floor"
                } else {
                    lvl.sub.as_str()
                };
                let mut fit_title = |txt: &str, max_w: f32, fpx: u16| -> String {
                    if fonts.measure(txt, fpx) <= max_w {
                        return txt.to_string();
                    }
                    let mut out: String = txt.chars().collect();
                    while !out.is_empty() {
                        out.pop();
                        let cand = format!("{out}...");
                        if fonts.measure(&cand, fpx) <= max_w {
                            return cand;
                        }
                    }
                    "...".to_string()
                };
                let safe_name = fit_title(&lvl.name, 620.0, 62);
                let safe_sub = fit_title(sub, 620.0, 18);
                draw_title_claws(c, fonts, &safe_name, &safe_sub, 168.0);
                let (w, h) = lvl.dims();
                let eggs = lvl.grid.iter().flat_map(|r| r.chars()).filter(|&ch| ch == '$').count();
                let dinos = lvl
                    .grid
                    .iter()
                    .flat_map(|r| r.chars())
                    .filter(|&ch| matches!(ch, 'r' | 't' | 'p' | 'c' | 'b' | 'v' | 'C' | 'X' | 'S'))
                    .count();
                let stats = format!(
                    "{w}x{h}  •  {eggs} eggs  •  {dinos} dinos  •  Mood: {}",
                    crate::levels::resolved_mood(lvl)
                );
                c.draw_text(fonts, &stats, 480.0, 250.0, 16, EGG, TextAlign::Center, 1.0);
                c.draw_text(
                    fonts,
                    "Plays cleanly without overwriting your saved campaign.",
                    480.0,
                    286.0,
                    14,
                    MUTED,
                    TextAlign::Center,
                    1.0,
                );
                layout_button_row(
                    c,
                    fonts,
                    ms,
                    336,
                    &[
                        ("Play Floor", false, false, UiAction::PlaySharedLevel),
                        ("Open in Editor", true, false, UiAction::ImportSharedToEditor),
                        ("Main Menu", true, false, UiAction::ToTitle),
                    ],
                );
            } else {
                draw_title_claws(c, fonts, "Shared Floor", "No shared floor loaded.", 196.0);
                layout_button_row(c, fonts, ms, 320, &[("Main Menu", false, false, UiAction::ToTitle)]);
            }
            draw_nav_footer(c, fonts, gs, None);
        }
        GameMode::Dead => {
            c.fill_pixel_panel(116, 128, 728, 260, STONE_BG, STONE_HI, STONE_LO, rgba(0xff, 0x6b, 0x6b, 210));
            draw_title_claws(
                c,
                fonts,
                "Flat on your tail",
                "The dinos chased you off this floor.",
                172.0,
            );
            c.draw_text(
                fonts,
                "Nothing is lost — the floor starts fresh with your score and roars.",
                480.0,
                258.0,
                16,
                BODY,
                TextAlign::Center,
                1.0,
            );
            if gs.playtesting {
                layout_button_row(
                    c,
                    fonts,
                    ms,
                    312,
                    &[
                        ("Try again", false, false, UiAction::RestartFloor),
                        ("Back to editor", true, false, UiAction::BackToEditor),
                        ("Main Menu", true, false, UiAction::ToTitle),
                    ],
                );
            } else {
                layout_button_row(
                    c,
                    fonts,
                    ms,
                    312,
                    &[
                        ("Try this floor again", false, false, UiAction::RestartFloor),
                        ("Back to the start", true, false, UiAction::ToTitle),
                    ],
                );
            }
            draw_nav_footer(c, fonts, gs, None);
        }
        _ => {}
    }

    if !ms.widgets.is_empty() && ms.focus >= ms.widgets.len() {
        ms.focus = 0;
    }
}

fn rank_colors(rank: &str) -> (u32, u32, u32) {
    match rank {
        "S" => (rgba(0xff, 0xf5, 0xb8, 255), rgba(0xff, 0xd2, 0x3f, 255), rgba(0xe8, 0x8c, 0x1e, 255)),
        "A" => (rgba(0xe6, 0xff, 0xb8, 255), rgba(0xa8, 0xdd, 0x6a, 255), rgba(0x4d, 0xa6, 0x44, 255)),
        "B" => (rgba(0xe0, 0xfa, 0xff, 255), rgba(0x6e, 0xe0, 0xf5, 255), rgba(0x2b, 0x9e, 0xc2, 255)),
        "C" => (rgba(0xff, 0xff, 0xff, 255), rgba(0xf7, 0xf0, 0xdd, 255), rgba(0xb8, 0xad, 0x94, 255)),
        "D" => (rgba(0xff, 0xe0, 0xdb, 255), rgba(0xff, 0x7a, 0x6b, 255), rgba(0xc9, 0x3b, 0x3b, 255)),
        _ => (rgba(170, 185, 175, 180), rgba(115, 130, 120, 160), rgba(60, 75, 68, 160)),
    }
}

#[cfg(test)]
mod tests {
    use super::{spatial_menu_move, UiAction, UiWidget};
    use crate::ui::Rect;

    fn w(x: i32, y: i32, bw: i32, bh: i32) -> UiWidget {
        UiWidget {
            rect: Rect::new(x, y, bw, bh),
            action: UiAction::Back,
            is_slider: false,
        }
    }

    #[test]
    fn spatial_menu_move_rows_and_grid() {
        // Two-row layout like Title: Row 1 has 2 buttons, Row 2 has 5 buttons
        let title_widgets = vec![
            w(280, 354, 190, 46), // 0: Start stomping
            w(490, 354, 190, 46), // 1: Easier mode
            w(150, 434, 130, 38), // 2: Level Editor
            w(294, 434, 120, 38), // 3: Controls
            w(428, 434, 120, 38), // 4: Settings
            w(562, 434, 110, 38), // 5: Credits
            w(686, 434, 110, 38), // 6: Quit
        ];
        // Down from Row 1 left button moves visually down to Row 2 (index 3), NOT right (index 1)
        assert_eq!(spatial_menu_move(&title_widgets, 0, 2), 3);
        // Right from Row 1 left goes to Row 1 right; pressing Right again stays on Row 1 right
        assert_eq!(spatial_menu_move(&title_widgets, 0, 4), 1);
        assert_eq!(spatial_menu_move(&title_widgets, 1, 4), 1);
        // Up from Row 2 returns to Row 1
        assert_eq!(spatial_menu_move(&title_widgets, 3, 1), 0);

        // 2-column grid layout like Controls: 2 tabs, 2x6 binds, 2 bottom buttons
        let mut grid = vec![
            w(310, 96, 170, 38), // 0: Keyboard tab
            w(494, 96, 150, 38), // 1: Gamepad tab
        ];
        for i in 0..12 {
            let col = i / 6;
            let row = i % 6;
            grid.push(w(if col == 0 { 70 } else { 500 }, 172 + row * 38, 390, 32));
        }
        grid.push(w(310, 450, 170, 46)); // 14: Reset defaults
        grid.push(w(494, 450, 150, 46)); // 15: Back

        assert_eq!(spatial_menu_move(&grid, 0, 2), 2); // tab -> col 0 row 0
        assert_eq!(spatial_menu_move(&grid, 2, 2), 3); // col 0 row 0 -> col 0 row 1
        assert_eq!(spatial_menu_move(&grid, 3, 4), 9); // col 0 row 1 -> col 1 row 1
        assert_eq!(spatial_menu_move(&grid, 9, 3), 3); // col 1 row 1 -> col 0 row 1
    }
}
