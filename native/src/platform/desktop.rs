use std::collections::HashMap;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use sdl2::audio::{AudioCallback, AudioSpecDesired};
use sdl2::controller::{Axis, Button, GameController};
use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::{Keycode, Mod};
use sdl2::mouse::MouseButton;
use sdl2::pixels::PixelFormatEnum;
use sdl2::rect::Rect as SdlRect;
use sdl2::video::FullscreenType;

use crate::assets::{decode_roar_mp3, ArtBank};
use crate::audio::AudioEngine;
use crate::constants::{
    PAD_LOOK_DEAD, PAD_MOVE_DEAD, RH, RW, SENS,
};
use crate::events::AudioEvent;
use crate::levels::load_factory_levels;
use crate::math::clamp;
use crate::render::{camera, render_world, TitleShowcase};
use crate::storage::{load_custom_levels, load_settings, BindAction};
use crate::ui::editor::{
    draw_editor, EditorAction, EditorConfirm, EditorFocus, EditorState, EditorTextEdit, EditorTool,
};
use crate::ui::hud::draw_hud;
use crate::ui::menus::{draw_menu, MenuState, UiAction};
use crate::ui::{Canvas, FontCache, Rect, UH, UW};
use crate::world::{AttackKind, GameMode, GameState};

struct SdlAudioCallback {
    engine: Arc<Mutex<AudioEngine>>,
    last_l: f32,
    last_r: f32,
    missed: bool,
    fade_in: u32,
}

impl AudioCallback for SdlAudioCallback {
    type Channel = f32;

    fn callback(&mut self, out: &mut [f32]) {
        if let Ok(mut eng) = self.engine.try_lock() {
            eng.render_interleaved(out);
            if self.missed {
                self.missed = false;
                self.fade_in = 64;
            }
            if self.fade_in > 0 {
                for frame in out.chunks_exact_mut(2) {
                    if self.fade_in == 0 {
                        break;
                    }
                    let g = (65 - self.fade_in) as f32 / 64.0;
                    frame[0] *= g;
                    frame[1] *= g;
                    self.fade_in -= 1;
                }
            }
            if out.len() >= 2 {
                self.last_l = out[out.len() - 2];
                self.last_r = out[out.len() - 1];
            }
        } else {
            self.missed = true;
            for frame in out.chunks_exact_mut(2) {
                self.last_l *= 0.985;
                self.last_r *= 0.985;
                frame[0] = self.last_l;
                frame[1] = self.last_r;
            }
        }
    }
}

