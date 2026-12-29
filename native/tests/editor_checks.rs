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
