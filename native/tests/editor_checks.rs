use rex_rumble::constants::ED_PALETTE;
use rex_rumble::levels::{clean_level, load_factory_levels};
use rex_rumble::ui::editor::{EditorAction, EditorState};
use rex_rumble::world::{GameMode, GameState};

fn hex_to_lab(hex: u32) -> [f64; 3] {
    let rgb = [(hex >> 16) & 0xff, (hex >> 8) & 0xff, hex & 0xff];
    let lin: Vec<f64> = rgb
        .iter()
        .map(|&c| {
            let v = c as f64 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
        .collect();
    let x = (lin[0] * 0.4124 + lin[1] * 0.3576 + lin[2] * 0.1805) / 0.95047;
    let y = lin[0] * 0.2126 + lin[1] * 0.7152 + lin[2] * 0.0722;
    let z = (lin[0] * 0.0193 + lin[1] * 0.1192 + lin[2] * 0.9505) / 1.08883;
    let g = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (fx, fy, fz) = (g(x), g(y), g(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn ciede2000(p: [f64; 3], q: [f64; 3]) -> f64 {
    let c1 = p[1].hypot(p[2]);
    let c2 = q[1].hypot(q[2]);
    let cb = (c1 + c2) / 2.0;
    let g = 0.5 * (1.0 - (cb.powi(7) / (cb.powi(7) + 25.0f64.powi(7))).sqrt());
    let a1 = (1.0 + g) * p[1];
    let a2 = (1.0 + g) * q[1];
    let cp1 = a1.hypot(p[2]);
    let cp2 = a2.hypot(q[2]);
    let ang = |x: f64, y: f64| {
        let d = y.atan2(x).to_degrees();
        if d < 0.0 { d + 360.0 } else { d }
    };
    let h1 = if cp1 == 0.0 { 0.0 } else { ang(a1, p[2]) };
    let h2 = if cp2 == 0.0 { 0.0 } else { ang(a2, q[2]) };
    let dl = q[0] - p[0];
    let dc = cp2 - cp1;
    let mut dh = 0.0;
    if cp1 * cp2 != 0.0 {
        dh = h2 - h1;
        if dh > 180.0 { dh -= 360.0; } else if dh < -180.0 { dh += 360.0; }
    }
    let dhh = 2.0 * (cp1 * cp2).sqrt() * (dh.to_radians() / 2.0).sin();
    let lb = (p[0] + q[0]) / 2.0;
    let cpb = (cp1 + cp2) / 2.0;
    let hb = if cp1 * cp2 == 0.0 {
        h1 + h2
    } else {
        let mut h = (h1 + h2) / 2.0;
        if (h1 - h2).abs() > 180.0 {
            h += if h1 + h2 < 360.0 { 180.0 } else { -180.0 };
        }
        h
    };
    let t = 1.0 - 0.17 * (hb - 30.0).to_radians().cos()
        + 0.24 * (2.0 * hb).to_radians().cos()
        + 0.32 * (3.0 * hb + 6.0).to_radians().cos()
        - 0.20 * (4.0 * hb - 63.0).to_radians().cos();
    let sl = 1.0 + (0.015 * (lb - 50.0).powi(2)) / (20.0 + (lb - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cpb;
    let sh = 1.0 + 0.015 * cpb * t;
    let rt = -2.0 * (cpb.powi(7) / (cpb.powi(7) + 25.0f64.powi(7))).sqrt()
        * (60.0 * (-((hb - 275.0) / 25.0).powi(2)).exp()).to_radians().sin();
    ((dl / sl).powi(2) + (dc / sc).powi(2) + (dhh / sh).powi(2) + rt * (dc / sc) * (dhh / sh)).sqrt()
}

#[test]
fn editor_palette_separation() {
    let mut clashes = Vec::new();
    for i in 0..ED_PALETTE.len() {
        for j in (i + 1)..ED_PALETTE.len() {
            let a = ED_PALETTE[i];
            let b = ED_PALETTE[j];
            let mut pair = [a.ch, b.ch];
            pair.sort();
            if pair == ['K', 'k'] || pair == ['#', '%'] {
                continue;
            }
            let d = ciede2000(hex_to_lab(a.color), hex_to_lab(b.color));
            if d < 12.0 {
                clashes.push(format!("{} vs {} = {d:.1}", a.label, b.label));
            }
        }
    }
    assert!(clashes.is_empty(), "palette clashes: {:?}", clashes);
}

#[test]
fn editor_paint_line_export_import_and_close_from_pause() {
    let mut gs = GameState::new(load_factory_levels(), Default::default(), 99);
    gs.persist_saves = false;
    let mut ed = EditorState::default();

    // Opening from Pause and closing returns cleanly to Pause (no soft-lock)
    gs.load_level(0, false);
    gs.mode = GameMode::Paused;
    ed.open(&mut gs, 0);
    assert_eq!(gs.mode, GameMode::Editor);
    ed.paint_line(&mut gs, 2, 2, 10, 2, '#');
    for x in 2..=10 {
        assert_eq!(ed.grid[2].chars().nth(x), Some('#'), "gap at x={x}");
    }
    // Unique player spawn moves instead of duplicating
    ed.paint_cell(&mut gs, 5, 5, 'P');
    let p_count: usize = ed.grid.iter().map(|r| r.chars().filter(|&c| c == 'P').count()).sum();
    assert_eq!(p_count, 1);

    // Export -> Import round-trip
    let json = ed.export_json(&gs);
    let mut gs2 = GameState::new(load_factory_levels(), Default::default(), 1);
    gs2.persist_saves = false;
    let mut ed2 = EditorState::default();
    ed2.open(&mut gs2, 0);
    ed2.import_from_str(&mut gs2, &json).expect("import failed");
    assert_eq!(ed2.grid, ed.grid);

    // Bad textures/music in import sanitize cleanly
    let mut parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    parsed["floor"] = serde_json::json!("lava_typo");
    parsed["music"] = serde_json::json!("polka");
    parsed["ceilH"] = serde_json::json!(99.0);
    let cleaned = clean_level(&parsed, &gs.factory_levels[0]).unwrap();
    assert_eq!(cleaned.floor, gs.factory_levels[0].floor);
    assert_eq!(cleaned.music, gs.factory_levels[0].music);
    assert_eq!(cleaned.ceil_h, 4.0);

    // Close returns to Paused and flags edited floor
    ed.close(&mut gs);
    assert_eq!(gs.mode, GameMode::Paused);
    assert!(gs.ed_edited_running);

    // Reset restores factory layout
    ed.open(&mut gs, 0);
    ed.apply_action(&mut gs, EditorAction::ConfirmReset);
    assert_eq!(gs.levels[0].level_key(), gs.factory_levels[0].level_key());
}

#[test]
fn editor_keyboard_and_gamepad_navigation() {
    use rex_rumble::assets::load_fredoka_font;
    use rex_rumble::ui::editor::{draw_editor, EditorFocus};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 7);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);

    // Cursor opens on the floor's player spawn 'P'
    let (px, py) = ed.cursor;
    assert_eq!(ed.grid[py].chars().nth(px), Some('P'));

    // Movement clamps strictly within 0..24
    for _ in 0..30 {
        ed.move_cursor(1);
        ed.move_cursor(3);
    }
    assert_eq!(ed.cursor, (0, 0));
    for _ in 0..30 {
        ed.move_cursor(2);
        ed.move_cursor(4);
    }
    assert_eq!(ed.cursor, (23, 23));

    // Cycle brush wraps cleanly across ED_PALETTE
    let start_ch = ed.active_char;
    ed.cycle_brush(1);
    assert_ne!(ed.active_char, start_ch);
    ed.cycle_brush(-1);
    assert_eq!(ed.active_char, start_ch);

    // Paint, eyedropper, and erase at cursor
    ed.cursor = (5, 5);
    ed.active_char = '$';
    ed.paint_cell(&mut gs, 5, 5, '$');
    assert_eq!(ed.grid[5].chars().nth(5), Some('$'));
    ed.active_char = '#';
    ed.pick_under_cursor();
    assert_eq!(ed.active_char, '$');
    ed.paint_cell(&mut gs, 5, 5, '.');
    assert_eq!(ed.grid[5].chars().nth(5), Some('.'));

    // Spatial UI focus works across rendered hitboxes
    let font = load_fredoka_font().unwrap();
    let mut fonts = FontCache::new(font);
    let mut cv = Canvas::new(UW, UH);
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);
    assert!(!ed.hitboxes.is_empty());

    ed.focus = EditorFocus::Grid;
    ed.toggle_focus();
    assert_eq!(ed.focus, EditorFocus::Ui);
    let before = ed.ui_focus;
    ed.move_ui_focus(4); // move right across palette/UI
    assert_ne!(ed.ui_focus, before);
    ed.move_ui_focus(3); // move left returns to starting chip
    assert_eq!(ed.ui_focus, before);
}

#[test]
fn editor_creator_tools_undo_redo_and_diagnostics() {
    use rex_rumble::levels::ExitGoal;
    use rex_rumble::ui::editor::{EditorConfirm, EditorTextEdit, EditorTool};
    use rex_rumble::validation::get_editor_validation_with_triggers;

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 42);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);
    ed.paint_rect(&mut gs, 5, 5, 6, 6, '.', false);

    // 1. Hollow Room + Undo + Redo
    let before_room = ed.grid.clone();
    ed.paint_rect(&mut gs, 4, 4, 7, 7, '#', true);
    assert_eq!(ed.grid[4].chars().nth(4), Some('#'));
    assert_eq!(ed.grid[5].chars().nth(5), Some('.')); // hollow interior
    assert!(ed.can_undo());
    ed.undo(&mut gs);
    assert_eq!(ed.grid, before_room);
    assert!(ed.can_redo());
    ed.redo(&mut gs);
    assert_eq!(ed.grid[4].chars().nth(4), Some('#'));

    // 2. Filled Rect + Flood Fill + Pick
    ed.paint_rect(&mut gs, 10, 4, 12, 6, 'W', false);
    assert_eq!(ed.grid[5].chars().nth(11), Some('W'));
    ed.flood_fill(&mut gs, 5, 5, '$');
    assert_eq!(ed.grid[5].chars().nth(5), Some('$'));
    assert_eq!(ed.grid[6].chars().nth(6), Some('$'));
    ed.tool = EditorTool::Pick;
    ed.pick_at(5, 5);
    assert_eq!(ed.active_char, '$');
    assert_eq!(ed.tool, EditorTool::Brush);

    // 3. ShrinkSize prompts confirmation when cropping non-empty tiles
    ed.open(&mut gs, 3); // 32x32 Glassmere Lake
    ed.apply_action(&mut gs, EditorAction::CycleSize); // wraps 32 -> 24
    assert_eq!(ed.confirm, EditorConfirm::ShrinkSize);
    assert_eq!(ed.dims(), (32, 32));
    ed.apply_action(&mut gs, EditorAction::CancelConfirm);
    assert_eq!(ed.confirm, EditorConfirm::None);
    assert_eq!(ed.dims(), (32, 32));

    // 4. Text edit enum supports FloorSub & TriggerMsg
    ed.apply_action(&mut gs, EditorAction::FocusSub);
    assert_eq!(ed.text_edit, EditorTextEdit::FloorSub);
    ed.apply_action(&mut gs, EditorAction::FocusTriggerMsg);
    assert_eq!(ed.text_edit, EditorTextEdit::TriggerMsg);

    // 5. Validation issue_tiles highlights cramped Mosasaurus, double-lava choke, & unreachable egg
    let grid = vec![
        "LLLLLLLLLLLLLLLL".to_string(),
        "L.P.v...L.L..$.L".to_string(),
        "L.......L.L..E.L".to_string(),
        "L.......LLLLLLLL".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "L..............L".to_string(),
        "LLLLLLLLLLLLLLLL".to_string(),
    ];
    let val = get_editor_validation_with_triggers(&grid, ExitGoal::None, false, false, &[]);
    assert!(val.issue_tiles.contains_key(&(1 * 16 + 4)), "cramped mosa flagged");
    assert!(val.issue_tiles.contains_key(&(1 * 16 + 9)), "1-tile double-lava choke flagged");
    assert!(val.issue_tiles.contains_key(&(1 * 16 + 13)), "unreachable egg flagged");
    assert!(val.warnings.iter().any(|w| w.contains("lava choke")));
}

#[test]
fn editor_confirm_modal_hitboxes_and_campaign_audit() {
    use rex_rumble::assets::load_fredoka_font;
    use rex_rumble::levels::{goal_of, ExitGoal};
    use rex_rumble::ui::editor::{draw_editor, EditorAction, EditorConfirm};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};
    use rex_rumble::validation::get_editor_validation_with_triggers;

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 7);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);

    // Trigger Reset confirmation modal and verify both buttons are present in hitboxes
    // even though their rects overlap the map grid region.
    ed.apply_action(&mut gs, EditorAction::ResetFloor);
    assert_eq!(ed.confirm, EditorConfirm::Reset);
    let font = load_fredoka_font().unwrap();
    let mut fonts = FontCache::new(font);
    let mut cv = Canvas::new(UW, UH);
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);
    let confirm_hb = ed
        .hitboxes
        .iter()
        .find(|h| matches!(h.action, EditorAction::ConfirmReset))
        .expect("ConfirmReset button hitbox missing");
    let cancel_hb = ed
        .hitboxes
        .iter()
        .find(|h| matches!(h.action, EditorAction::CancelConfirm))
        .expect("CancelConfirm button hitbox missing");
    // Confirm the modal buttons actually overlap the grid (the exact bug that swallowed clicks).
    assert!(ed.cell_from_point(confirm_hb.rect.x + 10, confirm_hb.rect.y + 10).is_some());
    ed.apply_action(&mut gs, cancel_hb.action.clone());
    assert_eq!(ed.confirm, EditorConfirm::None);

    // Door-against-wall check flags broken doors (like old F6).
    let broken_door_grid = vec![
        "BBBBBBBBBBBBBBBB".to_string(),
        "B.P..B=B.....E.B".to_string(),
        "B....BBB.......B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "B..............B".to_string(),
        "BBBBBBBBBBBBBBBB".to_string(),
    ];
    let bad_val = get_editor_validation_with_triggers(&broken_door_grid, ExitGoal::None, false, false, &[]);
    assert!(!bad_val.valid);
    assert!(bad_val.errors.iter().any(|e| e.contains("solid wall")));

    // Audit all 7 factory floors: 0 errors, 0 warnings, exact container spacing.
    let mut total_u = 0usize;
    let mut total_h = 0usize;
    for (i, lvl) in gs.levels.iter().enumerate() {
        let v = get_editor_validation_with_triggers(
            &lvl.grid,
            goal_of(lvl),
            lvl.boss_key,
            lvl.floor == "water",
            &lvl.triggers,
        );
        assert!(
            v.errors.is_empty() && v.warnings.is_empty(),
            "Floor {} ({}) failed audit: errors={:?}, warnings={:?}",
            i + 1,
            lvl.name,
            v.errors,
            v.warnings
        );
        let count_ch = |ch: char| -> usize {
            lvl.grid.iter().map(|r| r.chars().filter(|&c| c == ch).count()).sum::<usize>()
                + lvl.triggers.iter().filter(|t| t.spawn_ch == ch).count()
        };
        let s_cnt = count_ch('s');
        let u_cnt = count_ch('U');
        let h_cnt = count_ch('H');
        if i == 0 {
            assert_eq!(s_cnt + u_cnt + h_cnt, 0, "F1 must have no stars or containers");
        }
        if i == 1 || i == 4 {
            assert_eq!(u_cnt, 1, "F{} must grant 1 Star Container", i + 1);
        }
        if i == 1 || i == 3 {
            assert_eq!(h_cnt, 1, "F{} must grant 1 Heart Container", i + 1);
        }
        total_u += u_cnt;
        total_h += h_cnt;
    }
    assert_eq!(total_u, 2, "Campaign should have exactly 2 Star Containers (1->2->3)");
    assert_eq!(total_h, 2, "Campaign should have exactly 2 Heart Containers (3->4->5)");

    // Non-boss enemies must not drop Star/Heart Containers; bosses may via linked KillEnemy trigger.
    use rex_rumble::levels::{SpawnAt, SpawnTrigger, TriggerCond};
    let drop_grid = vec![
        "################".to_string(),
        "#P..t....C...$E#".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
        "################".to_string(),
    ];
    let non_boss_tr = SpawnTrigger {
        id: 1,
        cond: TriggerCond::KillEnemy,
        target_x: 4,
        target_y: 1,
        target_ch: None,
        after_id: None,
        delay: 0.4,
        spawn_ch: 'U',
        count: 1,
        at: SpawnAt::OnEnemy,
        spawn_x: 4,
        spawn_y: 1,
        msg: String::new(),
    };
    let nb_val = get_editor_validation_with_triggers(&drop_grid, ExitGoal::None, false, false, &[non_boss_tr]);
    assert!(
        nb_val.warnings.iter().any(|w| w.contains("only bosses may drop")),
        "expected non-boss container drop warning, got {:?}",
        nb_val.warnings
    );
    assert!(nb_val.issue_tiles.contains_key(&(16 + 4)));

    let boss_tr_u = SpawnTrigger {
        id: 2,
        cond: TriggerCond::KillEnemy,
        target_x: 9,
        target_y: 1,
        target_ch: None,
        after_id: None,
        delay: 0.4,
        spawn_ch: 'U',
        count: 1,
        at: SpawnAt::OnEnemy,
        spawn_x: 9,
        spawn_y: 1,
        msg: String::new(),
    };
    let boss_tr_h = SpawnTrigger {
        id: 3,
        cond: TriggerCond::KillEnemy,
        target_x: 9,
        target_y: 1,
        target_ch: None,
        after_id: None,
        delay: 0.4,
        spawn_ch: 'H',
        count: 1,
        at: SpawnAt::OnEnemy,
        spawn_x: 9,
        spawn_y: 1,
        msg: String::new(),
    };
    let b_val = get_editor_validation_with_triggers(&drop_grid, ExitGoal::None, false, false, &[boss_tr_u, boss_tr_h]);
    assert!(b_val.errors.is_empty() && b_val.warnings.is_empty(), "boss container drops must be clean: {:?}", b_val.warnings);
}

