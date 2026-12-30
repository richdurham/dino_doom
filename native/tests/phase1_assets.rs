use rex_rumble::assets::{decode_roar_mp3, load_fredoka_font, ArtBank};
use rex_rumble::levels::load_factory_levels;

#[test]
fn embedded_assets_decode_cleanly() {
    let art = ArtBank::load_embedded().expect("ArtBank::load_embedded failed");
    assert!(art.textures.len() >= 24, "expected 24+ textures, got {}", art.textures.len());
    let surf = art.textures.get("water_surf").expect("missing water_surf texture");
    assert!(
        surf.shades[7].iter().any(|&p| {
            let a = p >> 24;
            a > 0 && a < 255
        }),
        "water_surf should contain translucent alpha pixels"
    );
    assert_eq!(art.icons.len(), 4, "expected 4 icons");
    assert!(art.sprites.len() >= 40, "expected 40+ sprite banks, got {}", art.sprites.len());

    // Check sky metadata
    let sky = art.tex("sky");
    assert!(sky.flat_lit, "sky should be flat_lit");
    assert!(
        (sky.unit_scale - sky.w as f32 / 6.0).abs() < 1e-4,
        "sky unit_scale = {} for width {}",
        sky.unit_scale,
        sky.w
    );

    // Check spino has 6 frames, rex has 10 frames, and trees have multi-angle swaying frames
    assert_eq!(art.sprites.get("spino").unwrap().len(), 6);
    assert_eq!(art.sprites.get("spino_side").unwrap().len(), 6);
    assert_eq!(art.sprites.get("spino_back").unwrap().len(), 6);
    assert_eq!(art.sprites.get("rex").unwrap().len(), 10);
    for key in ["tree", "tree_side", "tree_back"] {
        let frames = art.sprites.get(key).unwrap_or_else(|| panic!("missing {key}"));
        assert_eq!(frames.len(), 2, "{key} should have 2 sway frames");
        for f in frames {
            assert_eq!((f.w, f.h), (128, 128), "{key} frame dimensions");
        }
    }

    // Check 1st-person viewmodel sprites
    let fp_claw = art.sprites.get("fp_claw").expect("missing fp_claw");
    assert_eq!(fp_claw.len(), 4);
    for f in fp_claw {
        assert_eq!((f.w, f.h), (320, 180));
    }
    let fp_top = art.sprites.get("fp_jaw_top").expect("missing fp_jaw_top");
    assert_eq!(fp_top.len(), 1);
    assert_eq!((fp_top[0].w, fp_top[0].h), (320, 90));
    let fp_bot = art.sprites.get("fp_jaw_bot").expect("missing fp_jaw_bot");
    assert_eq!(fp_bot.len(), 1);
    assert_eq!((fp_bot[0].w, fp_bot[0].h), (320, 90));

    // Ensure every texture has power-of-2 width (>= 64), is square unless vertically 3-sliced, and is non-empty
    for (name, tex) in &art.textures {
        assert!(tex.w.is_power_of_two() && tex.w >= 64, "tex {name} width {}", tex.w);
        assert!(tex.h.is_power_of_two() && tex.h >= 64, "tex {name} height {}", tex.h);
        assert!(
            tex.h == tex.w || tex.is_v_sliced(),
            "tex {name} must be square or vertically 3-sliced (got {}x{}, top={}, bot={})",
            tex.w, tex.h, tex.top_px, tex.bot_px
        );
        assert!(tex.shades[7].iter().any(|&p| p != 0), "tex {name} empty");
    }
    for name in ["mud", "iron", "door", "keydoor", "vinedoor", "bonegate"] {
        let tex = art.textures.get(name).unwrap_or_else(|| panic!("missing {name}"));
        assert!(tex.is_v_sliced(), "expected {name} to be vertically 3-sliced");
        assert_eq!((tex.w, tex.h), (128, 256), "{name} strip dims");
    }
    assert!(art.textures.contains_key("wood_floor"), "missing dedicated wood_floor texture");
    assert!(art.tex("forest").full_height && art.tex("shore").full_height);
    for (name, frames) in &art.sprites {
        for (i, f) in frames.iter().enumerate() {
            assert!(f.px.iter().any(|&p| p != 0), "sprite {name}_{i} empty");
        }
    }
}

#[test]
fn fredoka_font_loads_and_rasterizes() {
    let font = load_fredoka_font().expect("load_fredoka_font failed");
    let (metrics, bitmap) = font.rasterize('R', 24.0);
    assert!(metrics.width > 0 && metrics.height > 0);
    assert!(bitmap.iter().any(|&a| a > 0));
}