fn open_url(url: &str) {
    if !crate::updater::is_safe_https_url(url) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

fn map_to_ui(win_w: u32, win_h: u32, mx: i32, my: i32) -> (i32, i32) {
    let win_w = win_w.max(1);
    let win_h = win_h.max(1);
    let scale = (win_w as f32 / UW as f32).min(win_h as f32 / UH as f32);
    let dst_w = UW as f32 * scale;
    let dst_h = UH as f32 * scale;
    let ox = (win_w as f32 - dst_w) * 0.5;
    let oy = (win_h as f32 - dst_h) * 0.5;
    let ux = ((mx as f32 - ox) / scale) as i32;
    let uy = ((my as f32 - oy) / scale) as i32;
    (ux, uy)
}

fn sync_mouse_capture(
    sdl: &sdl2::Sdl,
    window: &mut sdl2::video::Window,
    want_rel: bool,
    has_focus: bool,
    rel_mouse: &mut bool,
    skip_rel_motion: &mut bool,
) {
    let want_effective = want_rel && has_focus;
    let cur_rel = sdl.mouse().relative_mouse_mode();
    if want_effective != *rel_mouse || cur_rel != want_effective {
        let was_rel = *rel_mouse || cur_rel;
        sdl.mouse().set_relative_mouse_mode(want_effective);
        let actual_rel = sdl.mouse().relative_mouse_mode();
        *rel_mouse = actual_rel;
        sdl.mouse().show_cursor(!actual_rel);
        window.set_grab(false);
        if actual_rel && !was_rel {
            *skip_rel_motion = true;
        } else if !actual_rel && was_rel && has_focus {
            let (w, h) = window.size();
            sdl.mouse().warp_mouse_in_window(window, (w / 2) as i32, (h / 2) as i32);
        }
    }
}

fn apply_slider_at(gs: &mut GameState, w: &crate::ui::menus::UiWidget, ux: i32) {
    let t = ((ux - w.rect.x - 10) as f32 / (w.rect.w - 20).max(1) as f32).clamp(0.0, 1.0);
    match w.action {
        UiAction::AdjustLook(_) => gs.set.sens = clamp((0.3 + t * 3.1) * SENS, 0.0008, 0.009),
        UiAction::AdjustStick(_) => gs.set.pad_sens = clamp(0.3 + t * 2.2, 0.3, 2.5),
        UiAction::AdjustBehindDist(_) => {
            let d = clamp(
                crate::constants::BEHIND_BACK_MIN
                    + t * (crate::constants::BEHIND_BACK_MAX - crate::constants::BEHIND_BACK_MIN),
                crate::constants::BEHIND_BACK_MIN,
                crate::constants::BEHIND_BACK_MAX,
            );
            gs.set.behind_dist = d;
            gs.player.desired_back = d;
            gs.player.cam_back = if matches!(
                gs.set.behind_cam_mode,
                crate::storage::BehindCamMode::Translucent
                    | crate::storage::BehindCamMode::Peephole
            ) {
                d
            } else {
                gs.player.cam_back.min(d)
            };
        }
        UiAction::AdjustMusicVol(_) => {
            gs.set.music_vol = t;
            gs.set.music = true;
        }
        UiAction::AdjustSfxVol(_) => gs.set.sfx_vol = t,
        _ => {}
    }
    gs.save_set();
}

fn letterbox_rect(win_w: u32, win_h: u32) -> SdlRect {
    let scale = (win_w as f32 / UW as f32).min(win_h as f32 / UH as f32);
    let dst_w = (UW as f32 * scale).round().max(1.0) as u32;
    let dst_h = (UH as f32 * scale).round().max(1.0) as u32;
    let ox = ((win_w as i32) - (dst_w as i32)) / 2;
    let oy = ((win_h as i32) - (dst_h as i32)) / 2;
    SdlRect::new(ox, oy, dst_w, dst_h)
}

fn pad_stick(x: f32, y: f32, dead: f32) -> (f32, f32) {
    let m = x.hypot(y);
    if m <= dead {
        return (0.0, 0.0);
    }
    let k = ((m - dead) / (1.0 - dead)).min(1.0) / m;
    (x * k, y * k)
}

pub fn keycode_to_name(kc: Keycode) -> Option<String> {
    let s = match kc {
        Keycode::A => "A",
        Keycode::B => "B",
        Keycode::C => "C",
        Keycode::D => "D",
        Keycode::E => "E",
        Keycode::F => "F",
        Keycode::G => "G",
        Keycode::H => "H",
        Keycode::I => "I",
        Keycode::J => "J",
        Keycode::K => "K",
        Keycode::L => "L",
        Keycode::M => "M",
        Keycode::N => "N",
        Keycode::O => "O",
        Keycode::P => "P",
        Keycode::Q => "Q",
        Keycode::R => "R",
        Keycode::S => "S",
        Keycode::T => "T",
        Keycode::U => "U",
        Keycode::V => "V",
        Keycode::W => "W",
        Keycode::X => "X",
        Keycode::Y => "Y",
        Keycode::Z => "Z",
        Keycode::Num0 => "0",
        Keycode::Num1 => "1",
        Keycode::Num2 => "2",
        Keycode::Num3 => "3",
        Keycode::Num4 => "4",
        Keycode::Num5 => "5",
        Keycode::Num6 => "6",
        Keycode::Num7 => "7",
        Keycode::Num8 => "8",
        Keycode::Num9 => "9",
        Keycode::Space => "Space",
        Keycode::Return => "Return",
        Keycode::Tab => "Tab",
        Keycode::Backspace => "Backspace",
        Keycode::Delete => "Delete",
        Keycode::Insert => "Insert",
        Keycode::Home => "Home",
        Keycode::End => "End",
        Keycode::PageUp => "PageUp",
        Keycode::PageDown => "PageDown",
        Keycode::Up => "Up",
        Keycode::Down => "Down",
        Keycode::Left => "Left",
        Keycode::Right => "Right",
        Keycode::LShift | Keycode::RShift => "Shift",
        Keycode::LCtrl => "LCtrl",
        Keycode::RCtrl => "RCtrl",
        Keycode::LAlt => "LAlt",
        Keycode::RAlt => "RAlt",
        Keycode::Minus => "Minus",
        Keycode::Equals => "Equals",
        Keycode::LeftBracket => "LeftBracket",
        Keycode::RightBracket => "RightBracket",
        Keycode::Backslash => "Backslash",
        Keycode::Semicolon => "Semicolon",
        Keycode::Quote => "Quote",
        Keycode::Comma => "Comma",
        Keycode::Period => "Period",
        Keycode::Slash => "Slash",
        Keycode::Backquote => "Backquote",
        Keycode::F1 => "F1",
        Keycode::F2 => "F2",
        Keycode::F3 => "F3",
        Keycode::F4 => "F4",
        Keycode::F5 => "F5",
        Keycode::F6 => "F6",
        Keycode::F7 => "F7",
        Keycode::F8 => "F8",
        Keycode::F9 => "F9",
        Keycode::F10 => "F10",
        Keycode::F12 => "F12",
        _ => return None,
    };
    Some(s.to_string())
}

pub fn name_to_keycode(name: &str) -> Option<Keycode> {
    let kc = match name {
        "A" | "a" => Keycode::A,
        "B" | "b" => Keycode::B,
        "C" | "c" => Keycode::C,
        "D" | "d" => Keycode::D,
        "E" | "e" => Keycode::E,
        "F" | "f" => Keycode::F,
        "G" | "g" => Keycode::G,
        "H" | "h" => Keycode::H,
        "I" | "i" => Keycode::I,
        "J" | "j" => Keycode::J,
        "K" | "k" => Keycode::K,
        "L" | "l" => Keycode::L,
        "M" | "m" => Keycode::M,
        "N" | "n" => Keycode::N,
        "O" | "o" => Keycode::O,
        "P" | "p" => Keycode::P,
        "Q" | "q" => Keycode::Q,
        "R" | "r" => Keycode::R,
        "S" | "s" => Keycode::S,
        "T" | "t" => Keycode::T,
        "U" | "u" => Keycode::U,
        "V" | "v" => Keycode::V,
        "W" | "w" => Keycode::W,
        "X" | "x" => Keycode::X,
        "Y" | "y" => Keycode::Y,
        "Z" | "z" => Keycode::Z,
        "0" => Keycode::Num0,
        "1" => Keycode::Num1,
        "2" => Keycode::Num2,
        "3" => Keycode::Num3,
        "4" => Keycode::Num4,
        "5" => Keycode::Num5,
        "6" => Keycode::Num6,
        "7" => Keycode::Num7,
        "8" => Keycode::Num8,
        "9" => Keycode::Num9,
        "Space" => Keycode::Space,
        "Return" => Keycode::Return,
        "Tab" => Keycode::Tab,
        "Backspace" => Keycode::Backspace,
        "Delete" => Keycode::Delete,
        "Insert" => Keycode::Insert,
        "Home" => Keycode::Home,
        "End" => Keycode::End,
        "PageUp" => Keycode::PageUp,
        "PageDown" => Keycode::PageDown,
        "Up" => Keycode::Up,
        "Down" => Keycode::Down,
        "Left" => Keycode::Left,
        "Right" => Keycode::Right,
        "Shift" | "LShift" => Keycode::LShift,
        "RShift" => Keycode::RShift,
        "LCtrl" => Keycode::LCtrl,
        "RCtrl" => Keycode::RCtrl,
        "LAlt" => Keycode::LAlt,
        "RAlt" => Keycode::RAlt,
        "Minus" => Keycode::Minus,
        "Equals" => Keycode::Equals,
        "LeftBracket" => Keycode::LeftBracket,
        "RightBracket" => Keycode::RightBracket,
        "Backslash" => Keycode::Backslash,
        "Semicolon" => Keycode::Semicolon,
        "Quote" => Keycode::Quote,
        "Comma" => Keycode::Comma,
        "Period" => Keycode::Period,
        "Slash" => Keycode::Slash,
        "Backquote" => Keycode::Backquote,
        "F1" => Keycode::F1,
        "F2" => Keycode::F2,
        "F3" => Keycode::F3,
        "F4" => Keycode::F4,
        "F5" => Keycode::F5,
        "F6" => Keycode::F6,
        "F7" => Keycode::F7,
        "F8" => Keycode::F8,
        "F9" => Keycode::F9,
        "F10" => Keycode::F10,
        "F12" => Keycode::F12,
        _ => return None,
    };
    Some(kc)
}

fn action_keycode(gs: &GameState, a: BindAction) -> Option<Keycode> {
    name_to_keycode(gs.set.keys.get(a))
}

fn key_matches(gs: &GameState, a: BindAction, kc: Keycode) -> bool {
    let bound = gs.set.keys.get(a);
    if bound.eq_ignore_ascii_case("Shift")
        || bound.eq_ignore_ascii_case("LShift")
        || bound.eq_ignore_ascii_case("RShift")
    {
        matches!(kc, Keycode::LShift | Keycode::RShift)
    } else {
        action_keycode(gs, a) == Some(kc)
    }
}

fn menu_step_dir(
    gs: &mut GameState,
    ms: &mut MenuState,
    ed: &mut EditorState,
    window: &mut sdl2::video::Window,
    updater: &crate::updater::UpdaterHandle,
    dir: i8,
) {
    match dir {
        1 | 2 => {
            let prev = ms.focus;
            ms.focus = crate::ui::menus::spatial_menu_move(&ms.widgets, ms.focus, dir);
            if ms.focus != prev {
                gs.push_sfx(crate::events::SfxKind::UiMove);
            }
        }
        3 | 4 => {
            let sign = if dir == 3 { -1.0 } else { 1.0 };
            let adjusted = if gs.mode == GameMode::Settings {
                ms.widgets.get(ms.focus).and_then(|w| {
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
                apply_menu_action(gs, ms, ed, window, updater, a);
            } else {
                let prev = ms.focus;
                ms.focus = crate::ui::menus::spatial_menu_move(&ms.widgets, ms.focus, dir);
                if ms.focus != prev {
                    gs.push_sfx(crate::events::SfxKind::UiMove);
                }
            }
        }
        _ => {}
    }
}

fn run_editor_action(
    gs: &mut GameState,
    ed: &mut EditorState,
    video: &sdl2::VideoSubsystem,
    action: EditorAction,
    ux_opt: Option<(i32, Rect)>,
    from_key_or_pad: bool,
) {
    match action {
        EditorAction::ExportJson => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            ed.open_export_modal(gs);
            match video.clipboard().set_clipboard_text(&ed.export_code) {
                Ok(()) => {
                    ed.modal_status = "Copied share code to clipboard!".to_string();
                    ed.modal_status_ok = true;
                }
                Err(_) => {
                    ed.modal_status = "Could not copy automatically — copy manually from code box.".to_string();
                    ed.modal_status_ok = false;
                }
            }
        }
        EditorAction::CopyShareCode => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            match video.clipboard().set_clipboard_text(&ed.export_code) {
                Ok(()) => {
                    ed.modal_status = "Copied share code to clipboard!".to_string();
                    ed.modal_status_ok = true;
                }
                Err(_) => {
                    ed.modal_status = "Clipboard unavailable.".to_string();
                    ed.modal_status_ok = false;
                }
            }
        }
        EditorAction::CopyShareUrl => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            match video.clipboard().set_clipboard_text(&ed.export_url) {
                Ok(()) => {
                    ed.modal_status = "Copied playable web link to clipboard!".to_string();
                    ed.modal_status_ok = true;
                }
                Err(_) => {
                    ed.modal_status = "Clipboard unavailable.".to_string();
                    ed.modal_status_ok = false;
                }
            }
        }
        EditorAction::CopyShareJson => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            let json = ed.export_to_disk(gs);
            match video.clipboard().set_clipboard_text(&json) {
                Ok(()) => {
                    ed.modal_status = "Copied full JSON & saved backup to disk!".to_string();
                    ed.modal_status_ok = true;
                }
                Err(_) => {
                    ed.modal_status = "Saved backup JSON to disk (clipboard unavailable).".to_string();
                    ed.modal_status_ok = true;
                }
            }
        }
        EditorAction::ImportJson => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            ed.open_import_modal();
        }
        EditorAction::PasteImportCode => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            match video.clipboard().clipboard_text() {
                Ok(txt) if !txt.trim().is_empty() => {
                    ed.set_import_text(&txt);
                }
                Ok(_) => {
                    ed.modal_status = "Clipboard is empty.".to_string();
                    ed.modal_status_ok = false;
                }
                Err(_) => {
                    ed.modal_status = "Could not read clipboard.".to_string();
                    ed.modal_status_ok = false;
                }
            }
        }
        EditorAction::ConfirmImportCode => {
            let ok = ed.confirm_import_modal(gs);
            gs.push_sfx(if ok {
                crate::events::SfxKind::UiConfirm
            } else {
                crate::events::SfxKind::UiBack
            });
        }
        EditorAction::CloseModal => {
            gs.push_sfx(crate::events::SfxKind::UiBack);
            ed.close_modal();
        }
        EditorAction::AdjustCeilH(v) => {
            if let Some((ux, rect)) = ux_opt {
                let t = ((ux - rect.x) as f32 / rect.w.max(1) as f32).clamp(0.0, 1.0);
                ed.apply_action(gs, EditorAction::AdjustCeilH(1.0 + t * 3.0));
            } else {
                gs.push_sfx(crate::events::SfxKind::UiMove);
                ed.apply_action(gs, EditorAction::AdjustCeilH(v + 0.25));
            }
        }
        EditorAction::SelectTile(ch) => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            ed.apply_action(gs, EditorAction::SelectTile(ch));
            if from_key_or_pad {
                ed.focus = EditorFocus::Grid;
            }
        }
        EditorAction::SelectFloorPaint(ch) => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            ed.apply_action(gs, EditorAction::SelectFloorPaint(ch));
            if from_key_or_pad {
                ed.focus = EditorFocus::Grid;
            }
        }
        EditorAction::Close | EditorAction::CancelConfirm => {
            gs.push_sfx(crate::events::SfxKind::UiBack);
            ed.apply_action(gs, action);
        }
        EditorAction::Paint { .. } => ed.apply_action(gs, action),
        other => {
            gs.push_sfx(crate::events::SfxKind::UiConfirm);
            ed.apply_action(gs, other);
        }
    }
}

fn step_editor_dir(
    gs: &mut GameState,
    ed: &mut EditorState,
    dir: i8,
    paint_held: bool,
    erase_held: bool,
) {
    if ed.has_blocking_overlay() {
        if ed.confirm != EditorConfirm::None && (dir == 3 || dir == 4) {
            ed.confirm_yes = !ed.confirm_yes;
            gs.push_sfx(crate::events::SfxKind::UiMove);
        }
        return;
    }
    match ed.focus {
        EditorFocus::Grid => {
            ed.move_cursor(dir);
            let (cx, cy) = ed.cursor;
            if paint_held {
                let ch = ed.effective_paint_char(false);
                ed.paint_cell(gs, cx, cy, ch);
            } else if erase_held {
                ed.paint_cell(gs, cx, cy, '.');
            }
        }
        EditorFocus::Ui => {
            if dir == 3 || dir == 4 {
                if let Some(hb) = ed.hitboxes.get(ed.ui_focus) {
                    if let EditorAction::AdjustCeilH(v) = hb.action {
                        let delta = if dir == 3 { -0.1 } else { 0.1 };
                        ed.apply_action(gs, EditorAction::AdjustCeilH(v + delta));
                        gs.push_sfx(crate::events::SfxKind::UiMove);
                        return;
                    }
                }
            }
            let prev = ed.ui_focus;
            ed.move_ui_focus(dir);
            if ed.ui_focus != prev {
                gs.push_sfx(crate::events::SfxKind::UiMove);
            }
        }
    }
}