#[test]
fn editor_validation_modal_fits_and_lists_errors() {
    use rex_rumble::assets::load_fredoka_font;
    use rex_rumble::ui::editor::{draw_editor, EditorAction, EditorConfirm};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 7);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);
    // Introduce real validation errors: blocked doors + missing exit.
    ed.grid[1] = "%P..%.%.....%.%.....%%%%".to_string();
    ed.grid[2] = "%...%=%.....%=%.....%%%%".to_string();
    ed.grid[3] = "%...%%%.....%%%.....%%%%".to_string();
    for row in &mut ed.grid {
        *row = row.replace('E', ".");
    }
    ed.confirm = EditorConfirm::PlaytestWithErrors;
    ed.confirm_yes = true;

    let mut fonts = FontCache::new(load_fredoka_font().unwrap());
    assert!(
        fonts.measure("This floor has validation errors. Playtest anyway?", 14) < 580.0,
        "modal title must fit inside 620px modal"
    );
    let mut cv = Canvas::new(UW, UH);
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);
    let play_hb = ed
        .hitboxes
        .iter()
        .find(|h| matches!(h.action, EditorAction::ConfirmPlaytest))
        .expect("ConfirmPlaytest hitbox");
    let cancel_hb = ed
        .hitboxes
        .iter()
        .find(|h| matches!(h.action, EditorAction::CancelConfirm))
        .expect("CancelConfirm hitbox");
    assert!(play_hb.rect.x >= 170 && cancel_hb.rect.x + cancel_hb.rect.w <= 790);
    assert!(play_hb.rect.y + play_hb.rect.h <= UH as i32);
}

