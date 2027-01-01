use std::collections::{HashMap, HashSet};

use crate::constants::{
    char_to_wall_tile, is_boss_tile, is_dino_tile, MOSA_MIN_WATER,
};
use crate::levels::{grid_dims, ExitGoal, SpawnAt, SpawnTrigger, TriggerCond};

#[derive(Debug, Clone)]
pub struct TreeIssue {
    pub x: usize,
    pub y: usize,
    pub door: bool,
    pub path: bool,
    pub desc: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct ValidationCounts {
    pub player: usize,
    pub exit: usize,
    pub eggs: usize,
    pub keys: usize,
    pub dinos: usize,
    pub trees: usize,
}

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub tree_issues: HashMap<usize, TreeIssue>,
    pub issue_tiles: HashMap<usize, &'static str>,
    pub counts: ValidationCounts,
}

fn tile_solid_for_check(tiles: &[u8], gw: usize, gh: usize, doors: &[usize], x: f32, y: f32) -> bool {
    if x < 0.0 || y < 0.0 || x >= gw as f32 || y >= gh as f32 {
        return true;
    }
    let idx = (y as usize) * gw + (x as usize);
    let t = tiles[idx];
    if t == 0 {
        return false;
    }
    if t == 6 || t == 7 {
        let _ = doors;
        return true;
    }
    true
}

pub fn is_doorway_path_raw(gw: usize, doors: &[usize], x: f32, y: f32) -> bool {
    let gx = x.floor() as isize;
    let gy = y.floor() as isize;
    for &idx in doors {
        let dx = (idx % gw) as isize;
        let dy = (idx / gw) as isize;
        if gx == dx && (gy - dy).abs() <= 2 {
            return true;
        }
        if gy == dy && (gx - dx).abs() <= 2 {
            return true;
        }
        if (gx - dx).abs() <= 1 && (gy - dy).abs() <= 1 {
            return true;
        }
        if (x - (dx as f32 + 0.5)).hypot(y - (dy as f32 + 0.5)) < 2.1 {
            return true;
        }
    }
    false
}

pub fn is_1_square_path_raw(tiles: &[u8], gw: usize, gh: usize, doors: &[usize], x: f32, y: f32) -> bool {
    let gx = x.floor();
    let gy = y.floor();
    if tile_solid_for_check(tiles, gw, gh, doors, gx, gy - 1.0)
        && tile_solid_for_check(tiles, gw, gh, doors, gx, gy + 1.0)
    {
        return true;
    }
    if tile_solid_for_check(tiles, gw, gh, doors, gx - 1.0, gy)
        && tile_solid_for_check(tiles, gw, gh, doors, gx + 1.0, gy)
    {
        return true;
    }
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = gx + dx as f32;
            let ny = gy + dy as f32;
            if !tile_solid_for_check(tiles, gw, gh, doors, nx, ny) {
                let h_sq = tile_solid_for_check(tiles, gw, gh, doors, nx, ny - 1.0)
                    && tile_solid_for_check(tiles, gw, gh, doors, nx, ny + 1.0);
                let v_sq = tile_solid_for_check(tiles, gw, gh, doors, nx - 1.0, ny)
                    && tile_solid_for_check(tiles, gw, gh, doors, nx + 1.0, ny);
                if (h_sq || v_sq) && (x - (nx + 0.5)).hypot(y - (ny + 0.5)) < 1.1 {
                    return true;
                }
            }
        }
    }
    false
}

pub fn is_blocked_passage_raw(tiles: &[u8], gw: usize, gh: usize, doors: &[usize], x: f32, y: f32) -> bool {
    is_doorway_path_raw(gw, doors, x, y) || is_1_square_path_raw(tiles, gw, gh, doors, x, y)
}