fn apply_menu_action(
    gs: &mut GameState,
    ms: &mut MenuState,
    ed: &mut EditorState,
    window: &mut sdl2::video::Window,
    updater: &crate::updater::UpdaterHandle,
    action: UiAction,
) {
    match &action {
        UiAction::PressStart | UiAction::OpenUrl(_) | UiAction::Quit => {}
        UiAction::Back | UiAction::ToTitle => gs.push_sfx(crate::events::SfxKind::UiBack),
        UiAction::AdjustLook(_)
        | UiAction::AdjustStick(_)
        | UiAction::AdjustBehindDist(_)
        | UiAction::AdjustMusicVol(_)
        | UiAction::AdjustSfxVol(_) => gs.push_sfx(crate::events::SfxKind::UiMove),
        _ => gs.push_sfx(crate::events::SfxKind::UiConfirm),
    }
    match action {
        UiAction::PressStart => {
            gs.push_sfx(crate::events::SfxKind::Roar);
            if gs.shared_level.is_some() && !gs.shared_prompted {
                gs.shared_prompted = true;
                gs.mode = GameMode::SharedPreview;
            } else {
                gs.mode = GameMode::Title;
            }
            ms.focus = 0;
        }
        UiAction::Continue => {
            ms.back_stack.clear();
            ms.rebinding = None;
            gs.continue_game();
        }
        UiAction::NewGame(easy) => {
            if gs.set.run.is_some() {
                ms.pending_easy = easy;
                gs.mode = GameMode::ConfirmNew;
                ms.focus = 0;
            } else {
                ms.back_stack.clear();
                ms.rebinding = None;
                gs.start_game(easy);
            }
        }
        UiAction::StartGame(easy) => {
            ms.back_stack.clear();
            ms.rebinding = None;
            gs.start_game(easy);
        }
        UiAction::OpenEditor(floor_idx) => {
            ms.rebinding = None;
            ed.open(gs, floor_idx);
        }
        UiAction::OpenSettings => {
            ms.back_stack.push(gs.mode);
            ms.rebinding = None;
            gs.mode = GameMode::Settings;
            ms.focus = 0;
        }
        UiAction::OpenControls => {
            ms.back_stack.push(gs.mode);
            ms.controls_pad_tab = gs.pad_on;
            ms.rebinding = None;
            gs.mode = GameMode::Controls;
            ms.focus = 0;
        }
        UiAction::ControlsTab(pad) => {
            ms.controls_pad_tab = pad;
            ms.rebinding = None;
            ms.focus = if pad { 1 } else { 0 };
        }
        UiAction::StartRebind(act) => {
            ms.rebinding = Some(act);
        }
        UiAction::ResetBindings => {
            gs.set.keys.reset_defaults();
            gs.save_set();
            ms.rebinding = None;
        }
        UiAction::OpenCredits => {
            ms.back_stack.push(gs.mode);
            ms.rebinding = None;
            gs.mode = GameMode::Credits;
            ms.focus = 0;
        }
        UiAction::OpenUpdate => {
            ms.back_stack.push(gs.mode);
            ms.rebinding = None;
            gs.mode = GameMode::Update;
            ms.focus = 0;
            if matches!(gs.update_status, crate::updater::UpdateStatus::Idle) {
                updater.check(false);
            }
        }
        UiAction::CheckUpdates => {
            updater.check(false);
        }
        UiAction::InstallUpdate => {
            if let crate::updater::UpdateStatus::Available(info) = gs.update_status.clone() {
                updater.install(info);
            }
        }
        UiAction::OpenReleasePage => {
            let url = match &gs.update_status {
                crate::updater::UpdateStatus::Available(info) => info.html_url.as_str(),
                _ => crate::updater::RELEASES_PAGE_URL,
            };
            open_url(url);
        }
        UiAction::ToggleCheckUpdates => {
            gs.set.check_updates = !gs.set.check_updates;
            gs.save_set();
        }
        UiAction::Back => {
            gs.save_set();
            ms.rebinding = None;
            gs.mode = ms.back_stack.pop().unwrap_or(GameMode::Title);
            ms.focus = 0;
        }
        UiAction::Resume => {
            ms.back_stack.clear();
            ms.rebinding = None;
            gs.mode = GameMode::Play;
            gs.status_sub = None;
        }
        UiAction::RestartFloor => {
            gs.load_level(gs.cur_level, true);
        }
        UiAction::ToggleMusic => gs.toggle_music(),
        UiAction::ToggleBehind => {
            gs.toggle_view();
            if !gs.set.behind && ms.widgets.len() > 5 && ms.focus >= ms.widgets.len() - 5 {
                ms.focus = ms.focus.saturating_sub(5);
            }
        }
        UiAction::SetBehindCamMode(mode) => {
            gs.set.behind_cam_mode = mode;
            gs.sync_cam_opts();
            gs.save_set();
        }
        UiAction::ToggleInvert => {
            gs.set.invert = !gs.set.invert;
            gs.save_set();
        }
        UiAction::ToggleRumble => {
            gs.set.rumble = !gs.set.rumble;
            gs.save_set();
            gs.push_rumble(0.35, 0.75, 250);
        }
        UiAction::ToggleFullscreen => {
            gs.set.fullscreen = !gs.set.fullscreen;
            let ft = if gs.set.fullscreen {
                FullscreenType::Desktop
            } else {
                FullscreenType::Off
            };
            let _ = window.set_fullscreen(ft);
            gs.save_set();
        }
        UiAction::AdjustLook(delta) => {
            gs.set.sens = clamp(gs.set.sens + delta * SENS, 0.0008, 0.009);
            gs.save_set();
        }
        UiAction::AdjustStick(delta) => {
            gs.set.pad_sens = clamp(gs.set.pad_sens + delta, 0.3, 2.5);
            gs.save_set();
        }
        UiAction::AdjustBehindDist(delta) => {
            gs.set.behind_dist = clamp(
                gs.set.behind_dist + delta,
                crate::constants::BEHIND_BACK_MIN,
                crate::constants::BEHIND_BACK_MAX,
            );
            gs.player.desired_back = gs.set.behind_dist;
            gs.player.cam_back = gs.set.behind_dist;
            gs.save_set();
        }
        UiAction::AdjustMusicVol(delta) => {
            gs.set.music_vol = clamp(gs.set.music_vol + delta, 0.0, 1.0);
            gs.set.music = true;
            gs.save_set();
        }
        UiAction::AdjustSfxVol(delta) => {
            gs.set.sfx_vol = clamp(gs.set.sfx_vol + delta, 0.0, 1.0);
            gs.save_set();
        }
        UiAction::NextFloor => {
            let next = (gs.cur_level + 1).min(gs.levels.len().saturating_sub(1));
            gs.load_level(next, false);
        }
        UiAction::OpenFloorSelect => {
            ms.back_stack.push(gs.mode);
            ms.rebinding = None;
            gs.mode = GameMode::FloorSelect;
            ms.focus = 0;
        }
        UiAction::PlayFloorSelect(idx) => {
            ms.back_stack.clear();
            ms.rebinding = None;
            gs.start_floor_select(idx);
        }
        UiAction::OpenVictory => {
            ms.back_stack.clear();
            ms.rebinding = None;
            gs.mode = GameMode::Victory;
            ms.focus = 0;
        }
        UiAction::OpenSharedPreview => {
            ms.back_stack.clear();
            ms.rebinding = None;
            gs.mode = GameMode::SharedPreview;
            ms.focus = 0;
        }
        UiAction::PlaySharedLevel => {
            ms.back_stack.clear();
            ms.rebinding = None;
            gs.start_shared_level();
        }
        UiAction::ImportSharedToEditor => {
            ms.back_stack.clear();
            ms.rebinding = None;
            if let Some(lvl) = gs.shared_level.clone() {
                gs.levels[0] = lvl;
                ed.open(gs, 0);
                ed.save_current(gs);
                ed.note = format!("Loaded shared floor \"{}\" into Floor 1.", gs.levels[0].name);
            }
        }
        UiAction::ToTitle => {
            ms.back_stack.clear();
            ms.rebinding = None;
            gs.mode = GameMode::Title;
            gs.status_sub = None;
            ms.focus = 0;
        }
        UiAction::BackToEditor => {
            ed.open(gs, gs.cur_level);
        }
        UiAction::OpenUrl(url) => open_url(url),
        UiAction::Quit => {
            gs.should_quit = true;
        }
    }
}

pub fn run_headless_smoke() -> Result<(), String> {
    let art = ArtBank::load_embedded()?;
    let (roar, sr) = decode_roar_mp3()?;
    let mut fonts = FontCache::new();
    let mut audio = AudioEngine::new(roar, sr);
    let mut gs = GameState::new(load_factory_levels(), Default::default(), 1337);
    gs.persist_saves = false;
    gs.load_level(0, false);

    let mut world_buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    let mut ui_cv = Canvas::new(UW, UH);
    for _ in 0..120 {
        gs.input.fwd = 0.6;
        gs.update(1.0 / 60.0);
        audio.sync_from_game(&mut gs, 1.0 / 60.0);
        let _ = audio.render_samples(735);
    }
    if let Some(ref w) = gs.world {
        let cam = camera(&gs.player, w, gs.roar_fx);
        render_world(w, &gs.player, &cam, &art, (&mut world_buf[..]).try_into().unwrap(), &mut zbuf);
        ui_cv.blit_world_2x((&world_buf[..]).try_into().unwrap());
        draw_hud(&mut ui_cv, &mut fonts, &art, &gs);
    }
    Ok(())
}

