use crate::audio::music::track_meta;
use crate::constants::{rgba, INK, SENS};
use crate::math::clamp;
use crate::storage::{BindAction, KeyBindings};
use crate::ui::{Canvas, FontCache, Rect, TextAlign, UH, UW};
use crate::world::{GameMode, GameState};

const EGG: u32 = rgba(0xff, 0xd2, 0x3f, 255);
const BONE: u32 = rgba(0xf7, 0xf0, 0xdd, 255);
const LIME: u32 = rgba(0xa8, 0xdd, 0x6a, 255);
const MUTED: u32 = rgba(0xa9, 0xcb, 0xb4, 255);
const BODY: u32 = rgba(0xd8, 0xe8, 0xdc, 255);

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
    Back,
    Resume,
    RestartFloor,
    ToggleMusic,
    ToggleBehind,
    ToggleInvert,
    ToggleRumble,
    ToggleFullscreen,
    AdjustLook(f32),
    AdjustStick(f32),
    AdjustMusicVol(f32),
    AdjustSfxVol(f32),
    NextFloor,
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
) {
    let rad = rect.h / 2;
    let sh_col = if ghost { rgba(247, 240, 221, 56) } else { INK };
    c.fill_rounded_rect(rect.x, rect.y + 4, rect.w, rect.h, rad, sh_col);
    if ghost {
        c.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, rad, rgba(13, 31, 24, 150));
        c.stroke_rounded_rect(rect.x, rect.y, rect.w, rect.h, rad, 2, rgba(247, 240, 221, 130));
    } else {
        c.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, rad, EGG);
        c.stroke_rounded_rect(rect.x, rect.y, rect.w, rect.h, rad, 3, INK);
    }
    if focused {
        c.stroke_rounded_rect(rect.x - 4, rect.y - 4, rect.w + 8, rect.h + 8, rad + 4, 3, LIME);
    }
    let fpx = if small { 17 } else { 20 };
    let lx = rect.x as f32 + rect.w as f32 * 0.5;
    let ly = rect.y as f32 + rect.h as f32 * 0.5;
    if ghost {
        c.draw_text(fonts, label, lx, ly + 2.0, fpx, INK, TextAlign::Center, 0.85);
        c.draw_text(fonts, label, lx, ly, fpx, BONE, TextAlign::Center, 1.0);
    } else {
        c.draw_text(fonts, label, lx, ly, fpx, INK, TextAlign::Center, 1.0);
    }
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
) -> Rect {
    let rx = 250;
    let rw = 460;
    if focused {
        c.stroke_rounded_rect(rx - 8, y - 4, rw + 16, 36, 8, 2, LIME);
    }
    c.draw_text(fonts, label, rx as f32, y as f32 + 14.0, 18, BONE, TextAlign::Left, 1.0);
    let track = Rect::new(rx + 162, y + 8, 208, 12);
    c.fill_rounded_rect(track.x, track.y, track.w, track.h, 6, rgba(255, 255, 255, 50));
    let fw = (track.w as f32 * clamp(t, 0.0, 1.0)) as i32;
    if fw > 0 {
        c.fill_rounded_rect(track.x, track.y, fw, track.h, 6, EGG);
    }
    let kx = track.x as f32 + track.w as f32 * clamp(t, 0.0, 1.0);
    c.fill_circle(kx, track.y as f32 + 6.0, 10.0, BONE);
    c.fill_circle(kx, track.y as f32 + 6.0, 6.0, EGG);
    c.draw_text(
        fonts,
        value_text,
        (rx + rw) as f32,
        y as f32 + 14.0,
        18,
        EGG,
        TextAlign::Right,
        1.0,
    );
    Rect::new(track.x - 10, y, track.w + 20, 28)
}