#[test]
fn roar_mp3_decodes_finite_samples() {
    let (samples, sr) = decode_roar_mp3().expect("decode_roar_mp3 failed");
    assert!(sr == 44100 || sr == 48000 || sr == 22050, "unexpected sample rate {sr}");
    assert!(samples.len() > 10_000, "too few roar samples: {}", samples.len());
    assert!(samples.iter().all(|s| s.is_finite()), "roar has non-finite samples");
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.1, "roar peak too quiet: {peak}");
}

#[test]
fn all_factory_levels_audit_clean() {
    let levels = load_factory_levels();
    assert_eq!(levels.len(), 7);
    for (i, lvl) in levels.iter().enumerate() {
        let (gw, gh) = lvl.dims();
        assert!(
            (rex_rumble::constants::MIN_MAP..=rex_rumble::constants::MAX_MAP).contains(&gw)
                && (rex_rumble::constants::MIN_MAP..=rex_rumble::constants::MAX_MAP).contains(&gh),
            "floor {i} dims {gw}x{gh} out of bounds"
        );
        assert_eq!(lvl.grid.len(), gh, "floor {i} row count");
        for (y, row) in lvl.grid.iter().enumerate() {
            assert_eq!(row.chars().count(), gw, "floor {i} row {y} length");
        }
        let val = rex_rumble::validation::get_editor_validation_with_triggers(
            &lvl.grid,
            lvl.goal_enum(),
            lvl.boss_key,
            lvl.floor == "water",
            &lvl.triggers,
        );
        assert!(
            val.valid && val.tree_issues.is_empty() && val.warnings.is_empty(),
            "floor {i} '{}' failed validation: errors={:?}, warnings={:?}, trees={}",
            lvl.name,
            val.errors,
            val.warnings,
            val.tree_issues.len()
        );
    }
}

