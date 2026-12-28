use std::collections::HashMap;

use crate::constants::{
    char_to_wall_tile, is_boss_tile, is_dino_tile, MH, MOSA_MIN_WATER, MW,
};
use crate::levels::ExitGoal;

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
    pub counts: ValidationCounts,
}

fn tile_solid_for_check(tiles: &[u8], doors: &[usize], x: f32, y: f32) -> bool {
    if x < 0.0 || y < 0.0 || x >= MW as f32 || y >= MH as f32 {
        return true;
    }
    let idx = (y as usize) * MW + (x as usize);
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

pub fn is_doorway_path_raw(doors: &[usize], x: f32, y: f32) -> bool {
    let gx = x.floor() as isize;
    let gy = y.floor() as isize;
    for &idx in doors {
        let dx = (idx % MW) as isize;
        let dy = (idx / MW) as isize;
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

pub fn is_1_square_path_raw(tiles: &[u8], doors: &[usize], x: f32, y: f32) -> bool {
    let gx = x.floor();
    let gy = y.floor();
    if tile_solid_for_check(tiles, doors, gx, gy - 1.0)
        && tile_solid_for_check(tiles, doors, gx, gy + 1.0)
    {
        return true;
    }
    if tile_solid_for_check(tiles, doors, gx - 1.0, gy)
        && tile_solid_for_check(tiles, doors, gx + 1.0, gy)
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
            if !tile_solid_for_check(tiles, doors, nx, ny) {
                let h_sq = tile_solid_for_check(tiles, doors, nx, ny - 1.0)
                    && tile_solid_for_check(tiles, doors, nx, ny + 1.0);
                let v_sq = tile_solid_for_check(tiles, doors, nx - 1.0, ny)
                    && tile_solid_for_check(tiles, doors, nx + 1.0, ny);
                if (h_sq || v_sq) && (x - (nx + 0.5)).hypot(y - (ny + 0.5)) < 1.1 {
                    return true;
                }
            }
        }
    }
    false
}

pub fn is_blocked_passage_raw(tiles: &[u8], doors: &[usize], x: f32, y: f32) -> bool {
    is_doorway_path_raw(doors, x, y) || is_1_square_path_raw(tiles, doors, x, y)
}

fn cramped_mosasaurs(grid: &[Vec<char>], tiles: &[u8], water_floor: bool) -> usize {
    let wet = |x: isize, y: isize| -> bool {
        if x < 0 || y < 0 || x >= MW as isize || y >= MH as isize {
            return false;
        }
        let ux = x as usize;
        let uy = y as usize;
        if tiles[uy * MW + ux] != 0 {
            return false;
        }
        let c = grid[uy][ux];
        c == '~' || c == 'D' || c == 'v' || (water_floor && c != 'T')
    };

    let mut cramped = 0;
    for y in 0..MH {
        for x in 0..MW {
            if grid[y][x] != 'v' {
                continue;
            }
            let mut seen = [false; MW * MH];
            let mut stack = vec![(x as isize, y as isize)];
            let mut size = 0usize;
            seen[y * MW + x] = true;
            while let Some((cx, cy)) = stack.pop() {
                if size >= MOSA_MIN_WATER {
                    break;
                }
                size += 1;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx + dx;
                    let ny = cy + dy;
                    if wet(nx, ny) {
                        let j = ny as usize * MW + nx as usize;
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
    let mut chars_grid = vec![vec!['.'; MW]; MH];
    let mut tiles = [0u8; MW * MH];
    let mut doors = Vec::new();
    let mut counts = ValidationCounts::default();
    let mut key_door_count = 0usize;
    let mut boss_count = 0usize;

    for y in 0..MH {
        let row = grid.get(y).map(|s| s.as_str()).unwrap_or("");
        for (x, ch) in row.chars().take(MW).enumerate() {
            chars_grid[y][x] = ch;
            let i = y * MW + x;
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

    let mut tree_issues = HashMap::new();
    for y in 0..MH {
        for x in 0..MW {
            if chars_grid[y][x] == 'T' {
                let cx = x as f32 + 0.5;
                let cy = y as f32 + 0.5;
                let door_block = is_doorway_path_raw(&doors, cx, cy);
                let path_block = is_1_square_path_raw(&tiles, &doors, cx, cy);
                if door_block || path_block {
                    let desc = if door_block && path_block {
                        "Tree blocks doorway & 1-square corridor!"
                    } else if door_block {
                        "Tree blocks doorway clearance (<2.1m)!"
                    } else {
                        "Tree blocks 1-square path squeeze!"
                    };
                    tree_issues.insert(
                        y * MW + x,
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

    if counts.player == 1 {
        let flood = |pass_gates: bool| -> [bool; MW * MH] {
            let mut seen = [false; MW * MH];
            let mut stack = Vec::new();
            for y in 0..MH {
                for x in 0..MW {
                    if chars_grid[y][x] == 'P' {
                        let i = y * MW + x;
                        seen[i] = true;
                        stack.push(i);
                    }
                }
            }
            while let Some(i) = stack.pop() {
                let x = (i % MW) as isize;
                let y = (i / MW) as isize;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = x + dx;
                    let ny = y + dy;
                    if nx < 0 || ny < 0 || nx >= MW as isize || ny >= MH as isize {
                        continue;
                    }
                    let j = ny as usize * MW + nx as usize;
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
        let mut key_ok = false;
        for i in 0..MW * MH {
            let c = chars_grid[i / MW][i % MW];
            if no_gates[i] && (c == 'k' || (boss_key && is_boss_tile(c))) {
                key_ok = true;
            }
        }
        let eff = if key_ok { &with_gates } else { &no_gates };
        key_lost = (counts.keys > 0 || (boss_key && boss_count > 0)) && !key_ok;
        for i in 0..MW * MH {
            let c = chars_grid[i / MW][i % MW];
            if c == 'E' && !eff[i] {
                exit_lost = true;
            } else if c == '$' && !eff[i] {
                eggs_lost += 1;
            } else if is_dino_tile(c) && !eff[i] {
                dinos_lost += 1;
                if is_boss_tile(c) {
                    bosses_lost += 1;
                }
            }
        }
    }

    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if counts.player == 0 {
        errors.push("No player spawn (P)".to_string());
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
    let cramped = cramped_mosasaurs(&chars_grid, &tiles, water_floor);
    if cramped > 0 {
        warnings.push(format!(
            "{} mosasaurus(es) (v) with too little water to swim in",
            cramped
        ));
    }
    if key_door_count > 0 && counts.keys == 0 && !(boss_key && boss_count > 0) {
        warnings.push("Key door (K) exists with no key (k)".to_string());
    }
    if boss_key && boss_count == 0 {
        warnings.push("\"Boss drops key\" is on, but no boss is placed".to_string());
    }
    if goal == ExitGoal::Boss && boss_count == 0 {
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
    }
    if goal == ExitGoal::Eggs && counts.eggs == 0 {
        warnings.push("Exit waits for every egg, but none are placed: it opens at once".to_string());
    }
    if goal == ExitGoal::Eggs && eggs_lost > 0 {
        errors.push(format!(
            "{} egg(s) can't be reached, so the exit never appears",
            eggs_lost
        ));
    }

    ValidationResult {
        valid: errors.is_empty(),
        errors,
        warnings,
        tree_issues,
        counts,
    }
}