#[test]
#[ignore]
fn export_editor_modal_preview_png() {
    use rex_rumble::assets::load_fredoka_font;
    use rex_rumble::ui::editor::{draw_editor, EditorConfirm};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 7);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);
    // Real validation errors (blocked doors + missing exit) so modal lists real messages.
    ed.grid[1] = "%P..%.%.....%.%.....%%%%".to_string();
    ed.grid[2] = "%...%=%.....%=%.....%%%%".to_string();
    ed.grid[3] = "%...%%%.....%%%.....%%%%".to_string();
    for row in &mut ed.grid {
        *row = row.replace('E', ".");
    }
    ed.confirm = EditorConfirm::PlaytestWithErrors;
    ed.confirm_yes = true;
    let mut fonts = FontCache::new(load_fredoka_font().unwrap());
    let mut cv = Canvas::new(UW, UH);
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);

    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    std::fs::create_dir_all(out_dir).unwrap();
    let out_path = format!("{out_dir}/editor_validation_modal.png");
    let file = std::fs::File::create(&out_path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), UW as u32, UH as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    let mut rgba = Vec::with_capacity(UW * UH * 4);
    for &px in &cv.buf {
        rgba.push((px & 0xff) as u8);
        rgba.push(((px >> 8) & 0xff) as u8);
        rgba.push(((px >> 16) & 0xff) as u8);
        rgba.push(255);
    }
    writer.write_image_data(&rgba).unwrap();
    println!("Wrote {out_path}");
}