#[test]
#[ignore]
fn render_font_specimen() {
    use rex_rumble::constants::{rgba, INK};
    use rex_rumble::ui::{Canvas, FontCache, TextAlign, UH, UW};
    use std::fs::File;
    use std::io::BufWriter;

    let font = load_fredoka_font().expect("load_fredoka_font failed");
    let mut fc = FontCache::new(font);
    let mut c = Canvas::new(UW, UH);
    c.draw_radial_menu_bg();

    // 1. Extruded arcade logo
    c.draw_logo(&mut fc, 480.0, 128.0, 0.0);

    // 2. HUD arcade samples
    c.draw_text_arcade(
        &mut fc,
        "Verdant Canopy",
        480.0,
        242.0,
        22,
        rgba(0xff, 0xff, 0xff, 255),
        rgba(0xf7, 0xf0, 0xdd, 255),
        rgba(0xc9, 0xd8, 0xcc, 255),
        INK,
        TextAlign::Center,
        1.0,
    );
    c.draw_text_arcade(
        &mut fc,
        "2/8",
        110.0,
        286.0,
        30,
        rgba(0xff, 0xff, 0xff, 255),
        rgba(0xff, 0xf6, 0xd8, 255),
        rgba(0xe0, 0xcf, 0xb0, 255),
        INK,
        TextAlign::Left,
        1.0,
    );
    c.draw_text_arcade(
        &mut fc,
        "530",
        240.0,
        286.0,
        30,
        rgba(0xff, 0xf5, 0xb8, 255),
        rgba(0xff, 0xd2, 0x3f, 255),
        rgba(0xe6, 0x9a, 0x1c, 255),
        INK,
        TextAlign::Left,
        1.0,
    );
    c.draw_text_arcade(
        &mut fc,
        "Floor Clear!",
        560.0,
        286.0,
        34,
        rgba(0xff, 0xf5, 0xb8, 255),
        rgba(0xff, 0xd2, 0x3f, 255),
        rgba(0xe6, 0x9a, 0x1c, 255),
        INK,
        TextAlign::Center,
        1.0,
    );
    c.draw_text_outlined(&mut fc, "Roar (R)", 810.0, 286.0, 20, rgba(0xff, 0xf6, 0xd8, 255), INK, 2, TextAlign::Center, 1.0);

    // 3. Menu buttons & editor button labels
    let btn_specs = [
        (90, 326, 150, 46, "Play", false, 20),
        (258, 326, 190, 46, "Continue", false, 20),
        (466, 326, 180, 46, "Settings", true, 17),
        (664, 326, 180, 46, "Controls", true, 17),
    ];
    for (x, y, w, h, lbl, ghost, fpx) in btn_specs {
        let rad = h / 2;
        c.fill_rounded_rect(x, y + 4, w, h, rad, INK);
        if ghost {
            c.fill_rounded_rect(x, y, w, h, rad, rgba(13, 31, 24, 180));
            c.stroke_rounded_rect(x, y, w, h, rad, 2, rgba(247, 240, 221, 150));
            c.draw_text(&mut fc, lbl, x as f32 + w as f32 * 0.5, y as f32 + h as f32 * 0.5 + 2.0, fpx, INK, TextAlign::Center, 0.9);
            c.draw_text(&mut fc, lbl, x as f32 + w as f32 * 0.5, y as f32 + h as f32 * 0.5, fpx, rgba(0xf7, 0xf0, 0xdd, 255), TextAlign::Center, 1.0);
        } else {
            c.fill_rounded_rect(x, y, w, h, rad, rgba(0xff, 0xd2, 0x3f, 255));
            c.stroke_rounded_rect(x, y, w, h, rad, 3, INK);
            c.draw_text(&mut fc, lbl, x as f32 + w as f32 * 0.5, y as f32 + h as f32 * 0.5, fpx, INK, TextAlign::Center, 1.0);
        }
    }

    // Editor toolbar pill samples at scale 1 (px = 13)
    c.fill_rounded_rect(326, 386, 94, 26, 6, rgba(0x1d, 0x39, 0x2b, 255));
    c.stroke_rounded_rect(326, 386, 94, 26, 6, 1, rgba(255, 255, 255, 65));
    c.draw_text(&mut fc, "Ceil: canopy", 373.0, 399.0, 13, rgba(0xf7, 0xf0, 0xdd, 255), TextAlign::Center, 1.0);
    c.fill_rounded_rect(436, 386, 86, 26, 6, rgba(0xff, 0xd2, 0x3f, 255));
    c.draw_text(&mut fc, "Done (Esc)", 479.0, 399.0, 13, INK, TextAlign::Center, 1.0);
    c.draw_text_outlined(&mut fc, "Sound effects", 640.0, 399.0, 18, rgba(0xf7, 0xf0, 0xdd, 255), INK, 2, TextAlign::Center, 1.0);

    // 4. Full character sets
    let bone = rgba(0xf7, 0xf0, 0xdd, 255);
    let lime = rgba(0xa8, 0xdd, 0x6a, 255);
    c.draw_text_outlined(&mut fc, "ABCDEFGHIJKLMNOPQRSTUVWXYZ", 480.0, 442.0, 20, bone, INK, 2, TextAlign::Center, 1.0);
    c.draw_text_outlined(&mut fc, "abcdefghijklmnopqrstuvwxyz", 480.0, 474.0, 20, lime, INK, 2, TextAlign::Center, 1.0);
    c.draw_text_outlined(&mut fc, "0123456789 !?.,:;()[]+-*/•—×", 480.0, 508.0, 20, rgba(0xff, 0xd2, 0x3f, 255), INK, 2, TextAlign::Center, 1.0);

    let out_path = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/font_specimen.png";
    let file = File::create(out_path).expect("create specimen");
    let mut enc = png::Encoder::new(BufWriter::new(file), UW as u32, UH as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    let bytes: Vec<u8> = c.buf.iter().flat_map(|p| p.to_le_bytes()).collect();
    writer.write_image_data(&bytes).expect("png write");
}

#[test]
fn title_showcase_animates_and_renders() {
    use rex_rumble::constants::{RH, RW};
    use rex_rumble::render::TitleShowcase;

    let art = ArtBank::load_embedded().expect("ArtBank::load_embedded failed");
    let levels = load_factory_levels();
    let mut showcase = TitleShowcase::new(&levels[0]);
    let mut buf1 = vec![0u32; RW * RH];
    let mut buf2 = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];

    showcase.render(&art, (&mut buf1[..]).try_into().unwrap(), &mut zbuf);
    for _ in 0..60 {
        showcase.update(1.0 / 60.0);
    }
    showcase.render(&art, (&mut buf2[..]).try_into().unwrap(), &mut zbuf);

    assert!(buf1.iter().any(|&p| p != 0), "showcase frame 1 empty");
    assert_ne!(buf1, buf2, "showcase should animate over 60 frames");
}