fn cramped_mosasaurs(grid: &[Vec<char>], tiles: &[u8], gw: usize, gh: usize, water_floor: bool) -> usize {
    let wet = |x: isize, y: isize| -> bool {
        if x < 0 || y < 0 || x >= gw as isize || y >= gh as isize {
            return false;
        }
        let ux = x as usize;
        let uy = y as usize;
        if tiles[uy * gw + ux] != 0 {
            return false;
        }
        let c = grid[uy][ux];
        c == '~' || c == 'D' || c == 'v' || (water_floor && c != 'T')
    };

    let mut cramped = 0;
    for y in 0..gh {
        for x in 0..gw {
            if grid[y][x] != 'v' {
                continue;
            }
            let mut seen = vec![false; gw * gh];
            let mut stack = vec![(x as isize, y as isize)];
            let mut size = 0usize;
            seen[y * gw + x] = true;
            while let Some((cx, cy)) = stack.pop() {
                if size >= MOSA_MIN_WATER {
                    break;
                }
                size += 1;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx + dx;
                    let ny = cy + dy;
                    if wet(nx, ny) {
                        let j = ny as usize * gw + nx as usize;
                        if !seen[j] {
                            seen[j] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
            if size < MOSA_MIN_WATER {
                cramped += 1;
            }
        }
    }
    cramped
}

pub fn get_editor_validation(
    grid: &[String],
    goal: ExitGoal,
    boss_key: bool,
    water_floor: bool,
) -> ValidationResult {
    get_editor_validation_with_triggers(grid, goal, boss_key, water_floor, &[])
}

pub fn get_editor_validation_with_triggers(
    grid: &[String],
    goal: ExitGoal,
    boss_key: bool,
    water_floor: bool,
    triggers: &[SpawnTrigger],
) -> ValidationResult {
    let (gw, gh) = grid_dims(grid);
    let mut chars_grid = vec![vec!['.'; gw]; gh];
    let mut tiles = vec![0u8; gw * gh];
    let mut doors = Vec::new();
    let mut counts = ValidationCounts::default();
    let mut key_door_count = 0usize;
    let mut boss_count = 0usize;

    for y in 0..gh {
        let row = grid.get(y).map(|s| s.as_str()).unwrap_or("");
        for (x, ch) in row.chars().take(gw).enumerate() {
            chars_grid[y][x] = ch;
            let i = y * gw + x;
            let t = char_to_wall_tile(ch);
            tiles[i] = t;
            if t == 6 {
                doors.push(i);
            } else if t == 7 {
                doors.push(i);
                key_door_count += 1;
            }

            if ch == 'P' {
                counts.player += 1;
            } else if ch == 'E' {
                counts.exit += 1;
            } else if ch == '$' {
                counts.eggs += 1;
            } else if ch == 'k' {
                counts.keys += 1;
            } else if ch == 'T' {
                counts.trees += 1;
            } else if is_dino_tile(ch) {
                counts.dinos += 1;
                if is_boss_tile(ch) {
                    boss_count += 1;
                }
            }
        }
    }

    let mut trigger_keys = 0usize;
    let mut trigger_bosses = 0usize;
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut issue_tiles: HashMap<usize, &'static str> = HashMap::new();
    let trigger_ids: HashMap<u32, Option<u32>> = triggers
        .iter()
        .map(|tr| (tr.id, tr.after_id))
        .collect();

    for tr in triggers {
        if tr.spawn_ch == 'k' {
            trigger_keys += 1;
        } else if tr.spawn_ch == '$' {
            counts.eggs += tr.count as usize;
        } else if is_dino_tile(tr.spawn_ch) {
            counts.dinos += tr.count as usize;
            if is_boss_tile(tr.spawn_ch) {
                trigger_bosses += tr.count as usize;
            }
        }
        if tr.at == SpawnAt::Tile {
            if tr.spawn_x >= gw || tr.spawn_y >= gh {
                errors.push(format!("Trigger #{} spawn tile is out of bounds", tr.id));
            } else if tiles[tr.spawn_y * gw + tr.spawn_x] != 0
                || chars_grid[tr.spawn_y][tr.spawn_x] == 'T'
            {
                issue_tiles.insert(tr.spawn_y * gw + tr.spawn_x, "Trigger spawn is on a solid tile");
                errors.push(format!(
                    "Trigger #{} spawns on a solid tile ({},{})",
                    tr.id, tr.spawn_x, tr.spawn_y
                ));
            }
        }
        match tr.cond {
            TriggerCond::KillEnemy => {
                if tr.target_ch.is_none() {
                    if tr.target_x >= gw || tr.target_y >= gh {
                        errors.push(format!("Trigger #{} target tile is out of bounds", tr.id));
                    } else if !is_dino_tile(chars_grid[tr.target_y][tr.target_x]) {
                        issue_tiles.insert(tr.target_y * gw + tr.target_x, "Trigger target has no enemy");
                        warnings.push(format!(
                            "Trigger #{} waits for enemy at ({},{}) but none is placed there",
                            tr.id, tr.target_x, tr.target_y
                        ));
                    }
                }
                if matches!(tr.spawn_ch, 'U' | 'H') {
                    let target_ch = tr.target_ch.or_else(|| {
                        if tr.target_x < gw && tr.target_y < gh {
                            Some(chars_grid[tr.target_y][tr.target_x])
                        } else {
                            None
                        }
                    });
                    if let Some(tch) = target_ch {
                        if is_dino_tile(tch) && !is_boss_tile(tch) {
                            if tr.target_ch.is_none() {
                                issue_tiles.insert(
                                    tr.target_y * gw + tr.target_x,
                                    "Only bosses may drop Star/Heart Containers",
                                );
                            }
                            warnings.push(format!(
                                "Trigger #{} drops a container from a non-boss enemy (only bosses may drop Star/Heart Containers)",
                                tr.id
                            ));
                        }
                    }
                }
            }
            TriggerCond::AfterTrigger => {
                let Some(pid) = tr.after_id else {
                    errors.push(format!("Trigger #{} has no parent trigger set", tr.id));
                    continue;
                };
                if !trigger_ids.contains_key(&pid) {
                    errors.push(format!(
                        "Trigger #{} waits for missing trigger #{}",
                        tr.id, pid
                    ));
                    continue;
                }
                let mut seen_ids = HashSet::new();
                seen_ids.insert(tr.id);
                let mut cur = Some(pid);
                while let Some(id) = cur {
                    if !seen_ids.insert(id) {
                        errors.push(format!(
                            "Trigger #{} has a circular AfterTrigger chain",
                            tr.id
                        ));
                        break;
                    }
                    cur = trigger_ids.get(&id).copied().flatten();
                }
            }
            TriggerCond::ClearDinos => {}
        }
    }

    let mut tree_issues = HashMap::new();
    for y in 0..gh {
        for x in 0..gw {
            if chars_grid[y][x] == 'T' {
                let cx = x as f32 + 0.5;
                let cy = y as f32 + 0.5;
                let door_block = is_doorway_path_raw(gw, &doors, cx, cy);
                let path_block = is_1_square_path_raw(&tiles, gw, gh, &doors, cx, cy);
                if door_block || path_block {
                    let desc = if door_block && path_block {
                        "Tree blocks doorway & 1-square corridor!"
                    } else if door_block {
                        "Tree blocks doorway clearance (<2.1m)!"
                    } else {
                        "Tree blocks 1-square path squeeze!"
                    };
                    issue_tiles.insert(y * gw + x, desc);
                    tree_issues.insert(
                        y * gw + x,
                        TreeIssue {
                            x,
                            y,
                            door: door_block,
                            path: path_block,
                            desc,
                        },
                    );
                }
            }
        }
    }

    let mut exit_lost = false;
    let mut key_lost = false;
    let mut eggs_lost = 0usize;
    let mut dinos_lost = 0usize;
    let mut bosses_lost = 0usize;

    if counts.player >= 1 {
        let flood = |pass_gates: bool| -> Vec<bool> {
            let mut seen = vec![false; gw * gh];
            let mut stack = Vec::new();
            let mut last_p = None;
            for y in 0..gh {
                for x in 0..gw {
                    if chars_grid[y][x] == 'P' {
                        last_p = Some(y * gw + x);
                    }
                }
            }
            if let Some(i) = last_p {
                seen[i] = true;
                stack.push(i);
            }
            while let Some(i) = stack.pop() {
                let x = (i % gw) as isize;
                let y = (i / gw) as isize;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= gw as isize || ny >= gh as isize {
                        continue;
                    }
                    let j = ny as usize * gw + nx as usize;
                    let t = tiles[j];
                    if seen[j] || chars_grid[ny as usize][nx as usize] == 'T' {
                        continue;
                    }
                    if t != 0 && t != 6 && t != 7 {
                        continue;
                    }
                    if t == 7 && !pass_gates {
                        continue;
                    }
                    seen[j] = true;
                    stack.push(j);
                }
            }
            seen
        };

        let with_gates = flood(true);
        let no_gates = flood(false);
        let mut key_ok = trigger_keys > 0;
        for i in 0..gw * gh {
            let c = chars_grid[i / gw][i % gw];
            if no_gates[i] && (c == 'k' || (boss_key && is_boss_tile(c))) {
                key_ok = true;
            }
        }
        let eff = if key_ok { &with_gates } else { &no_gates };
        key_lost = (counts.keys > 0 || (boss_key && (boss_count + trigger_bosses) > 0)) && !key_ok;
        for i in 0..gw * gh {
            let c = chars_grid[i / gw][i % gw];
            if c == 'k' && !no_gates[i] && key_lost {
                issue_tiles.entry(i).or_insert("Key cannot be reached before key gate");
            }
            if c == 'E' && !eff[i] {
                exit_lost = true;
                issue_tiles.entry(i).or_insert("Exit cannot be reached from spawn");
            } else if c == '$' && !eff[i] {
                eggs_lost += 1;
                issue_tiles.entry(i).or_insert("Egg cannot be reached");
            } else if matches!(c, 'U' | 'H') && !eff[i] {
                issue_tiles.entry(i).or_insert("Upgrade container cannot be reached");
            } else if is_dino_tile(c) && !eff[i] {
                dinos_lost += 1;
                issue_tiles.entry(i).or_insert("Enemy cannot be reached");
                if is_boss_tile(c) {
                    bosses_lost += 1;
                }
            }
        }
    }

    if counts.player == 0 {
        errors.push("No player spawn (P)".to_string());
    } else if counts.player > 1 {
        errors.push(format!("Multiple player spawns ({} P tiles); keep exactly one", counts.player));
    }
    if counts.exit == 0 {
        errors.push("No level exit (E)".to_string());
    }
    if !tree_issues.is_empty() {
        errors.push(format!("{} tree(s) blocking passages!", tree_issues.len()));
    }
    if exit_lost {
        errors.push("Exit (E) can't be reached from the spawn (P)".to_string());
    }
    if key_lost {
        errors.push(
            if boss_key {
                "No key (k) or key-dropping boss can be reached without passing a key gate (K)"
            } else {
                "The key (k) can't be reached without passing a key gate (K)"
            }
            .to_string(),
        );
    }
    if eggs_lost > 0 {
        warnings.push(format!("{} egg(s) ($) can't be reached", eggs_lost));
    }
    if counts.eggs == 0 {
        warnings.push("0 eggs placed ($)".to_string());
    }
    let cramped = cramped_mosasaurs(&chars_grid, &tiles, gw, gh, water_floor);
    if cramped > 0 {
        for y in 0..gh {
            for x in 0..gw {
                if chars_grid[y][x] == 'v' {
                    let wet = |cx: isize, cy: isize| -> bool {
                        if cx < 0 || cy < 0 || cx >= gw as isize || cy >= gh as isize {
                            return false;
                        }
                        let ux = cx as usize;
                        let uy = cy as usize;
                        if tiles[uy * gw + ux] != 0 {
                            return false;
                        }
                        let ch = chars_grid[uy][ux];
                        ch == '~' || ch == 'D' || ch == 'v' || (water_floor && ch != 'T')
                    };
                    let mut seen = vec![false; gw * gh];
                    let mut stack = vec![(x as isize, y as isize)];
                    let mut size = 0usize;
                    seen[y * gw + x] = true;
                    while let Some((cx, cy)) = stack.pop() {
                        if size >= MOSA_MIN_WATER {
                            break;
                        }
                        size += 1;
                        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                            let (nx, ny) = (cx + dx, cy + dy);
                            if wet(nx, ny) {
                                let j = ny as usize * gw + nx as usize;
                                if !seen[j] {
                                    seen[j] = true;
                                    stack.push((nx, ny));
                                }
                            }
                        }
                    }
                    if size < MOSA_MIN_WATER {
                        issue_tiles.entry(y * gw + x).or_insert("Mosasaurus needs >=25 connected water tiles");
                    }
                }
            }
        }
        warnings.push(format!(
            "{} mosasaurus(es) (v) with too little water to swim in",
            cramped
        ));
    }
    let mut lava_chokes = 0usize;
    if gh >= 3 && gw >= 3 {
        for y in 1..(gh - 1) {
            for x in 1..(gw - 1) {
                let i = y * gw + x;
                if tiles[i] == 0
                    && ((tiles[i - 1] == 4 && tiles[i + 1] == 4)
                        || (tiles[i - gw] == 4 && tiles[i + gw] == 4))
                {
                    lava_chokes += 1;
                    issue_tiles.entry(i).or_insert("1-tile double-lava choke");
                }
            }
        }
    }
    if lava_chokes > 0 {
        warnings.push(format!("{} 1-tile double-lava choke(s)", lava_chokes));
    }
    let mut blocked_doors = 0usize;
    let mut gapped_doors = 0usize;
    for &di in &doors {
        let x = di % gw;
        let y = di / gw;
        let open_at = |tx: isize, ty: isize| -> bool {
            if tx < 0 || ty < 0 || tx >= gw as isize || ty >= gh as isize {
                return false;
            }
            let t = tiles[ty as usize * gw + tx as usize];
            t == 0 || t == 6 || t == 7
        };
        let frame_at = |tx: isize, ty: isize| -> bool {
            if tx < 0 || ty < 0 || tx >= gw as isize || ty >= gh as isize {
                return true;
            }
            tiles[ty as usize * gw + tx as usize] != 0
        };
        let xi = x as isize;
        let yi = y as isize;
        let ns_open = open_at(xi, yi - 1) && open_at(xi, yi + 1);
        let ew_open = open_at(xi - 1, yi) && open_at(xi + 1, yi);
        if !ns_open && !ew_open {
            blocked_doors += 1;
            issue_tiles.insert(di, "Door opens into a solid wall");
        } else {
            let framed_ew = frame_at(xi - 1, yi) && frame_at(xi + 1, yi) && ns_open;
            let framed_ns = frame_at(xi, yi - 1) && frame_at(xi, yi + 1) && ew_open;
            if !framed_ew && !framed_ns {
                gapped_doors += 1;
                issue_tiles.entry(di).or_insert("Door has an open gap beside it");
            }
        }
    }
    if blocked_doors > 0 {
        errors.push(format!("{} door(s) open into a solid wall", blocked_doors));
    }
    if gapped_doors > 0 {
        warnings.push(format!("{} door(s) have an open gap beside them", gapped_doors));
    }
    if key_door_count > 0
        && counts.keys == 0
        && trigger_keys == 0
        && !(boss_key && (boss_count + trigger_bosses) > 0)
    {
        warnings.push("Key door (K) exists with no key (k)".to_string());
    }
    if boss_key && (boss_count + trigger_bosses) == 0 {
        warnings.push("\"Boss drops key\" is on, but no boss is placed".to_string());
    }
    if goal == ExitGoal::Boss && (boss_count + trigger_bosses) == 0 {
        warnings.push("Exit waits for a boss, but none is placed: it opens at once".to_string());
    }
    if goal == ExitGoal::Boss && bosses_lost > 0 {
        errors.push("A boss can't be reached, so the exit never appears".to_string());
    }
    if goal == ExitGoal::Dinos && counts.dinos == 0 {
        warnings.push("Exit waits for every dino, but none are placed: it opens at once".to_string());
    }
    if goal == ExitGoal::Dinos && dinos_lost > 0 {
        errors.push(format!(
            "{} dino(s) can't be reached, so the exit never appears",
            dinos_lost
        ));
    } else if dinos_lost > 0 {
        warnings.push(format!("{} dino(s) can't be reached", dinos_lost));
    }
    if goal == ExitGoal::Eggs && counts.eggs == 0 {
        warnings.push("Exit waits for every egg, but none are placed: it opens at once".to_string());
    }
    if goal == ExitGoal::Eggs && eggs_lost > 0 {
        errors.push(format!(
            "{} egg(s) ($) can't be reached, so the exit never appears",
            eggs_lost
        ));
    }

    ValidationResult {
        valid: errors.is_empty(),
        errors,
        warnings,
        tree_issues,
        issue_tiles,
        counts,
    }
}