#[test]
fn editor_mood_cycler_persists_and_fits_layout() {
    use rex_rumble::assets::load_fredoka_font;
    use rex_rumble::constants::MOOD_IDS;
    use rex_rumble::levels::clean_level;
    use rex_rumble::ui::editor::draw_editor;
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 7);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);

    let start_mood = gs.levels[0].mood.clone();
    let start_idx = MOOD_IDS.iter().position(|&m| m == start_mood.as_str()).unwrap_or(0);
    ed.apply_action(&mut gs, EditorAction::CycleMood);
    assert_eq!(gs.levels[0].mood, MOOD_IDS[(start_idx + 1) % MOOD_IDS.len()]);

    // Round-trip through JSON & clean_level
    let json: serde_json::Value = serde_json::to_value(&gs.levels[0]).expect("serialize level");
    let cleaned = clean_level(&json, &load_factory_levels()[0]).expect("clean_level");
    assert_eq!(cleaned.mood, gs.levels[0].mood);

    // Render and confirm Row-3 hitboxes (H slider, Mood, Goal) do not overlap each other.
    let mut fonts = FontCache::new(load_fredoka_font().unwrap());
    let mut cv = Canvas::new(UW, UH);
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);
    let row3: Vec<_> = ed
        .hitboxes
        .iter()
        .filter(|h| matches!(h.action, EditorAction::AdjustCeilH(_) | EditorAction::CycleMood | EditorAction::CycleGoal))
        .collect();
    assert_eq!(row3.len(), 3, "expected H slider, Mood, and Goal on Row 3");
    for i in 0..row3.len() {
        for j in (i + 1)..row3.len() {
            let a = row3[i].rect;
            let b = row3[j].rect;
            let ox = a.x < b.x + b.w && a.x + a.w > b.x;
            let oy = a.y < b.y + b.h && a.y + a.h > b.y;
            assert!(!(ox && oy), "Row-3 hitboxes overlap: {:?} vs {:?}", a, b);
        }
    }
}