#[test]
#[ignore]
fn render_title_preview() {
    use rex_rumble::constants::{RH, RW};
    use rex_rumble::render::TitleShowcase;
    use rex_rumble::storage::Settings;
    use rex_rumble::ui::menus::{draw_menu, MenuState};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};
    use rex_rumble::world::{GameMode, GameState};
    use std::fs::File;
    use std::io::BufWriter;

    let art = ArtBank::load_embedded().expect("ArtBank::load_embedded failed");
    let font = load_fredoka_font().expect("load_fredoka_font failed");
    let mut fc = FontCache::new(font);
    let levels = load_factory_levels();
    let mut showcase = TitleShowcase::new(&levels[0]);
    for _ in 0..45 {
        showcase.update(1.0 / 30.0);
    }
    let mut world_buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    showcase.render(&art, (&mut world_buf[..]).try_into().unwrap(), &mut zbuf);

    let mut c = Canvas::new(UW, UH);
    c.blit_world_2x((&world_buf[..]).try_into().unwrap());
    let mut gs = GameState::new(levels.clone(), Settings::default(), 0x1234);
    gs.mode = GameMode::Press;
    let mut ms = MenuState::default();
    ms.time = 1.5;
    draw_menu(&mut c, &mut fc, &gs, &mut ms);

    let out_path = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/title_screen_preview.png";
    let file = File::create(out_path).expect("create title preview");
    let mut enc = png::Encoder::new(BufWriter::new(file), UW as u32, UH as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    let bytes: Vec<u8> = c.buf.iter().flat_map(|p| p.to_le_bytes()).collect();
    writer.write_image_data(&bytes).expect("png write");
}

#[test]
#[ignore]
fn render_clear_preview() {
    use rex_rumble::constants::{RH, RW};
    use rex_rumble::render::TitleShowcase;
    use rex_rumble::storage::Settings;
    use rex_rumble::ui::menus::{draw_menu, MenuState};
    use rex_rumble::ui::{Canvas, FontCache, UH, UW};
    use rex_rumble::world::{FloorScoreReport, GameMode, GameState};
    use std::fs::File;
    use std::io::BufWriter;

    let art = ArtBank::load_embedded().expect("ArtBank::load_embedded failed");
    let font = load_fredoka_font().expect("load_fredoka_font failed");
    let mut fc = FontCache::new(font);
    let levels = load_factory_levels();
    let mut showcase = TitleShowcase::new(&levels[0]);
    for _ in 0..30 {
        showcase.update(1.0 / 30.0);
    }
    let mut world_buf = vec![0u32; RW * RH];
    let mut zbuf = [0.0f32; RW];
    showcase.render(&art, (&mut world_buf[..]).try_into().unwrap(), &mut zbuf);

    let mut c = Canvas::new(UW, UH);
    c.blit_world_2x((&world_buf[..]).try_into().unwrap());
    let mut gs = GameState::new(levels.clone(), Settings::default(), 0x1234);
    gs.mode = GameMode::Clear;
    gs.cur_level = 0;
    gs.total_score = 2646;
    gs.last_report = Some(FloorScoreReport {
        floor_idx: 0,
        floor_name: "Verdant Canopy".to_string(),
        easy: false,
        eggs: 8,
        eggs_total: 8,
        eggs_pts: 400,
        all_eggs_bonus: 500,
        scared: 6,
        dinos_total: 6,
        dinos_pts: 620,
        meat_pts: 30,
        dmg_dealt: 440,
        dmg_dealt_pts: 220,
        dmg_taken: 0,
        dmg_taken_pen: 0,
        no_hit_bonus: 300,
        interrupts: 2,
        interrupt_pts: 150,
        punish_bites: 1,
        punish_pts: 50,
        roar_stuns: 3,
        roar_stun_pts: 120,
        time_secs: 74.0,
        par_secs: 138.0,
        time_pts: 256,
        floor_bonus: 1596,
        floor_total: 2646,
        rank: "S",
        floor_best: 2646,
        is_new_best: true,
    });
    gs.skip_clear_tally();
    let mut ms = MenuState::default();
    draw_menu(&mut c, &mut fc, &gs, &mut ms);

    let out_path = "/Users/richdurham/.gemini/antigravity/brain/23255535-7081-40c0-90d9-67b2e0eb0539/clear_screen_preview.png";
    let file = File::create(out_path).expect("create clear preview");
    let mut enc = png::Encoder::new(BufWriter::new(file), UW as u32, UH as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    let bytes: Vec<u8> = c.buf.iter().flat_map(|p| p.to_le_bytes()).collect();
    writer.write_image_data(&bytes).expect("png write");
}