fn draw_toggle_row(
    c: &mut Canvas,
    fonts: &mut FontCache,
    y: i32,
    label: &str,
    on: bool,
    focused: bool,
) -> Rect {
    let rx = 250;
    let rw = 460;
    if focused {
        c.stroke_rounded_rect(rx - 8, y - 4, rw + 16, 36, 8, 2, LIME);
    }
    c.draw_text(fonts, label, rx as f32, y as f32 + 14.0, 18, BONE, TextAlign::Left, 1.0);
    let bx = rx + 150;
    c.fill_rounded_rect(bx, y + 2, 24, 24, 5, if on { EGG } else { rgba(255, 255, 255, 45) });
    c.stroke_rounded_rect(bx, y + 2, 24, 24, 5, 2, INK);
    if on {
        c.draw_thick_line(bx as f32 + 5.0, y as f32 + 14.0, bx as f32 + 10.0, y as f32 + 20.0, 3.0, INK, 1.0);
        c.draw_thick_line(bx as f32 + 10.0, y as f32 + 20.0, bx as f32 + 19.0, y as f32 + 7.0, 3.0, INK, 1.0);
    }
    Rect::new(rx, y, rw, 28)
}

fn layout_button_row(
    c: &mut Canvas,
    fonts: &mut FontCache,
    ms: &mut MenuState,
    y: i32,
    items: &[(&str, bool, bool, UiAction)],
) {
    let gap = 14i32;
    let widths: Vec<i32> = items
        .iter()
        .map(|(label, _, small, _)| {
            let fpx = if *small { 17 } else { 20 };
            let tw = fonts.measure(label, fpx) as i32;
            (tw + if *small { 34 } else { 48 }).max(if *small { 104 } else { 150 })
        })
        .collect();
    let total_w: i32 = widths.iter().sum::<i32>() + gap * (items.len().saturating_sub(1) as i32);
    let mut x = (UW as i32 - total_w) / 2;
    for (i, (label, ghost, small, action)) in items.iter().enumerate() {
        let h = if *small { 38 } else { 46 };
        let rect = Rect::new(x, y, widths[i], h);
        let idx = ms.widgets.len();
        draw_button(c, fonts, rect, label, *ghost, *small, ms.focus == idx);
        ms.widgets.push(UiWidget {
            rect,
            action: action.clone(),
            is_slider: false,
        });
        x += widths[i] + gap;
    }
}