#[test]
#[ignore]
fn export_editor_mood_preview_png() {
    use rex_rumble::assets::load_fredoka_font;
    use rex_rumble::ui::editor::draw_editor;
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 7);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);
    let mut fonts = FontCache::new(load_fredoka_font().unwrap());
    let mut cv = Canvas::new(UW, UH);
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);
    let out_path = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch/vis_editor_mood.png";
    let file = std::fs::File::create(out_path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), UW as u32, UH as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    let mut rgba = Vec::with_capacity(UW * UH * 4);
    for &px in &cv.buf {
        rgba.push((px & 0xff) as u8);
        rgba.push(((px >> 8) & 0xff) as u8);
        rgba.push(((px >> 16) & 0xff) as u8);
        rgba.push(255);
    }
    writer.write_image_data(&rgba).unwrap();
}

#[test]
fn share_code_roundtrip_and_unified_import() {
    use rex_rumble::levels::{encode_share_code, make_share_url, parse_import_level};

    let factory = load_factory_levels();
    for lvl in &factory {
        let code = encode_share_code(lvl);
        assert!(code.starts_with("REX1:"), "share code must start with REX1:");
        assert!(
            code.len() < 4000,
            "share code for '{}' too long for URLs: {} chars",
            lvl.name,
            code.len()
        );
        let decoded = parse_import_level(&code, &factory[0]).expect("decode REX1 code");
        assert_eq!(decoded.name, lvl.name);
        assert_eq!(decoded.floor, lvl.floor);
        assert_eq!(decoded.ceil, lvl.ceil);
        assert_eq!(decoded.mood, lvl.mood);
        assert_eq!(decoded.goal_enum(), lvl.goal_enum());
        assert_eq!(decoded.boss_key, lvl.boss_key);
        assert_eq!(decoded.music, lvl.music);
        assert_eq!(decoded.triggers.len(), lvl.triggers.len());
        assert_eq!(decoded.grid, lvl.grid);

        // Full share URL with trailing query/hash noise
        let url = format!("{}&utm=test#top", make_share_url(lvl));
        let from_url = parse_import_level(&url, &factory[0]).expect("decode share URL");
        assert_eq!(from_url.grid, lvl.grid);
        assert_eq!(from_url.name, lvl.name);
    }

    // Wrapped with whitespace & newlines
    let code = encode_share_code(&factory[1]);
    let wrapped = format!("Check out my floor:\n  {code}  \n");
    let from_wrapped = parse_import_level(&wrapped, &factory[0]).expect("decode wrapped code");
    assert_eq!(from_wrapped.name, factory[1].name);

    // JSON with mood preserved
    let json = serde_json::to_string_pretty(&factory[3]).unwrap();
    let from_json = parse_import_level(&json, &factory[0]).expect("decode JSON");
    assert_eq!(from_json.mood, factory[3].mood);
    assert_eq!(from_json.grid, factory[3].grid);

    // Raw ASCII grid
    let raw_grid = factory[0].grid.join("\n");
    let from_grid = parse_import_level(&raw_grid, &factory[0]).expect("decode raw grid");
    assert_eq!(from_grid.grid, factory[0].grid);

    // Invalid strings return None
    assert!(parse_import_level("", &factory[0]).is_none());
    assert!(parse_import_level("REX1:!!!not-base64!!!", &factory[0]).is_none());
    assert!(parse_import_level("hello world", &factory[0]).is_none());
}