pub fn run_app() -> Result<(), String> {
    let art = ArtBank::load_embedded()?;
    let (roar, roar_sr) = decode_roar_mp3()?;
    let mut fonts = FontCache::new();

    let factory = load_factory_levels();
    let mut set = load_settings(factory.len(), 3);
    set.sanitize(factory.len(), 3);
    let mut gs = GameState::new(factory.clone(), set, 0x5EED_1234);
    load_custom_levels(&mut gs.levels, &gs.factory_levels);

    let sdl = sdl2::init().map_err(|e| format!("SDL2 init: {e}"))?;
    let video = sdl.video().map_err(|e| format!("SDL2 video: {e}"))?;
    let audio_sub = sdl.audio().map_err(|e| format!("SDL2 audio: {e}"))?;
    let ctrl_sub = sdl.game_controller().map_err(|e| format!("SDL2 controller: {e}"))?;

    let mut win_builder = video.window("Rex Rumble", 1280, 720);
    win_builder.position_centered().resizable().allow_highdpi();
    if gs.set.fullscreen {
        win_builder.fullscreen_desktop();
    }
    let mut window = win_builder.build().map_err(|e| format!("window: {e}"))?;
    if let Some(icon) = crate::assets::load_app_icon().or_else(|| art.icons.get("egg").cloned()) {
        let mut icon_bytes: Vec<u8> = icon.px.iter().flat_map(|p| p.to_le_bytes()).collect();
        if let Ok(surf) = sdl2::surface::Surface::from_data(
            &mut icon_bytes,
            icon.w as u32,
            icon.h as u32,
            (icon.w * 4) as u32,
            PixelFormatEnum::ABGR8888,
        ) {
            window.set_icon(&surf);
        };
    }
    let mut canvas = window
        .into_canvas()
        .accelerated()
        .present_vsync()
        .build()
        .map_err(|e| format!("canvas: {e}"))?;
    let tex_creator = canvas.texture_creator();
    let mut screen_tex = tex_creator
        .create_texture_streaming(PixelFormatEnum::ABGR8888, UW as u32, UH as u32)
        .map_err(|e| format!("texture: {e}"))?;

    let audio_engine = Arc::new(Mutex::new(AudioEngine::new(roar, roar_sr)));
    let spec = AudioSpecDesired {
        freq: Some(44100),
        channels: Some(2),
        samples: Some(1024),
    };
    let _audio_dev = audio_sub
        .open_playback(None, &spec, |_| SdlAudioCallback {
            engine: Arc::clone(&audio_engine),
            last_l: 0.0,
            last_r: 0.0,
            missed: false,
            fade_in: 0,
        })
        .ok();
    if let Some(ref dev) = _audio_dev {
        dev.resume();
    }

    let mut controllers: HashMap<u32, GameController> = HashMap::new();
    let mut active_pad: Option<u32> = None;
    for i in 0..ctrl_sub.num_joysticks().unwrap_or(0) {
        if ctrl_sub.is_game_controller(i) {
            if let Ok(c) = ctrl_sub.open(i) {
                let id = c.instance_id();
                active_pad = Some(id);
                controllers.insert(id, c);
            }
        }
    }
    gs.pad_connected = !controllers.is_empty();
    gs.pad_name = active_pad.and_then(|id| controllers.get(&id)).map(|c| c.name());

    let mut event_pump = sdl.event_pump().map_err(|e| format!("events: {e}"))?;
    let mut world_buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    let mut ui_cv = Canvas::new(UW, UH);
    let mut frozen_bg = vec![0u32; UW * UH];
    let mut title_bg = TitleShowcase::new(&factory[0]);
    let mut ms = MenuState::default();
    let mut ed = EditorState::default();
    let mut held_keys: HashMap<Keycode, bool> = HashMap::new();
    let mut rel_mouse = false;
    let mut has_focus = true;
    let mut skip_rel_motion = false;
    let mut dragging_slider: Option<usize> = None;
    let mut last = Instant::now();
    let mut frozen = false;
    let mut last_mode = gs.mode;
    let mut lt_was = false;
    let mut rt_was = false;
    let mut pad_menu_dir: i8 = 0;
    let mut pad_menu_repeat: f32 = 0.0;
    let mut ed_dir: i8 = 0;
    let mut ed_repeat: f32 = 0.0;

    crate::updater::cleanup_old_artifacts();
    let updater = crate::updater::UpdaterHandle::new();
    if gs.set.check_updates {
        updater.check(true);
    }

    video.text_input().stop();
    sdl.mouse().set_relative_mouse_mode(false);
    sdl.mouse().show_cursor(true);
    canvas.window_mut().set_grab(false);

    'running: loop {
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;
        ms.time += dt;
        gs.clear_wait = (gs.clear_wait - dt).max(0.0);
        let dismiss_blocked = matches!(gs.mode, GameMode::Clear | GameMode::Dead) && gs.clear_wait > 0.0;

        let (win_w, win_h) = canvas.window().size();
        let (out_w, out_h) = canvas.output_size().unwrap_or((win_w, win_h));

        // Ensure relative mouse mode and cursor visibility match Play mode
        sync_mouse_capture(
            &sdl,
            canvas.window_mut(),
            gs.mode == GameMode::Play,
            has_focus,
            &mut rel_mouse,
            &mut skip_rel_motion,
        );
        if gs.mode != GameMode::Settings {
            dragging_slider = None;
        }

        // Toggle text input for editor text fields
        if gs.mode == GameMode::Editor && ed.is_text_editing() {
            if !video.text_input().is_active() {
                video.text_input().start();
            }
        } else if video.text_input().is_active() {
            video.text_input().stop();
        }

        for event in event_pump.poll_iter() {
            match event {
                Event::Quit { .. } => break 'running,
                Event::Window {
                    win_event: WindowEvent::FocusLost | WindowEvent::Minimized | WindowEvent::Hidden,
                    ..
                } => {
                    has_focus = false;
                    held_keys.clear();
                    dragging_slider = None;
                    lt_was = false;
                    rt_was = false;
                    ed_dir = 0;
                    pad_menu_dir = 0;
                    ed.end_stroke(&mut gs);
                    if gs.mode == GameMode::Play {
                        gs.mode = GameMode::Paused;
                        ms.focus = 0;
                    }
                }
                Event::Window {
                    win_event: WindowEvent::FocusGained | WindowEvent::Restored,
                    ..
                } => {
                    has_focus = true;
                }
                Event::Window { win_event: WindowEvent::Resized(_, _), .. } => {
                    frozen = false;
                }
                Event::ControllerDeviceAdded { which, .. } => {
                    if let Ok(c) = ctrl_sub.open(which) {
                        let id = c.instance_id();
                        active_pad = Some(id);
                        controllers.insert(id, c);
                    }
                    gs.pad_connected = !controllers.is_empty();
                    gs.pad_name = active_pad.and_then(|id| controllers.get(&id)).map(|c| c.name());
                }
                Event::ControllerDeviceRemoved { which, .. } => {
                    controllers.remove(&which);
                    if active_pad == Some(which) {
                        active_pad = controllers.keys().next().copied();
                        if active_pad.is_none() && gs.pad_on && gs.mode == GameMode::Play {
                            gs.mode = GameMode::Paused;
                            ms.focus = 0;
                            ed.end_stroke(&mut gs);
                            gs.status_sub = Some("Your controller disconnected.".to_string());
                        }
                    }
                    gs.pad_connected = !controllers.is_empty();
                    gs.pad_name = active_pad.and_then(|id| controllers.get(&id)).map(|c| c.name());
                }
                Event::ControllerButtonDown { which, button, .. } => {
                    if !has_focus {
                        continue;
                    }
                    active_pad = Some(which);
                    gs.pad_on = true;
                    gs.pad_seen = true;
                    match gs.mode {
                        GameMode::Press => apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::PressStart),
                        GameMode::Play => match button {
                            Button::A | Button::LeftShoulder => crate::combat::attack(&mut gs, AttackKind::Bite),
                            Button::X | Button::RightShoulder => crate::combat::attack(&mut gs, AttackKind::Claw),
                            Button::Y => crate::combat::do_roar(&mut gs),
                            Button::Back => gs.toggle_music(),
                            Button::Start => { gs.mode = GameMode::Paused; ms.focus = 0; }
                            Button::LeftStick => gs.toggle_view(),
                            Button::RightStick => gs.input.pitch_center = true,
                            _ => {}
                        },
                        GameMode::Editor => {
                            if ed.modal != crate::ui::editor::EditorModal::None {
                                if matches!(button, Button::B | Button::Start) {
                                    gs.push_sfx(crate::events::SfxKind::UiBack);
                                    ed.close_modal();
                                }
                            } else if ed.confirm != EditorConfirm::None {
                                match button {
                                    Button::DPadLeft | Button::DPadRight => {
                                        ed.confirm_yes = !ed.confirm_yes;
                                        gs.push_sfx(crate::events::SfxKind::UiMove);
                                    }
                                    Button::A | Button::Start => {
                                        let act = match (ed.confirm_yes, ed.confirm) {
                                            (true, EditorConfirm::Reset) => EditorAction::ConfirmReset,
                                            (true, EditorConfirm::PlaytestWithErrors) => EditorAction::ConfirmPlaytest,
                                            (true, EditorConfirm::ShrinkSize) => EditorAction::ConfirmResize,
                                            _ => EditorAction::CancelConfirm,
                                        };
                                        let sfx = if matches!(act, EditorAction::CancelConfirm) {
                                            crate::events::SfxKind::UiBack
                                        } else {
                                            crate::events::SfxKind::UiConfirm
                                        };
                                        gs.push_sfx(sfx);
                                        ed.apply_action(&mut gs, act);
                                    }
                                    Button::B => {
                                        gs.push_sfx(crate::events::SfxKind::UiBack);
                                        ed.apply_action(&mut gs, EditorAction::CancelConfirm);
                                    }
                                    _ => {}
                                }
                            } else {
                                match button {
                                    Button::B => {
                                        if ed.focus == EditorFocus::Ui {
                                            ed.focus = EditorFocus::Grid;
                                            ed.text_edit = EditorTextEdit::None;
                                            gs.push_sfx(crate::events::SfxKind::UiMove);
                                        } else {
                                            gs.push_sfx(crate::events::SfxKind::UiBack);
                                            ed.close(&mut gs);
                                        }
                                    }
                                    Button::Y => {
                                        ed.toggle_focus();
                                        gs.push_sfx(crate::events::SfxKind::UiMove);
                                    }
                                    Button::LeftShoulder => {
                                        ed.cycle_brush(-1);
                                        gs.push_sfx(crate::events::SfxKind::UiMove);
                                    }
                                    Button::RightShoulder => {
                                        ed.cycle_brush(1);
                                        gs.push_sfx(crate::events::SfxKind::UiMove);
                                    }
                                    Button::Start => ed.apply_action(&mut gs, EditorAction::Playtest),
                                    Button::RightStick => ed.pick_under_cursor(),
                                    Button::DPadUp => step_editor_dir(&mut gs, &mut ed, 1, false, false),
                                    Button::DPadDown => step_editor_dir(&mut gs, &mut ed, 2, false, false),
                                    Button::DPadLeft => step_editor_dir(&mut gs, &mut ed, 3, false, false),
                                    Button::DPadRight => step_editor_dir(&mut gs, &mut ed, 4, false, false),
                                    Button::A => {
                                        if ed.focus == EditorFocus::Grid {
                                            let (cx, cy) = ed.cursor;
                                            let ch = ed.effective_paint_char(false);
                                            ed.paint_cell(&mut gs, cx, cy, ch);
                                            ed.end_stroke(&mut gs);
                                        } else if let Some(hb) = ed.hitboxes.get(ed.ui_focus).cloned() {
                                            run_editor_action(&mut gs, &mut ed, &video, hb.action, None, true);
                                        }
                                    }
                                    Button::X => {
                                        if ed.focus == EditorFocus::Grid {
                                            let (cx, cy) = ed.cursor;
                                            ed.paint_cell(&mut gs, cx, cy, '.');
                                            ed.end_stroke(&mut gs);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        _ => match button {
                            Button::DPadUp => menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, 1),
                            Button::DPadDown => menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, 2),
                            Button::DPadLeft => menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, 3),
                            Button::DPadRight => menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, 4),
                            Button::A | Button::Start => {
                                if !dismiss_blocked {
                                    if gs.mode == GameMode::Clear && !gs.clear_tally.done {
                                        gs.skip_clear_tally();
                                    } else if let Some(w) = ms.widgets.get(ms.focus).cloned() {
                                        if !w.is_slider {
                                            apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, w.action);
                                        }
                                    }
                                }
                            }
                            Button::B => {
                                let update_busy = gs.mode == GameMode::Update
                                    && matches!(
                                        gs.update_status,
                                        crate::updater::UpdateStatus::Downloading { .. }
                                            | crate::updater::UpdateStatus::ReadyToRestart { .. }
                                    );
                                if gs.mode == GameMode::Controls && ms.rebinding.is_some() {
                                    ms.rebinding = None;
                                } else if !update_busy
                                    && matches!(gs.mode, GameMode::Settings | GameMode::Controls | GameMode::Credits | GameMode::Update | GameMode::FloorSelect)
                                {
                                    apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::Back);
                                } else if matches!(gs.mode, GameMode::Victory | GameMode::SharedPreview) {
                                    apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::ToTitle);
                                } else if gs.mode == GameMode::Paused {
                                    apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::Resume);
                                }
                            }
                            Button::Back => gs.toggle_music(),
                            _ => {}
                        },
                    }
                }
                Event::ControllerButtonUp { button, .. } => {
                    if gs.mode == GameMode::Editor && matches!(button, Button::A | Button::X) {
                        ed.end_stroke(&mut gs);
                    }
                }
                Event::TextInput { text, .. } => {
                    if gs.mode == GameMode::Editor && ed.is_text_editing() {
                        match ed.text_edit {
                            EditorTextEdit::FloorName => {
                                let name = &mut gs.levels[ed.floor_idx].name;
                                for ch in text.chars() {
                                    if name.chars().count() < 28 && !ch.is_control() {
                                        name.push(ch);
                                    }
                                }
                            }
                            EditorTextEdit::FloorSub => {
                                let sub = &mut gs.levels[ed.floor_idx].sub;
                                for ch in text.chars() {
                                    if sub.chars().count() < 64 && !ch.is_control() {
                                        sub.push(ch);
                                    }
                                }
                            }
                            EditorTextEdit::TriggerMsg => {
                                if let Some(tr) = gs.levels[ed.floor_idx].triggers.get_mut(ed.selected_trigger) {
                                    for ch in text.chars() {
                                        if tr.msg.chars().count() < 56 && !ch.is_control() {
                                            tr.msg.push(ch);
                                        }
                                    }
                                }
                            }
                            EditorTextEdit::ImportCode => {
                                for ch in text.chars() {
                                    if ed.import_buf.chars().count() < 16384 && !ch.is_control() {
                                        ed.import_buf.push(ch);
                                    }
                                }
                                ed.modal_status.clear();
                            }
                            EditorTextEdit::None => {}
                        }
                    }
                }
                Event::KeyDown { keycode: Some(kc), keymod, repeat, .. } => {
                    gs.pad_on = false;
                    // Global Quit (Cmd+Q / Alt+F4) and Fullscreen (F11 / Alt+Enter / Cmd+Ctrl+F)
                    let cmd = keymod.intersects(Mod::LGUIMOD | Mod::RGUIMOD);
                    let alt = keymod.intersects(Mod::LALTMOD | Mod::RALTMOD);
                    let ctrl = keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
                    if (cmd && kc == Keycode::Q) || (alt && kc == Keycode::F4) {
                        break 'running;
                    }
                    if !repeat && (kc == Keycode::F11 || (alt && kc == Keycode::Return) || (cmd && ctrl && kc == Keycode::F)) {
                        apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::ToggleFullscreen);
                        continue;
                    }

                    if gs.mode == GameMode::Controls {
                        if let Some(act) = ms.rebinding {
                            if !repeat {
                                if kc == Keycode::Escape {
                                    ms.rebinding = None;
                                } else if let Some(name) = keycode_to_name(kc) {
                                    gs.set.keys.set_or_swap(act, name);
                                    gs.save_set();
                                    ms.rebinding = None;
                                }
                            }
                            continue;
                        }
                    }

                    if gs.mode == GameMode::Editor && ed.is_text_editing() {
                        if (ctrl || cmd) && kc == Keycode::V && ed.text_edit == EditorTextEdit::ImportCode {
                            if let Ok(txt) = video.clipboard().clipboard_text() {
                                ed.set_import_text(&txt);
                            }
                            continue;
                        }
                        match kc {
                            Keycode::Backspace => match ed.text_edit {
                                EditorTextEdit::FloorName => { gs.levels[ed.floor_idx].name.pop(); }
                                EditorTextEdit::FloorSub => { gs.levels[ed.floor_idx].sub.pop(); }
                                EditorTextEdit::TriggerMsg => {
                                    if let Some(tr) = gs.levels[ed.floor_idx].triggers.get_mut(ed.selected_trigger) {
                                        tr.msg.pop();
                                    }
                                }
                                EditorTextEdit::ImportCode => {
                                    ed.import_buf.pop();
                                    ed.modal_status.clear();
                                }
                                EditorTextEdit::None => {}
                            },
                            Keycode::Return => {
                                if ed.text_edit == EditorTextEdit::ImportCode {
                                    let _ = ed.confirm_import_modal(&mut gs);
                                } else {
                                    ed.text_edit = EditorTextEdit::None;
                                    ed.save_current(&mut gs);
                                }
                            }
                            Keycode::Escape => {
                                if ed.text_edit == EditorTextEdit::ImportCode {
                                    ed.close_modal();
                                } else {
                                    ed.text_edit = EditorTextEdit::None;
                                    ed.save_current(&mut gs);
                                }
                            }
                            _ => {}
                        }
                        continue;
                    }

                    if gs.mode == GameMode::Press {
                        if !repeat {
                            apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::PressStart);
                        }
                        continue;
                    }

                    held_keys.insert(kc, true);
                    if repeat {
                        continue;
                    }

                    if kc == Keycode::Escape {
                        if gs.mode == GameMode::Editor {
                            if ed.modal != crate::ui::editor::EditorModal::None {
                                ed.close_modal();
                                gs.push_sfx(crate::events::SfxKind::UiBack);
                            } else if ed.confirm != EditorConfirm::None {
                                ed.confirm = EditorConfirm::None;
                                gs.push_sfx(crate::events::SfxKind::UiBack);
                            } else if ed.focus == EditorFocus::Ui {
                                ed.focus = EditorFocus::Grid;
                                ed.text_edit = EditorTextEdit::None;
                                gs.push_sfx(crate::events::SfxKind::UiMove);
                            } else {
                                gs.push_sfx(crate::events::SfxKind::UiBack);
                                ed.close(&mut gs);
                            }
                        } else if matches!(gs.mode, GameMode::Settings | GameMode::Controls | GameMode::Credits | GameMode::Update | GameMode::FloorSelect) {
                            let update_busy = gs.mode == GameMode::Update
                                && matches!(
                                    gs.update_status,
                                    crate::updater::UpdateStatus::Downloading { .. }
                                        | crate::updater::UpdateStatus::ReadyToRestart { .. }
                                );
                            if !update_busy {
                                apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::Back);
                            }
                        } else if matches!(gs.mode, GameMode::Victory | GameMode::SharedPreview) {
                            apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::ToTitle);
                        } else if gs.mode == GameMode::Play {
                            gs.mode = GameMode::Paused;
                            ms.focus = 0;
                        } else if gs.mode == GameMode::Paused {
                            gs.mode = GameMode::Play;
                        }
                    } else if gs.mode == GameMode::Editor {
                        if ed.modal == crate::ui::editor::EditorModal::Export {
                            if kc == Keycode::Return || kc == Keycode::Space {
                                ed.close_modal();
                                gs.push_sfx(crate::events::SfxKind::UiBack);
                            }
                        } else if ed.confirm != EditorConfirm::None {
                            match kc {
                                Keycode::Left | Keycode::Right | Keycode::A | Keycode::D | Keycode::Tab => {
                                    ed.confirm_yes = !ed.confirm_yes;
                                    gs.push_sfx(crate::events::SfxKind::UiMove);
                                }
                                Keycode::Return | Keycode::Space => {
                                    let act = match (ed.confirm_yes, ed.confirm) {
                                        (true, EditorConfirm::Reset) => EditorAction::ConfirmReset,
                                        (true, EditorConfirm::PlaytestWithErrors) => EditorAction::ConfirmPlaytest,
                                        (true, EditorConfirm::ShrinkSize) => EditorAction::ConfirmResize,
                                        _ => EditorAction::CancelConfirm,
                                    };
                                    let sfx = if matches!(act, EditorAction::CancelConfirm) {
                                        crate::events::SfxKind::UiBack
                                    } else {
                                        crate::events::SfxKind::UiConfirm
                                    };
                                    gs.push_sfx(sfx);
                                    ed.apply_action(&mut gs, act);
                                }
                                _ => {}
                            }
                        } else {
                            let shift = keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
                            if (ctrl || cmd) && kc == Keycode::Z {
                                gs.push_sfx(crate::events::SfxKind::UiMove);
                                if shift {
                                    ed.redo(&mut gs);
                                } else {
                                    ed.undo(&mut gs);
                                }
                                continue;
                            }
                            if (ctrl || cmd) && kc == Keycode::Y {
                                gs.push_sfx(crate::events::SfxKind::UiMove);
                                ed.redo(&mut gs);
                                continue;
                            }
                            let paint_held = *held_keys.get(&Keycode::Space).unwrap_or(&false);
                            let erase_held = *held_keys.get(&Keycode::Backspace).unwrap_or(&false)
                                || *held_keys.get(&Keycode::Delete).unwrap_or(&false);
                            match kc {
                                Keycode::Tab => {
                                    ed.toggle_focus();
                                    gs.push_sfx(crate::events::SfxKind::UiMove);
                                }
                                Keycode::F5 => {
                                    gs.push_sfx(crate::events::SfxKind::UiConfirm);
                                    ed.apply_action(&mut gs, EditorAction::Playtest);
                                }
                                Keycode::LeftBracket | Keycode::Q => {
                                    ed.cycle_brush(-1);
                                    gs.push_sfx(crate::events::SfxKind::UiMove);
                                }
                                Keycode::RightBracket | Keycode::E => {
                                    ed.cycle_brush(1);
                                    gs.push_sfx(crate::events::SfxKind::UiMove);
                                }
                                Keycode::Num0 => { gs.push_sfx(crate::events::SfxKind::UiConfirm); ed.apply_action(&mut gs, EditorAction::SelectFloor(0)); }
                                Keycode::Num1 => { gs.push_sfx(crate::events::SfxKind::UiConfirm); ed.apply_action(&mut gs, EditorAction::SelectFloor(1)); }
                                Keycode::Num2 => { gs.push_sfx(crate::events::SfxKind::UiConfirm); ed.apply_action(&mut gs, EditorAction::SelectFloor(2)); }
                                Keycode::Num3 => { gs.push_sfx(crate::events::SfxKind::UiConfirm); ed.apply_action(&mut gs, EditorAction::SelectFloor(3)); }
                                Keycode::Num4 => { gs.push_sfx(crate::events::SfxKind::UiConfirm); ed.apply_action(&mut gs, EditorAction::SelectFloor(4)); }
                                Keycode::Num5 => { gs.push_sfx(crate::events::SfxKind::UiConfirm); ed.apply_action(&mut gs, EditorAction::SelectFloor(5)); }
                                Keycode::Num6 => { gs.push_sfx(crate::events::SfxKind::UiConfirm); ed.apply_action(&mut gs, EditorAction::SelectFloor(6)); }
                                Keycode::Up | Keycode::W => step_editor_dir(&mut gs, &mut ed, 1, paint_held, erase_held),
                                Keycode::Down | Keycode::S => step_editor_dir(&mut gs, &mut ed, 2, paint_held, erase_held),
                                Keycode::Left | Keycode::A => step_editor_dir(&mut gs, &mut ed, 3, paint_held, erase_held),
                                Keycode::Right | Keycode::D => step_editor_dir(&mut gs, &mut ed, 4, paint_held, erase_held),
                                Keycode::Space | Keycode::Return => {
                                    if ed.focus == EditorFocus::Grid {
                                        let (cx, cy) = ed.cursor;
                                        let ch = ed.effective_paint_char(false);
                                        match ed.tool {
                                            EditorTool::Pick => ed.pick_at(cx, cy),
                                            EditorTool::Fill => ed.flood_fill(&mut gs, cx, cy, ch),
                                            _ => {
                                                ed.push_undo(&gs);
                                                ed.paint_cell(&mut gs, cx, cy, ch);
                                                ed.end_stroke(&mut gs);
                                            }
                                        }
                                    } else if let Some(hb) = ed.hitboxes.get(ed.ui_focus).cloned() {
                                        run_editor_action(&mut gs, &mut ed, &video, hb.action, None, true);
                                    }
                                }
                                Keycode::Backspace | Keycode::Delete => {
                                    if ed.focus == EditorFocus::Grid {
                                        let (cx, cy) = ed.cursor;
                                        ed.push_undo(&gs);
                                        ed.paint_cell(&mut gs, cx, cy, '.');
                                        ed.end_stroke(&mut gs);
                                    }
                                }
                                Keycode::B => { ed.apply_action(&mut gs, EditorAction::SetTool(EditorTool::Brush)); gs.push_sfx(crate::events::SfxKind::UiMove); }
                                Keycode::X => { ed.apply_action(&mut gs, EditorAction::SetTool(EditorTool::Erase)); gs.push_sfx(crate::events::SfxKind::UiMove); }
                                Keycode::O => { ed.apply_action(&mut gs, EditorAction::SetTool(EditorTool::Room)); gs.push_sfx(crate::events::SfxKind::UiMove); }
                                Keycode::R => { ed.apply_action(&mut gs, EditorAction::SetTool(EditorTool::Rect)); gs.push_sfx(crate::events::SfxKind::UiMove); }
                                Keycode::F => { ed.apply_action(&mut gs, EditorAction::SetTool(EditorTool::Fill)); gs.push_sfx(crate::events::SfxKind::UiMove); }
                                Keycode::I => ed.pick_under_cursor(),
                                _ => {}
                            }
                        }
                    } else if gs.mode == GameMode::Play {
                        if key_matches(&gs, BindAction::ToggleMusic, kc) {
                            gs.toggle_music();
                        } else if key_matches(&gs, BindAction::ToggleView, kc) {
                            gs.toggle_view();
                        } else if key_matches(&gs, BindAction::Pause, kc) {
                            gs.mode = GameMode::Paused;
                            ms.focus = 0;
                        } else if key_matches(&gs, BindAction::Claw, kc) {
                            crate::combat::attack(&mut gs, AttackKind::Claw);
                        } else if key_matches(&gs, BindAction::Bite, kc) {
                            crate::combat::attack(&mut gs, AttackKind::Bite);
                        } else if key_matches(&gs, BindAction::Roar, kc) {
                            crate::combat::do_roar(&mut gs);
                        } else if kc == Keycode::Home {
                            gs.input.pitch_center = true;
                        }
                    } else if gs.mode != GameMode::Editor {
                        if key_matches(&gs, BindAction::Pause, kc) {
                            if matches!(gs.mode, GameMode::Settings | GameMode::Controls | GameMode::Credits | GameMode::Update) {
                                let update_busy = gs.mode == GameMode::Update
                                    && matches!(
                                        gs.update_status,
                                        crate::updater::UpdateStatus::Downloading { .. }
                                            | crate::updater::UpdateStatus::ReadyToRestart { .. }
                                    );
                                if !update_busy {
                                    apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, UiAction::Back);
                                }
                            } else if gs.mode == GameMode::Paused {
                                gs.mode = GameMode::Play;
                            }
                        } else if key_matches(&gs, BindAction::ToggleMusic, kc) {
                            gs.toggle_music();
                        } else {
                            match kc {
                                Keycode::Up | Keycode::W => menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, 1),
                                Keycode::Down | Keycode::S => menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, 2),
                                Keycode::Tab => {
                                    if !ms.widgets.is_empty() {
                                        let len = ms.widgets.len();
                                        let back = keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
                                        let prev = ms.focus;
                                        ms.focus = if back {
                                            (ms.focus + len - 1) % len
                                        } else {
                                            (ms.focus + 1) % len
                                        };
                                        if ms.focus != prev {
                                            gs.push_sfx(crate::events::SfxKind::UiMove);
                                        }
                                    }
                                }
                                Keycode::Left | Keycode::A => menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, 3),
                                Keycode::Right | Keycode::D => menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, 4),
                                Keycode::Return | Keycode::Space => {
                                    if !dismiss_blocked {
                                        if gs.mode == GameMode::Clear && !gs.clear_tally.done {
                                            gs.skip_clear_tally();
                                        } else if let Some(w) = ms.widgets.get(ms.focus).cloned() {
                                            if !w.is_slider {
                                                apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, w.action);
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                Event::KeyUp { keycode: Some(kc), .. } => {
                    held_keys.insert(kc, false);
                    if gs.mode == GameMode::Editor
                        && matches!(kc, Keycode::Space | Keycode::Backspace | Keycode::Delete | Keycode::X)
                    {
                        ed.end_stroke(&mut gs);
                    }
                }
                Event::MouseMotion { x, y, xrel, yrel, .. } => {
                    if gs.mode == GameMode::Play {
                        if rel_mouse && !skip_rel_motion {
                            gs.pad_on = false;
                            gs.input.look_dx += clamp(xrel as f32, -150.0, 150.0);
                            gs.input.look_dy += clamp(yrel as f32, -150.0, 150.0);
                        }
                    } else if gs.mode == GameMode::Editor {
                        let (ux, uy) = map_to_ui(win_w, win_h, x, y);
                        ed.hover = ed.cell_from_point(ux, uy);
                        if !ed.has_blocking_overlay() && ed.drawing && ed.drag_start.is_none() {
                            if let Some((gx, gy)) = ed.hover {
                                let ch = ed.effective_paint_char(ed.erase);
                                if let Some((lx, ly)) = ed.last_cell {
                                    ed.paint_line(&mut gs, lx, ly, gx, gy, ch);
                                } else {
                                    ed.paint_cell(&mut gs, gx, gy, ch);
                                }
                                ed.last_cell = Some((gx, gy));
                            }
                        }
                    } else {
                        let (ux, uy) = map_to_ui(win_w, win_h, x, y);
                        if gs.mode == GameMode::Settings {
                            if let Some(idx) = dragging_slider {
                                if let Some(w) = ms.widgets.get(idx).cloned() {
                                    if w.is_slider {
                                        ms.focus = idx;
                                        apply_slider_at(&mut gs, &w, ux);
                                    }
                                }
                                continue;
                            }
                        }
                        for (i, w) in ms.widgets.iter().enumerate() {
                            if w.rect.contains(ux, uy) {
                                if ms.focus != i {
                                    ms.focus = i;
                                    gs.push_sfx(crate::events::SfxKind::UiMove);
                                }
                                break;
                            }
                        }
                    }
                }
                Event::MouseButtonDown { mouse_btn, x, y, .. } => {
                    gs.pad_on = false;
                    let (ux, uy) = map_to_ui(win_w, win_h, x, y);
                    if gs.mode == GameMode::Play {
                        match mouse_btn {
                            MouseButton::Left => crate::combat::attack(&mut gs, AttackKind::Claw),
                            MouseButton::Right => crate::combat::attack(&mut gs, AttackKind::Bite),
                            _ => {}
                        }
                    } else if gs.mode == GameMode::Editor {
                        if ed.has_blocking_overlay() {
                            if mouse_btn == MouseButton::Left {
                                let hit = ed
                                    .hitboxes
                                    .iter()
                                    .find(|h| h.rect.contains(ux, uy))
                                    .cloned();
                                if let Some(hb) = hit {
                                    run_editor_action(&mut gs, &mut ed, &video, hb.action, Some((ux, hb.rect)), false);
                                }
                            }
                        } else if let Some((gx, gy)) = ed.cell_from_point(ux, uy) {
                            ed.focus = EditorFocus::Grid;
                            ed.cursor = (gx, gy);
                            ed.text_edit = EditorTextEdit::None;
                            let mods = sdl.keyboard().mod_state();
                            let alt_held = mods.intersects(Mod::LALTMOD | Mod::RALTMOD);
                            if mouse_btn == MouseButton::Middle || alt_held {
                                ed.pick_at(gx, gy);
                                gs.push_sfx(crate::events::SfxKind::UiMove);
                            } else if ed.pick_mode != crate::ui::editor::GridPickMode::None {
                                ed.handle_grid_pick(&mut gs, gx, gy);
                                gs.push_sfx(crate::events::SfxKind::UiConfirm);
                            } else if mouse_btn == MouseButton::Left && ed.tool == EditorTool::Pick {
                                ed.pick_at(gx, gy);
                                gs.push_sfx(crate::events::SfxKind::UiMove);
                            } else if ed.tool == EditorTool::Fill {
                                let ch = ed.effective_paint_char(mouse_btn == MouseButton::Right);
                                ed.flood_fill(&mut gs, gx, gy, ch);
                                gs.push_sfx(crate::events::SfxKind::UiConfirm);
                            } else if matches!(ed.tool, EditorTool::Room | EditorTool::Rect) {
                                ed.drag_start = Some((gx, gy));
                                ed.drawing = true;
                                ed.erase = mouse_btn == MouseButton::Right;
                            } else {
                                ed.push_undo(&gs);
                                ed.drawing = true;
                                ed.erase = mouse_btn == MouseButton::Right;
                                let ch = ed.effective_paint_char(ed.erase);
                                ed.paint_cell(&mut gs, gx, gy, ch);
                                ed.last_cell = Some((gx, gy));
                            }
                        } else if mouse_btn == MouseButton::Left {
                            let hit = ed
                                .hitboxes
                                .iter()
                                .find(|h| h.rect.contains(ux, uy))
                                .cloned();
                            if let Some(hb) = hit {
                                run_editor_action(&mut gs, &mut ed, &video, hb.action, Some((ux, hb.rect)), false);
                            }
                        }
                    } else if mouse_btn == MouseButton::Left {
                        if !dismiss_blocked {
                            if gs.mode == GameMode::Clear && !gs.clear_tally.done {
                                gs.skip_clear_tally();
                            } else {
                                let hit = ms
                                    .widgets
                                    .iter()
                                    .enumerate()
                                    .find(|(_, w)| w.rect.contains(ux, uy))
                                    .map(|(i, w)| (i, w.clone()));
                                if let Some((i, w)) = hit {
                                    ms.focus = i;
                                    if w.is_slider {
                                        ms.rebinding = None;
                                        dragging_slider = Some(i);
                                        apply_slider_at(&mut gs, &w, ux);
                                    } else {
                                        if !matches!(w.action, UiAction::StartRebind(_)) {
                                            ms.rebinding = None;
                                        }
                                        apply_menu_action(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, w.action);
                                    }
                                } else {
                                    ms.rebinding = None;
                                }
                            }
                        }
                    }
                }
                Event::MouseButtonUp { x, y, .. } => {
                    dragging_slider = None;
                    if gs.mode == GameMode::Editor {
                        if let Some((x0, y0)) = ed.drag_start.take() {
                            let (ux, uy) = map_to_ui(win_w, win_h, x, y);
                            let (x1, y1) = ed.cell_from_point(ux, uy).or(ed.hover).unwrap_or(ed.cursor);
                            let ch = ed.effective_paint_char(ed.erase);
                            let hollow = ed.tool == EditorTool::Room;
                            ed.paint_rect(&mut gs, x0, y0, x1, y1, ch, hollow);
                        } else {
                            ed.end_stroke(&mut gs);
                        }
                    }
                }
                _ => {}
            }
        }

        skip_rel_motion = false;
        sync_mouse_capture(
            &sdl,
            canvas.window_mut(),
            gs.mode == GameMode::Play,
            has_focus,
            &mut rel_mouse,
            &mut skip_rel_motion,
        );

        if gs.should_quit {
            break 'running;
        }

        // Update keyboard input vector from remappable bindings (with unbound arrow/IK fallbacks)
        let held = |k: Keycode| *held_keys.get(&k).unwrap_or(&false);
        let held_act = |a: BindAction| {
            let bound = gs.set.keys.get(a);
            if bound.eq_ignore_ascii_case("Shift")
                || bound.eq_ignore_ascii_case("LShift")
                || bound.eq_ignore_ascii_case("RShift")
            {
                held(Keycode::LShift) || held(Keycode::RShift)
            } else {
                name_to_keycode(bound).is_some_and(held)
            }
        };
        gs.input.fwd = (if held_act(BindAction::MoveForward)
            || (!gs.set.keys.is_bound("Up") && held(Keycode::Up))
        {
            1.0
        } else {
            0.0
        }) - (if held_act(BindAction::MoveBack)
            || (!gs.set.keys.is_bound("Down") && held(Keycode::Down))
        {
            1.0
        } else {
            0.0
        });
        gs.input.strafe = (if held_act(BindAction::StrafeRight) { 1.0 } else { 0.0 })
            - (if held_act(BindAction::StrafeLeft) { 1.0 } else { 0.0 });
        gs.input.turn_key = (if held_act(BindAction::TurnRight)
            || (!gs.set.keys.is_bound("Right") && held(Keycode::Right))
        {
            1.0
        } else {
            0.0
        }) - (if held_act(BindAction::TurnLeft)
            || (!gs.set.keys.is_bound("Left") && held(Keycode::Left))
        {
            1.0
        } else {
            0.0
        });
        gs.input.pitch_key = (if held(Keycode::PageUp)
            || (!gs.set.keys.is_bound("I") && held(Keycode::I))
        {
            1.0
        } else {
            0.0
        }) - (if held(Keycode::PageDown)
            || (!gs.set.keys.is_bound("K") && held(Keycode::K))
        {
            1.0
        } else {
            0.0
        });

        // Gamepad analog axes
        gs.input.pad_fwd = 0.0;
        gs.input.pad_strafe = 0.0;
        gs.input.pad_lx = 0.0;
        gs.input.pad_ly = 0.0;
        let mut stick_menu_dir: i8 = 0;
        if has_focus {
            if let Some(pid) = active_pad {
            if let Some(c) = controllers.get(&pid) {
                let norm = |a: Axis| c.axis(a) as f32 / 32767.0;
                let raw_lx = norm(Axis::LeftX);
                let raw_ly = norm(Axis::LeftY);
                let (mx, my) = pad_stick(raw_lx, raw_ly, PAD_MOVE_DEAD);
                let (lx, ly) = pad_stick(norm(Axis::RightX), norm(Axis::RightY), PAD_LOOK_DEAD);
                let l_len = lx.hypot(ly);
                let d_up = if c.button(Button::DPadUp) { 1.0 } else { 0.0 };
                let d_dn = if c.button(Button::DPadDown) { 1.0 } else { 0.0 };
                let d_lt = if c.button(Button::DPadLeft) { 1.0 } else { 0.0 };
                let d_rt = if c.button(Button::DPadRight) { 1.0 } else { 0.0 };
                gs.input.pad_fwd = -my + d_up - d_dn;
                gs.input.pad_strafe = mx + d_rt - d_lt;
                gs.input.pad_lx = lx * l_len;
                gs.input.pad_ly = ly * l_len;
                if mx.abs() > 0.4 || my.abs() > 0.4 || lx.abs() > 0.4 || ly.abs() > 0.4 {
                    gs.pad_on = true;
                    gs.pad_seen = true;
                }
                if raw_lx.abs().max(raw_ly.abs()) > 0.55 {
                    stick_menu_dir = if raw_lx.abs() > raw_ly.abs() {
                        if raw_lx < 0.0 { 3 } else { 4 }
                    } else if raw_ly < 0.0 {
                        1
                    } else {
                        2
                    };
                }
                let lt = norm(Axis::TriggerLeft) > 0.5;
                let rt = norm(Axis::TriggerRight) > 0.5;
                if lt || rt {
                    gs.pad_on = true;
                    gs.pad_seen = true;
                }
                if gs.mode == GameMode::Play {
                    if lt && !lt_was {
                        crate::combat::attack(&mut gs, AttackKind::Bite);
                    }
                    if rt && !rt_was {
                        crate::combat::attack(&mut gs, AttackKind::Claw);
                    }
                } else if gs.mode == GameMode::Editor && ed.confirm == EditorConfirm::None {
                    if lt && !lt_was {
                        ed.cycle_floor(&mut gs, -1);
                    }
                    if rt && !rt_was {
                        ed.cycle_floor(&mut gs, 1);
                    }
                }
                lt_was = lt;
                rt_was = rt;
            } else {
                lt_was = false;
                rt_was = false;
            }
        } else {
            lt_was = false;
            rt_was = false;
        }
        } else {
            lt_was = false;
            rt_was = false;
            ed_dir = 0;
            pad_menu_dir = 0;
        }

        if gs.mode == GameMode::Editor && !ed.is_text_editing() {
            let paint_held = *held_keys.get(&Keycode::Space).unwrap_or(&false)
                || (has_focus
                    && active_pad
                        .and_then(|pid| controllers.get(&pid))
                        .is_some_and(|c| c.button(Button::A)));
            let erase_held = *held_keys.get(&Keycode::Backspace).unwrap_or(&false)
                || *held_keys.get(&Keycode::Delete).unwrap_or(&false)
                || (has_focus
                    && active_pad
                        .and_then(|pid| controllers.get(&pid))
                        .is_some_and(|c| c.button(Button::X)));
            let dpad_dir = active_pad
                .and_then(|pid| controllers.get(&pid))
                .map(|c| {
                    if c.button(Button::DPadUp) { 1 }
                    else if c.button(Button::DPadDown) { 2 }
                    else if c.button(Button::DPadLeft) { 3 }
                    else if c.button(Button::DPadRight) { 4 }
                    else { 0 }
                })
                .unwrap_or(0);
            let want_dir = if dpad_dir != 0 { dpad_dir } else { stick_menu_dir };
            if want_dir != ed_dir {
                ed_dir = want_dir;
                ed_repeat = if ed.focus == EditorFocus::Grid { 0.28 } else { 0.35 };
                if ed_dir != 0 && dpad_dir == 0 {
                    step_editor_dir(&mut gs, &mut ed, ed_dir, paint_held, erase_held);
                }
            } else if ed_dir != 0 {
                ed_repeat -= dt;
                if ed_repeat <= 0.0 {
                    ed_repeat = if ed.focus == EditorFocus::Grid { 0.07 } else { 0.12 };
                    step_editor_dir(&mut gs, &mut ed, ed_dir, paint_held, erase_held);
                }
            }
        } else {
            ed_dir = 0;
            ed_repeat = 0.0;
        }

        if gs.mode != GameMode::Play && gs.mode != GameMode::Editor && gs.mode != GameMode::Press {
            if stick_menu_dir != pad_menu_dir {
                pad_menu_dir = stick_menu_dir;
                pad_menu_repeat = 0.40;
                if pad_menu_dir != 0 {
                    menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, pad_menu_dir);
                }
            } else if pad_menu_dir != 0 {
                pad_menu_repeat -= dt;
                if pad_menu_repeat <= 0.0 {
                    pad_menu_repeat = 0.12;
                    menu_step_dir(&mut gs, &mut ms, &mut ed, canvas.window_mut(), &updater, pad_menu_dir);
                }
            }
        } else {
            pad_menu_dir = 0;
            pad_menu_repeat = 0.0;
        }

        if gs.mode != last_mode {
            frozen = false;
            last_mode = gs.mode;
        }

        gs.update_status = updater.status();
        if matches!(gs.update_status, crate::updater::UpdateStatus::ReadyToRestart { .. }) {
            gs.should_quit = true;
        }

        if gs.mode == GameMode::Play {
            gs.update(dt);
            frozen = false;
            sync_mouse_capture(
                &sdl,
                canvas.window_mut(),
                gs.mode == GameMode::Play,
                has_focus,
                &mut rel_mouse,
                &mut skip_rel_motion,
            );
        } else if gs.mode == GameMode::Clear {
            gs.tick_clear(dt);
        }

        // Handle rumble events & sync audio
        if let Ok(mut eng) = audio_engine.lock() {
            eng.ed_listen_to(if gs.mode == GameMode::Editor { ed.listen_track } else { None });
            eng.sync_from_game(&mut gs, dt);
        }
        for ev in gs.audio_events.drain(..) {
            if let AudioEvent::Rumble { weak, strong, ms: dur } = ev {
                if gs.pad_on && gs.set.rumble {
                    if let Some(pid) = active_pad {
                        if let Some(c) = controllers.get_mut(&pid) {
                            let _ = c.set_rumble((weak * 65535.0) as u16, (strong * 65535.0) as u16, dur);
                        }
                    }
                }
            }
        }

        // Render
        let still = matches!(gs.mode, GameMode::Paused | GameMode::Clear | GameMode::Dead) && !frozen;
        if gs.mode == GameMode::Play || still {
            if let Some(ref w) = gs.world {
                let cam = camera(&gs.player, w, gs.roar_fx);
                render_world(w, &gs.player, &cam, &art, (&mut world_buf[..]).try_into().unwrap(), &mut zbuf);
                ui_cv.blit_world_2x((&world_buf[..]).try_into().unwrap());
                draw_hud(&mut ui_cv, &mut fonts, &art, &gs);
                if still {
                    frozen_bg.copy_from_slice(&ui_cv.buf);
                    frozen = true;
                }
            }
        }

        if gs.mode == GameMode::Editor {
            draw_editor(&mut ui_cv, &mut fonts, &gs, &mut ed);
        } else if gs.mode != GameMode::Play {
            if matches!(gs.mode, GameMode::Paused | GameMode::Clear | GameMode::Dead) && frozen {
                ui_cv.buf.copy_from_slice(&frozen_bg);
            } else if matches!(
                gs.mode,
                GameMode::Press
                    | GameMode::Title
                    | GameMode::Settings
                    | GameMode::Controls
                    | GameMode::Credits
                    | GameMode::Update
                    | GameMode::ConfirmNew
                    | GameMode::FloorSelect
                    | GameMode::Victory
                    | GameMode::SharedPreview
            ) {
                title_bg.update(dt);
                title_bg.render(&art, (&mut world_buf[..]).try_into().unwrap(), &mut zbuf);
                ui_cv.blit_world_2x((&world_buf[..]).try_into().unwrap());
            }
            draw_menu(&mut ui_cv, &mut fonts, &gs, &mut ms);
        }

        let _ = screen_tex.with_lock(None, |bytes: &mut [u8], pitch: usize| {
            let row_bytes = UW * 4;
            for y in 0..UH {
                let src_row = &ui_cv.buf[y * UW..(y + 1) * UW];
                let dst_row = &mut bytes[y * pitch..y * pitch + row_bytes];
                for (i, &px) in src_row.iter().enumerate() {
                    dst_row[i * 4..i * 4 + 4].copy_from_slice(&px.to_le_bytes());
                }
            }
        });

        canvas.set_draw_color(sdl2::pixels::Color::RGB(7, 15, 11));
        canvas.clear();
        let dst = letterbox_rect(out_w, out_h);
        let _ = canvas.copy(&screen_tex, None, Some(dst));
        canvas.present();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{keycode_to_name, letterbox_rect, map_to_ui, name_to_keycode};
    use crate::storage::{BindAction, KeyBindings};
    use crate::ui::{UH, UW};
    use sdl2::keyboard::Keycode;

    #[test]
    fn keycode_name_roundtrip() {
        let defaults = KeyBindings::default();
        for a in BindAction::ALL {
            let name = defaults.get(a);
            let kc = name_to_keycode(name).expect("default binding must resolve to Keycode");
            assert_eq!(keycode_to_name(kc).as_deref(), Some(name));
        }
        assert_eq!(keycode_to_name(Keycode::LShift).as_deref(), Some("Shift"));
        assert_eq!(keycode_to_name(Keycode::RShift).as_deref(), Some("Shift"));
        assert!(name_to_keycode("Shift").is_some());
        let mut gs = crate::world::GameState::new(
            crate::levels::load_factory_levels(),
            crate::storage::Settings::default(),
            1,
        );
        gs.persist_saves = false;
        assert!(super::key_matches(&gs, BindAction::Claw, Keycode::LShift));
        assert!(super::key_matches(&gs, BindAction::Claw, Keycode::RShift));
        assert!(!super::key_matches(&gs, BindAction::Roar, Keycode::LShift));
        for kc in [
            Keycode::Up,
            Keycode::Down,
            Keycode::Left,
            Keycode::Right,
            Keycode::LCtrl,
            Keycode::RCtrl,
            Keycode::LAlt,
            Keycode::RAlt,
            Keycode::Num0,
            Keycode::Num9,
        ] {
            let name = keycode_to_name(kc).unwrap();
            assert_eq!(name_to_keycode(&name), Some(kc));
        }
        assert_eq!(keycode_to_name(Keycode::Escape), None);
        assert_eq!(keycode_to_name(Keycode::F11), None);
    }

    #[test]
    fn map_to_ui_matches_logical_window_and_letterbox() {
        assert_eq!(map_to_ui(1280, 720, 640, 360), (UW as i32 / 2, UH as i32 / 2));
        assert_eq!(map_to_ui(1280, 720, 1280, 720), (UW as i32, UH as i32));
        assert_eq!(map_to_ui(0, 0, 10, 10), map_to_ui(1, 1, 10, 10));

        // 1000x800 logical window -> 2000x1600 Retina drawable output
        let dst_logical = letterbox_rect(1000, 800);
        let dst_retina = letterbox_rect(2000, 1600);
        assert!((dst_retina.x() - dst_logical.x() * 2).abs() <= 1);
        assert!((dst_retina.y() - dst_logical.y() * 2).abs() <= 1);
        assert!((dst_retina.width() as i32 - dst_logical.width() as i32 * 2).abs() <= 1);
        assert!((dst_retina.height() as i32 - dst_logical.height() as i32 * 2).abs() <= 1);

        let top_left = map_to_ui(1000, 800, dst_logical.x(), dst_logical.y());
        let bot_right = map_to_ui(
            1000,
            800,
            dst_logical.x() + dst_logical.width() as i32,
            dst_logical.y() + dst_logical.height() as i32,
        );
        assert_eq!(top_left, (0, 0));
        assert!((bot_right.0 - UW as i32).abs() <= 1);
        assert!((bot_right.1 - UH as i32).abs() <= 1);
    }
}