pub fn draw_menu(c: &mut Canvas, fonts: &mut FontCache, gs: &GameState, ms: &mut MenuState) {
    ms.widgets.clear();
    match gs.mode {
        GameMode::Press => {
            c.fill_rect(0, 0, UW as i32, UH as i32, rgba(10, 24, 18, 64));
            c.fill_gradient_v(0, 0, UW as i32, 120, rgba(10, 22, 17, 118), rgba(10, 22, 17, 0));
            c.fill_gradient_v(0, 390, UW as i32, 150, rgba(10, 22, 17, 0), rgba(10, 22, 17, 150));
        }
        GameMode::Title => {
            c.fill_rect(0, 0, UW as i32, UH as i32, rgba(10, 24, 18, 148));
        }
        GameMode::Paused | GameMode::Clear | GameMode::Dead => {
            c.fill_rect(0, 0, UW as i32, UH as i32, rgba(13, 31, 24, 210));
        }
        _ => {
            c.fill_rect(0, 0, UW as i32, UH as i32, rgba(10, 24, 18, 188));
        }
    }

    match gs.mode {
        GameMode::Press => {
            c.draw_logo(fonts, 480.0, 186.0, ms.time);
            let pulse = 0.65 + 0.35 * (ms.time * 3.7).sin().abs();
            let rect = Rect::new(300, 444, 360, 48);
            c.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, 24, rgba(13, 31, 24, 198));
            c.draw_text(
                fonts,
                "Click or press any button",
                480.0,
                468.0,
                24,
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
                90.0,
            );
            let lines = if gs.pad_on {
                vec![
                    "Move: Left Stick / D-Pad  •  Look: Right Stick (R3 levels)  •  L3: view".to_string(),
                    "Claw: RT, RB or X (fast, interrupts red wind-up)".to_string(),
                    "Bite: LT, LB or A (slow, 2x damage on committed dino)".to_string(),
                    "Roar: Y (freezes nearby dinos)  •  Start: pause  •  Back: music".to_string(),
                    "Dark blue water is deep: half speed, and you are not alone.".to_string(),
                ]
            } else {
                let k = &gs.set.keys;
                vec![
                    format!(
                        "Move: {}/{}/{}/{} or arrows  •  Look: mouse  •  {}: view from behind",
                        KeyBindings::display_key(&k.move_forward),
                        KeyBindings::display_key(&k.strafe_left),
                        KeyBindings::display_key(&k.move_back),
                        KeyBindings::display_key(&k.strafe_right),
                        KeyBindings::display_key(&k.toggle_view),
                    ),
                    format!(
                        "Claw: left click or {} (fast, interrupts red wind-up)",
                        KeyBindings::display_key(&k.claw),
                    ),
                    format!(
                        "Bite: right click or {} (slow, 2x damage on committed dino)",
                        KeyBindings::display_key(&k.bite),
                    ),
                    format!(
                        "Roar: {} (freezes nearby dinos)  •  {}/Esc: pause  •  F11: fullscreen",
                        KeyBindings::display_key(&k.roar),
                        KeyBindings::display_key(&k.pause),
                    ),
                    "Dark blue water is deep: half speed, and you are not alone.".to_string(),
                ]
            };
            for (i, line) in lines.iter().enumerate() {
                c.draw_text(fonts, line, 480.0, 178.0 + i as f32 * 26.0, 16, BODY, TextAlign::Center, 1.0);
            }
            if gs.set.best > 0 {
                c.draw_text(
                    fonts,
                    &format!("Best score so far: {}", gs.set.best),
                    480.0,
                    318.0,
                    17,
                    EGG,
                    TextAlign::Center,
                    1.0,
                );
            }

            let mut row1 = Vec::new();
            if let Some(ref run) = gs.set.run {
                let cname = format!("Continue: {}", gs.levels.get(run.floor).map(|l| l.name.as_str()).unwrap_or("Floor"));
                // Boxed string via static leak avoided by handling separately
                let _ = cname;
                row1.push(("Continue", false, false, UiAction::Continue));
                row1.push(("New game", true, false, UiAction::NewGame(false)));
                row1.push(("Easier", true, false, UiAction::NewGame(true)));
            } else {
                row1.push(("Start stomping", false, false, UiAction::NewGame(false)));
                row1.push(("Easier mode", true, false, UiAction::NewGame(true)));
            }
            layout_button_row(c, fonts, ms, 354, &row1);
            if let Some(ref run) = gs.set.run {
                if let Some(l) = gs.levels.get(run.floor) {
                    c.draw_text(
                        fonts,
                        &format!("Saved at {} ({} pts)", l.name, run.score),
                        480.0,
                        414.0,
                        14,
                        MUTED,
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
        }
        GameMode::ConfirmNew => {
            let sub = if let Some(ref run) = gs.set.run {
                format!(
                    "You have a run at {} ({} pts). A new game replaces it.",
                    gs.levels.get(run.floor).map(|l| l.name.as_str()).unwrap_or("a floor"),
                    run.score
                )
            } else {
                String::new()
            };
            draw_title_claws(c, fonts, "Start over?", &sub, 190.0);
            layout_button_row(
                c,
                fonts,
                ms,
                290,
                &[
                    ("Keep my run", false, false, UiAction::ToTitle),
                    ("Start a new game", true, false, UiAction::StartGame(ms.pending_easy)),
                ],
            );
        }
        GameMode::Paused => {
            let sub = gs.status_sub.as_deref().unwrap_or("Catch your breath.");
            draw_title_claws(c, fonts, "Paused", sub, 108.0);
            if let Some(ref w) = gs.world {
                let mut info = vec![
                    format!("Eggs found: {} of {}   •   Dinos scared off: {}", w.eggs, w.eggs_total, w.scared),
                ];
                if !w.goal_met {
                    info.push(format!("Exit: {}", w.goal.hint_text()));
                }
                if let Some(tm) = track_meta(&w.def.music) {
                    info.push(format!("Music: {}", tm.name));
                }
                if gs.ed_edited_running {
                    info.push("You edited this floor. Restart to play the changes.".to_string());
                }
                for (i, line) in info.iter().enumerate() {
                    c.draw_text(fonts, line, 480.0, 200.0 + i as f32 * 28.0, 17, BODY, TextAlign::Center, 1.0);
                }
            }
            let ctrl_hint = if gs.pad_on {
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
            c.draw_text(fonts, &ctrl_hint, 480.0, 294.0, 14, MUTED, TextAlign::Center, 1.0);
            layout_button_row(
                c,
                fonts,
                ms,
                326,
                &[
                    ("Keep stomping", false, false, UiAction::Resume),
                    ("Restart floor", true, false, UiAction::RestartFloor),
                    ("Edit this floor", true, false, UiAction::OpenEditor(gs.cur_level)),
                ],
            );
            let pause_bottom: &[(&str, bool, bool, UiAction)] = if cfg!(target_arch = "wasm32") {
                &[
                    ("Controls", true, true, UiAction::OpenControls),
                    ("Settings", true, true, UiAction::OpenSettings),
                    (
                        if gs.set.music { "Turn music off" } else { "Turn music on" },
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
                        if gs.set.music { "Turn music off" } else { "Turn music on" },
                        true,
                        true,
                        UiAction::ToggleMusic,
                    ),
                    ("Title", true, true, UiAction::ToTitle),
                    ("Quit", true, true, UiAction::Quit),
                ]
            };
            layout_button_row(c, fonts, ms, 396, pause_bottom);
        }
        GameMode::Settings => {
            draw_title_claws(c, fonts, "Settings", "", 54.0);
            let mut y = 104;
            let look_x = gs.set.sens / SENS;
            let r = draw_slider_row(c, fonts, y, "Look speed", &format!("{look_x:.1}x"), (look_x - 0.3) / 3.1, ms.focus == ms.widgets.len());
            ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustLook(0.0), is_slider: true });
            y += 38;

            let r = draw_slider_row(c, fonts, y, "Stick speed", &format!("{:.1}x", gs.set.pad_sens), (gs.set.pad_sens - 0.3) / 2.2, ms.focus == ms.widgets.len());
            ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustStick(0.0), is_slider: true });
            y += 38;

            let r = draw_toggle_row(c, fonts, y, "Rumble", gs.set.rumble, ms.focus == ms.widgets.len());
            ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleRumble, is_slider: false });
            y += 36;

            let r = draw_toggle_row(c, fonts, y, "See from behind", gs.set.behind, ms.focus == ms.widgets.len());
            ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleBehind, is_slider: false });
            y += 36;

            let r = draw_toggle_row(c, fonts, y, "Flip up / down", gs.set.invert, ms.focus == ms.widgets.len());
            ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleInvert, is_slider: false });
            y += 36;

            let r = draw_toggle_row(c, fonts, y, "Fullscreen (F11)", gs.set.fullscreen, ms.focus == ms.widgets.len());
            ms.widgets.push(UiWidget { rect: r, action: UiAction::ToggleFullscreen, is_slider: false });
            y += 38;

            let mus_txt = if gs.set.music { format!("{}%", (gs.set.music_vol * 100.0).round() as i32) } else { "Off".to_string() };
            let r = draw_slider_row(c, fonts, y, "Music", &mus_txt, gs.set.music_vol, ms.focus == ms.widgets.len());
            ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustMusicVol(0.0), is_slider: true });
            y += 38;

            let sfx_txt = format!("{}%", (gs.set.sfx_vol * 100.0).round() as i32);
            let r = draw_slider_row(c, fonts, y, "Sound effects", &sfx_txt, gs.set.sfx_vol, ms.focus == ms.widgets.len());
            ms.widgets.push(UiWidget { rect: r, action: UiAction::AdjustSfxVol(0.0), is_slider: true });

            c.draw_text(
                fonts,
                "Gamepad plug-and-play supported  •  Keyboard controls are remappable",
                480.0,
                416.0,
                14,
                MUTED,
                TextAlign::Center,
                1.0,
            );
            layout_button_row(
                c,
                fonts,
                ms,
                448,
                &[
                    ("Controls & Keybinds", true, false, UiAction::OpenControls),
                    ("Done", false, false, UiAction::Back),
                ],
            );
        }
        GameMode::Controls => {
            draw_title_claws(c, fonts, "Controls", "", 52.0);
            layout_button_row(
                c,
                fonts,
                ms,
                96,
                &[
                    ("Keyboard & Mouse", ms.controls_pad_tab, true, UiAction::ControlsTab(false)),
                    ("Gamepad", !ms.controls_pad_tab, true, UiAction::ControlsTab(true)),
                ],
            );
            if !ms.controls_pad_tab {
                if let Some(act) = ms.rebinding {
                    c.draw_text(
                        fonts,
                        &format!("Press a key for {}...  (Esc to cancel)", act.label()),
                        480.0,
                        150.0,
                        16,
                        EGG,
                        TextAlign::Center,
                        1.0,
                    );
                } else {
                    c.draw_text(
                        fonts,
                        "Click an action (or press Enter) to rebind. Mouse: Left = Claw, Right = Bite, Move = Look.",
                        480.0,
                        150.0,
                        14,
                        BODY,
                        TextAlign::Center,
                        1.0,
                    );
                }
                for (i, act) in BindAction::ALL.into_iter().enumerate() {
                    let col = i / 6;
                    let row = i % 6;
                    let rx = if col == 0 { 70 } else { 500 };
                    let ry = 172 + row as i32 * 38;
                    let rect = Rect::new(rx, ry, 390, 32);
                    let idx = ms.widgets.len();
                    let is_rebinding = ms.rebinding == Some(act);
                    let is_focused = ms.focus == idx;
                    c.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, 8, rgba(13, 31, 24, 170));
                    if is_rebinding {
                        c.stroke_rounded_rect(rect.x - 2, rect.y - 2, rect.w + 4, rect.h + 4, 10, 3, EGG);
                    } else if is_focused {
                        c.stroke_rounded_rect(rect.x - 2, rect.y - 2, rect.w + 4, rect.h + 4, 10, 2, LIME);
                    } else {
                        c.stroke_rounded_rect(rect.x, rect.y, rect.w, rect.h, 8, 1, rgba(247, 240, 221, 56));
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
                    let pill = Rect::new(rect.x + rect.w - 122, rect.y + 3, 114, 26);
                    c.fill_rounded_rect(
                        pill.x,
                        pill.y,
                        pill.w,
                        pill.h,
                        6,
                        if is_rebinding { EGG } else { rgba(255, 255, 255, 38) },
                    );
                    let key_label = if is_rebinding {
                        "Press key...".to_string()
                    } else {
                        KeyBindings::display_key(gs.set.keys.get(act))
                    };
                    c.draw_text(
                        fonts,
                        &key_label,
                        (pill.x + pill.w / 2) as f32,
                        (pill.y + 13) as f32,
                        14,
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
                    416.0,
                    14,
                    MUTED,
                    TextAlign::Center,
                    1.0,
                );
                layout_button_row(
                    c,
                    fonts,
                    ms,
                    450,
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
                c.draw_text(fonts, &status_text, 480.0, 152.0, 15, status_col, TextAlign::Center, 1.0);
                let pad_rows = [
                    ("Move", "Left Stick / D-Pad"),
                    ("Look", "Right Stick"),
                    ("Level Camera", "Click R-Stick (R3)"),
                    ("Change View", "Click L-Stick (L3)"),
                    ("Menus", "L-Stick / D-Pad + A/B"),
                    ("Claw (fast)", "RT / RB / X"),
                    ("Bite (heavy)", "LT / LB / A"),
                    ("Roar", "Y"),
                    ("Pause", "Start"),
                    ("Toggle Music", "Back / Select"),
                ];
                for (i, (lbl, btn)) in pad_rows.iter().enumerate() {
                    let col = i / 5;
                    let row = i % 5;
                    let rx = if col == 0 { 70 } else { 500 };
                    let ry = 186 + row as i32 * 40;
                    c.fill_rounded_rect(rx, ry, 390, 32, 8, rgba(13, 31, 24, 170));
                    c.stroke_rounded_rect(rx, ry, 390, 32, 8, 1, rgba(247, 240, 221, 56));
                    c.draw_text(fonts, lbl, (rx + 14) as f32, (ry + 16) as f32, 16, BONE, TextAlign::Left, 1.0);
                    c.draw_text(fonts, btn, (rx + 376) as f32, (ry + 16) as f32, 15, EGG, TextAlign::Right, 1.0);
                }
                c.draw_text(
                    fonts,
                    "Adjust Stick speed & Rumble in Settings. Switching between gamepad and keyboard is automatic.",
                    480.0,
                    416.0,
                    14,
                    MUTED,
                    TextAlign::Center,
                    1.0,
                );
                layout_button_row(c, fonts, ms, 450, &[("Back", false, false, UiAction::Back)]);
            }
        }
        GameMode::Credits => {
            draw_title_claws(c, fonts, "Credits", "", 84.0);
            c.draw_text(fonts, "Game", 480.0, 152.0, 18, LIME, TextAlign::Center, 1.0);
            c.draw_text(fonts, "Design, code and floors by Rich Durham (Rust + SDL2 port)", 480.0, 178.0, 16, BODY, TextAlign::Center, 1.0);
            c.draw_text(fonts, "Art, music and sound effects", 480.0, 214.0, 18, LIME, TextAlign::Center, 1.0);
            c.draw_text(fonts, "Procedural pixel art & real-time pure-Rust audio synthesizer", 480.0, 240.0, 16, BODY, TextAlign::Center, 1.0);
            c.draw_text(fonts, "T. rex roar (CC BY 3.0)", 480.0, 276.0, 18, LIME, TextAlign::Center, 1.0);
            let r1 = Rect::new(310, 290, 340, 26);
            if ms.focus == ms.widgets.len() {
                c.stroke_rounded_rect(r1.x - 4, r1.y - 2, r1.w + 8, r1.h + 4, 8, 2, LIME);
            }
            c.draw_text(fonts, "BESTROFLMAN on FreeSound", 480.0, 303.0, 16, EGG, TextAlign::Center, 1.0);
            ms.widgets.push(UiWidget {
                rect: r1,
                action: UiAction::OpenUrl("https://freesound.org/people/BESTROFLMAN/sounds/212433/"),
                is_slider: false,
            });
            c.draw_text(fonts, "Lettering", 480.0, 340.0, 18, LIME, TextAlign::Center, 1.0);
            let r2 = Rect::new(310, 354, 340, 26);
            if ms.focus == ms.widgets.len() {
                c.stroke_rounded_rect(r2.x - 4, r2.y - 2, r2.w + 8, r2.h + 4, 8, 2, LIME);
            }
            c.draw_text(fonts, "Custom 16-bit Pixel Arcade Font", 480.0, 367.0, 16, EGG, TextAlign::Center, 1.0);
            ms.widgets.push(UiWidget {
                rect: r2,
                action: UiAction::OpenUrl("https://github.com/hafontia/Fredoka-One"),
                is_slider: false,
            });
            let r3 = Rect::new(310, 396, 340, 26);
            if ms.focus == ms.widgets.len() {
                c.stroke_rounded_rect(r3.x - 4, r3.y - 2, r3.w + 8, r3.h + 4, 8, 2, LIME);
            }
            c.draw_text(fonts, "Source on GitHub (MIT License)", 480.0, 409.0, 16, EGG, TextAlign::Center, 1.0);
            ms.widgets.push(UiWidget {
                rect: r3,
                action: UiAction::OpenUrl("https://github.com/richdurham/dino_doom"),
                is_slider: false,
            });
            layout_button_row(c, fonts, ms, 444, &[("Back", false, false, UiAction::Back)]);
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
            c.fill_rounded_rect(card.x, card.y, card.w, card.h, 12, rgba(13, 31, 24, 224));
            c.stroke_rounded_rect(card.x, card.y, card.w, card.h, 12, 2, rgba(247, 240, 221, 140));
            c.fill_rect(648, card.y + 18, 2, card.h - 36, rgba(255, 255, 255, 42));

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
                c.draw_text(fonts, "RANK", rcx, 162.0, 18, LIME, TextAlign::Center, 1.0);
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
                    c.fill_rounded_rect(706, 250, 120, 22, 11, rgba(0xff, 0xd2, 0x3f, (255.0 * pulse) as u8));
                    c.stroke_rounded_rect(706, 250, 120, 22, 11, 2, INK);
                    c.draw_text(fonts, "NEW BEST!", rcx, 261.0, 13, INK, TextAlign::Center, 1.0);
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
                    r.floor_best.min(shown_floor.max(0))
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
            } else if last {
                layout_button_row(c, fonts, ms, 446, &[("Play again", false, false, UiAction::ToTitle)]);
            } else {
                layout_button_row(c, fonts, ms, 446, &[("Next floor", false, false, UiAction::NextFloor)]);
            }
        }
        GameMode::Dead => {
            draw_title_claws(
                c,
                fonts,
                "Flat on your tail",
                "The dinos chased you off this floor.",
                172.0,
            );
            c.draw_text(
                fonts,
                "Nothing is lost — the floor starts fresh, with the score and roars you arrived with.",
                480.0,
                256.0,
                16,
                BODY,
                TextAlign::Center,
                1.0,
            );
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
        _ => {}
    }

    if !ms.widgets.is_empty() && ms.focus >= ms.widgets.len() {
        ms.focus = 0;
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