#[test]
fn editor_eraser_and_export_import_modals() {
    use rex_rumble::ui::editor::{EditorModal, EditorTextEdit, EditorTool};

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 9);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);

    // Eraser tool clears tiles to '.' without changing active_char
    ed.active_char = 'O';
    ed.apply_action(&mut gs, EditorAction::SetTool(EditorTool::Erase));
    assert_eq!(ed.tool, EditorTool::Erase);
    assert_eq!(ed.effective_paint_char(false), '.');
    assert_eq!(ed.active_char, 'O');
    ed.paint_cell(&mut gs, 2, 2, ed.effective_paint_char(false));
    assert_eq!(ed.grid[2].chars().nth(2), Some('.'));

    // Selecting a palette tile restores Brush
    ed.apply_action(&mut gs, EditorAction::SelectTile('W'));
    assert_eq!(ed.tool, EditorTool::Brush);
    assert_eq!(ed.active_char, 'W');

    // Export modal opens with visible compact REX1 code & URL
    gs.levels[0].name = "Exported Canopy".to_string();
    ed.apply_action(&mut gs, EditorAction::ExportJson);
    assert_eq!(ed.modal, EditorModal::Export);
    assert!(ed.export_code.starts_with("REX1:"));
    assert!(ed.export_url.contains("?level=REX1:"));
    let exported_code = ed.export_code.clone();
    ed.apply_action(&mut gs, EditorAction::CloseModal);
    assert_eq!(ed.modal, EditorModal::None);

    // Import modal starts empty, rejects invalid input while staying open, then imports valid code
    ed.apply_action(&mut gs, EditorAction::ImportJson);
    assert_eq!(ed.modal, EditorModal::Import);
    assert_eq!(ed.text_edit, EditorTextEdit::ImportCode);
    assert!(ed.import_buf.is_empty());

    ed.set_import_text("REX1:bad");
    assert!(!ed.confirm_import_modal(&mut gs));
    assert_eq!(ed.modal, EditorModal::Import);
    assert!(!ed.modal_status_ok);

    gs.levels[0].name = "Other".to_string();
    ed.set_import_text(&exported_code);
    assert!(ed.confirm_import_modal(&mut gs));
    assert_eq!(ed.modal, EditorModal::None);
    assert_eq!(ed.text_edit, EditorTextEdit::None);
    assert_eq!(gs.levels[0].name, "Exported Canopy");
}

#[test]
#[ignore]
fn export_replay_and_sharing_previews() {
    use rex_rumble::assets::load_fredoka_font;
    use rex_rumble::storage::FloorBest;
    use rex_rumble::ui::editor::{draw_editor, EditorPanel, EditorTool};
    use rex_rumble::ui::menus::{draw_menu, MenuState};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};
    use rex_rumble::world::GameMode;

    let write_png = |path: &str, px: &[u32]| {
        let file = std::fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), UW as u32, UH as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        let mut rgba = Vec::with_capacity(UW * UH * 4);
        for &p in px {
            rgba.push((p & 0xff) as u8);
            rgba.push(((p >> 8) & 0xff) as u8);
            rgba.push(((p >> 16) & 0xff) as u8);
            rgba.push(255);
        }
        wr.write_image_data(&rgba).unwrap();
    };
    let out_dir = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/scratch";
    let mut fonts = FontCache::new(load_fredoka_font().unwrap());
    let mut cv = Canvas::new(UW, UH);

    let mut gs = GameState::new(load_factory_levels(), Default::default(), 7);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);

    // 1. Editor with Eraser tool active
    ed.apply_action(&mut gs, EditorAction::SetTool(EditorTool::Erase));
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);
    write_png(&format!("{out_dir}/ui_editor_eraser.png"), &cv.buf);

    // 2. Editor Export modal
    ed.apply_action(&mut gs, EditorAction::ExportJson);
    let sample_code = ed.export_code.clone();
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);
    write_png(&format!("{out_dir}/ui_editor_export_modal.png"), &cv.buf);

    // 3. Editor Import modal with live validation preview
    ed.apply_action(&mut gs, EditorAction::ImportJson);
    ed.set_import_text(&sample_code);
    draw_editor(&mut cv, &mut fonts, &gs, &mut ed);
    write_png(&format!("{out_dir}/ui_editor_import_modal.png"), &cv.buf);

    // 4. Victory / Run Summary screen
    let mut ms = MenuState::default();
    gs.set.floor_best = vec![
        FloorBest { score: 2450, rank: "S".to_string() },
        FloorBest { score: 2110, rank: "A".to_string() },
        FloorBest { score: 2680, rank: "S".to_string() },
        FloorBest { score: 1940, rank: "B".to_string() },
        FloorBest { score: 3120, rank: "S".to_string() },
        FloorBest { score: 2890, rank: "A".to_string() },
        FloorBest { score: 3440, rank: "S".to_string() },
    ];
    gs.run_floors = gs.set.floor_best.iter().cloned().map(Some).collect();
    gs.total_score = 18630;
    gs.victory_new_record = true;
    gs.set.unlocked_floor = 6;
    gs.set.campaign_cleared = true;
    gs.mode = GameMode::Victory;
    cv.clear(0xff0b_1a13);
    draw_menu(&mut cv, &mut fonts, &gs, &mut ms);
    write_png(&format!("{out_dir}/ui_victory_summary.png"), &cv.buf);

    // 5. Floor Select / Rank-Chase screen (partial progress so both ranked & locked states show)
    gs.set.campaign_cleared = false;
    gs.set.unlocked_floor = 4;
    gs.set.floor_best[5] = FloorBest::default();
    gs.set.floor_best[6] = FloorBest::default();
    gs.mode = GameMode::FloorSelect;
    ms.focus = 1;
    cv.clear(0xff0b_1a13);
    draw_menu(&mut cv, &mut fonts, &gs, &mut ms);
    write_png(&format!("{out_dir}/ui_floor_select.png"), &cv.buf);

    // 6. Editor Floors tab preview: tinted default grass + mud patch + wooden cabin interior with egg!
    let mut gs2 = GameState::new(load_factory_levels(), Default::default(), 13);
    gs2.persist_saves = false;
    let mut ed2 = EditorState::default();
    ed2.open(&mut gs2, 0);
    // Paint a small wooden cabin in the open glade with an egg inside, and a mud patch in front
    ed2.paint_rect(&mut gs2, 2, 11, 6, 15, 'W', true);
    ed2.paint_cell(&mut gs2, 4, 11, '=');
    ed2.paint_cell(&mut gs2, 4, 13, '$');
    ed2.apply_action(&mut gs2, EditorAction::SetPanel(EditorPanel::Floors));
    ed2.apply_action(&mut gs2, EditorAction::SelectFloorPaint('d')); // Wood floorboards
    ed2.paint_rect(&mut gs2, 3, 12, 5, 14, 'd', false);
    ed2.paint_cell(&mut gs2, 4, 11, 'd');
    ed2.apply_action(&mut gs2, EditorAction::SelectFloorPaint('m')); // Organic mud patch
    ed2.paint_rect(&mut gs2, 3, 7, 7, 10, 'm', false);
    ed2.paint_cell(&mut gs2, 2, 8, 'm');
    ed2.paint_cell(&mut gs2, 8, 9, 'm');
    draw_editor(&mut cv, &mut fonts, &gs2, &mut ed2);
    write_png(&format!("{out_dir}/ui_editor_floors_tab.png"), &cv.buf);

    // 7. In-game 3D render showing grass -> organic mud patch -> crisp wooden cabin floor with egg inside!
    let art = rex_rumble::assets::ArtBank::load_embedded().unwrap();
    ed2.apply_action(&mut gs2, EditorAction::SetPanel(EditorPanel::Palette));
    ed2.paint_cell(&mut gs2, 4, 7, '.');
    ed2.paint_cell(&mut gs2, 4, 8, '.');
    ed2.paint_cell(&mut gs2, 4, 9, '.');
    ed2.paint_cell(&mut gs2, 4, 10, '.');
    ed2.save_current(&mut gs2);
    gs2.load_level(0, false);
    gs2.mode = GameMode::Play;
    gs2.player.view = 0.0;
    gs2.player.x = 4.5;
    gs2.player.y = 5.8;
    gs2.player.ang = std::f32::consts::FRAC_PI_2;
    gs2.player.update_basis();
    if let Some(ref mut w) = gs2.world {
        let door_idx = 11 * w.width + 4;
        if let Some(d) = w.doors.get_mut(&door_idx) {
            d.open = 1.0;
        }
    }
    let w = gs2.world.as_ref().unwrap();
    let cam = rex_rumble::render::camera(&gs2.player, w, 0.0);
    let mut wbuf = vec![0u32; rex_rumble::constants::RW * rex_rumble::constants::RH];
    let mut zbuf = [0.0f32; rex_rumble::constants::RW];
    rex_rumble::render::render_world(
        w,
        &gs2.player,
        &cam,
        &art,
        (&mut wbuf[..]).try_into().unwrap(),
        &mut zbuf,
    );
    cv.blit_world_2x((&wbuf[..]).try_into().unwrap());
    write_png(&format!("{out_dir}/vis_per_tile_floors_3d.png"), &cv.buf);
}

#[test]
fn per_tile_floor_layer_paint_undo_share_and_render() {
    use rex_rumble::levels::{encode_share_code, parse_import_level};
    use rex_rumble::ui::editor::EditorPanel;
    use rex_rumble::world::build_level;

    let factory = load_factory_levels();
    let mut gs = GameState::new(factory.clone(), Default::default(), 21);
    gs.persist_saves = false;
    let mut ed = EditorState::default();
    ed.open(&mut gs, 0);

    // Place an Egg '$' at (5, 5), then switch to Floors tab and paint Wood 'd' underneath it.
    ed.paint_cell(&mut gs, 5, 5, '$');
    ed.apply_action(&mut gs, EditorAction::SetPanel(EditorPanel::Floors));
    ed.apply_action(&mut gs, EditorAction::SelectFloorPaint('d'));
    ed.push_undo(&gs);
    ed.paint_cell(&mut gs, 5, 5, 'd');
    ed.paint_cell(&mut gs, 6, 5, 'm');
    ed.end_stroke(&mut gs);

    // Entity layer stays untouched while floor layer holds overrides!
    assert_eq!(ed.grid[5].chars().nth(5), Some('$'));
    assert_eq!(ed.floors[5].chars().nth(5), Some('d'));
    assert_eq!(ed.floors[5].chars().nth(6), Some('m'));
    assert_eq!(ed.floor_override_count(), 2);

    // Undo / Redo restores both layers
    ed.undo(&mut gs);
    assert_eq!(ed.floors[5].chars().nth(5), Some('.'));
    assert_eq!(ed.grid[5].chars().nth(5), Some('$'));
    ed.redo(&mut gs);
    assert_eq!(ed.floors[5].chars().nth(5), Some('d'));
    assert_eq!(ed.floors[5].chars().nth(6), Some('m'));

    // Resize preserves interior floor overrides
    ed.resize_floor(&mut gs, 28, 28);
    assert_eq!(ed.floors[5].chars().nth(5), Some('d'));
    assert_eq!(ed.floors[5].chars().nth(6), Some('m'));

    // REX1 share code & JSON round-trip preserve floor overrides
    let code = encode_share_code(&gs.levels[0]);
    let from_code = parse_import_level(&code, &factory[0]).expect("decode REX1 with floors");
    assert_eq!(from_code.floors[5].chars().nth(5), Some('d'));
    assert_eq!(from_code.floors[5].chars().nth(6), Some('m'));
    let json = ed.export_json(&gs);
    let from_json = parse_import_level(&json, &factory[0]).expect("decode JSON with floors");
    assert_eq!(from_json.floors[5].chars().nth(5), Some('d'));

    // World builds mixed_floor = true and reports exact per-tile floor_key_at
    let mut rng = rex_rumble::math::Rng::new(9);
    let w = build_level(0, &from_code, &mut rng);
    assert!(w.mixed_floor);
    assert_eq!(w.floor_key_at(5.5, 5.5), "wood");
    assert_eq!(w.floor_key_at(6.5, 5.5), "mud");
    assert_eq!(w.floor_key_at(4.5, 5.5), "grass");
}
