pub mod editor;
pub mod hud;
pub mod menus;
pub mod pixel_font;

use std::f32::consts::{PI, TAU};

use fontdue::Font;

use crate::assets::IconImage;
use crate::constants::{rgba, RH, RW};

pub const UW: usize = 960;
pub const UH: usize = 540;

#[inline]
pub fn blend_px(dst: u32, r: u8, g: u8, b: u8, a: u8) -> u32 {
    if a == 0 {
        return dst;
    }
    if a == 255 {
        return rgba(r, g, b, 255);
    }
    let af = a as u32;
    let ia = 255 - af;
    let dr = dst & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = (dst >> 16) & 0xff;
    let or = ((r as u32 * af + dr * ia) / 255) as u8;
    let og = ((g as u32 * af + dg * ia) / 255) as u8;
    let ob = ((b as u32 * af + db * ia) / 255) as u8;
    rgba(or, og, ob, 255)
}

#[inline]
pub fn blend_u32(dst: u32, src: u32, alpha_mul: f32) -> u32 {
    let sa = (((src >> 24) & 0xff) as f32 * alpha_mul).clamp(0.0, 255.0) as u8;
    let sr = (src & 0xff) as u8;
    let sg = ((src >> 8) & 0xff) as u8;
    let sb = ((src >> 16) & 0xff) as u8;
    blend_px(dst, sr, sg, sb, sa)
}

pub struct GlyphBitmap {
    pub width: usize,
    pub height: usize,
    pub xmin: i32,
    pub ymin: i32,
    pub advance: f32,
    pub bitmap: Vec<u8>,
}

pub struct FontCache;

impl FontCache {
    pub fn new(_font: Font) -> Self {
        Self
    }

    pub fn measure(&mut self, text: &str, px: u16) -> f32 {
        pixel_font::measure_text(text, px)
    }

    pub fn line_ascent(&self, px: u16) -> f32 {
        (pixel_font::CAP_H * pixel_font::scale_for_px(px)) as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub buf: Vec<u32>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            buf: vec![rgba(0, 0, 0, 255); w * h],
        }
    }

    pub fn clear(&mut self, col: u32) {
        self.buf.fill(col);
    }

    #[inline]
    pub fn put_px(&mut self, x: i32, y: i32, col: u32, alpha: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = y as usize * self.w + x as usize;
        self.buf[i] = blend_u32(self.buf[i], col, alpha);
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if self.w != w || self.h != h {
            self.w = w;
            self.h = h;
            self.buf.resize(w * h, rgba(0, 0, 0, 255));
        }
    }

    /// Nearest-neighbor 2× upscale of a dynamic-width (`rw × RH`) raycaster output.
    pub fn blit_world_2x_sized(&mut self, src: &[u32], rw: usize) {
        let uw = rw * 2;
        if self.w != uw || self.h != RH * 2 {
            self.resize(uw, RH * 2);
        }
        for y in 0..RH {
            let srow = &src[y * rw..(y + 1) * rw];
            let drow0 = (y * 2) * uw;
            let drow1 = drow0 + uw;
            for x in 0..rw {
                let p = srow[x];
                let dx = x * 2;
                self.buf[drow0 + dx] = p;
                self.buf[drow0 + dx + 1] = p;
                self.buf[drow1 + dx] = p;
                self.buf[drow1 + dx + 1] = p;
            }
        }
    }

    /// Nearest-neighbor 2× upscale of the 480×270 software raycaster output.
    pub fn blit_world_2x(&mut self, src: &[u32; RW * RH]) {
        self.blit_world_2x_sized(src, RW);
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: u32) {
        let a = ((col >> 24) & 0xff) as u8;
        if a == 0 || w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(self.w as i32).max(0) as usize;
        let y1 = (y + h).min(self.h as i32).max(0) as usize;
        if a == 255 {
            for yy in y0..y1 {
                self.buf[yy * self.w + x0..yy * self.w + x1].fill(col);
            }
        } else {
            let r = (col & 0xff) as u8;
            let g = ((col >> 8) & 0xff) as u8;
            let b = ((col >> 16) & 0xff) as u8;
            for yy in y0..y1 {
                let row = &mut self.buf[yy * self.w + x0..yy * self.w + x1];
                for p in row.iter_mut() {
                    *p = blend_px(*p, r, g, b, a);
                }
            }
        }
    }

    pub fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, thick: i32, col: u32) {
        let t = thick.max(1);
        self.fill_rect(x, y, w, t, col);
        self.fill_rect(x, y + h - t, w, t, col);
        self.fill_rect(x, y + t, t, (h - t * 2).max(0), col);
        self.fill_rect(x + w - t, y + t, t, (h - t * 2).max(0), col);
    }

    pub fn fill_rounded_rect(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32, col: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let rad = radius.min(w / 2).min(h / 2).max(0);
        if rad == 0 {
            self.fill_rect(x, y, w, h, col);
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        let rf = rad as f32;
        for yy in y0..y1 {
            for xx in x0..x1 {
                let dx = if xx < x + rad {
                    (x + rad - xx) as f32
                } else if xx >= x + w - rad {
                    (xx - (x + w - rad - 1)) as f32
                } else {
                    0.0
                };
                let dy = if yy < y + rad {
                    (y + rad - yy) as f32
                } else if yy >= y + h - rad {
                    (yy - (y + h - rad - 1)) as f32
                } else {
                    0.0
                };
                let d = dx.hypot(dy);
                if d <= rf - 0.5 {
                    self.put_px(xx, yy, col, 1.0);
                } else if d <= rf + 0.5 {
                    self.put_px(xx, yy, col, rf + 0.5 - d);
                }
            }
        }
    }

    pub fn stroke_rounded_rect(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        radius: i32,
        thick: i32,
        col: u32,
    ) {
        let t = thick.max(1) as f32;
        let rad = radius.min(w / 2).min(h / 2).max(0) as f32;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        for yy in y0..y1 {
            for xx in x0..x1 {
                let lx = (xx - x) as f32 + 0.5;
                let ly = (yy - y) as f32 + 0.5;
                let hx = w as f32 * 0.5;
                let hy = h as f32 * 0.5;
                let qx = (lx - hx).abs() - (hx - rad);
                let qy = (ly - hy).abs() - (hy - rad);
                let outside = qx.max(0.0).hypot(qy.max(0.0));
                let inside = qx.max(qy).min(0.0);
                let sdf = outside + inside - rad;
                if sdf <= 0.5 && sdf >= -t - 0.5 {
                    let a = (0.5 - sdf).min(sdf + t + 0.5).clamp(0.0, 1.0);
                    self.put_px(xx, yy, col, a);
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, col: u32) {
        self.fill_ellipse(cx, cy, r, r, col);
    }

    pub fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, col: u32) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let x0 = ((cx - rx - 1.0).floor() as i32).max(0);
        let y0 = ((cy - ry - 1.0).floor() as i32).max(0);
        let x1 = ((cx + rx + 1.0).ceil() as i32).min(self.w as i32 - 1);
        let y1 = ((cy + ry + 1.0).ceil() as i32).min(self.h as i32 - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let nx = (x as f32 - cx) / rx;
                let ny = (y as f32 - cy) / ry;
                let d = nx * nx + ny * ny;
                if d <= 1.0 {
                    let a = ((1.0 - d) * rx.min(ry) * 0.8).clamp(0.0, 1.0);
                    self.put_px(x, y, col, a.max(if d < 0.92 { 1.0 } else { 0.0 }));
                }
            }
        }
    }

    pub fn stroke_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, thick: f32, col: u32, alpha: f32) {
        if rx <= 1.0 || ry <= 1.0 {
            return;
        }
        let steps = ((rx.max(ry) * TAU) as usize).clamp(32, 360);
        let mut px = cx + rx;
        let mut py = cy;
        for i in 1..=steps {
            let a = i as f32 * TAU / steps as f32;
            let nx = cx + a.cos() * rx;
            let ny = cy + a.sin() * ry;
            self.draw_thick_line(px, py, nx, ny, thick, col, alpha);
            px = nx;
            py = ny;
        }
    }

    pub fn draw_thick_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, col: u32, alpha: f32) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = dx.hypot(dy);
        let rad = (thick * 0.5).max(0.5);
        let steps = (len / 0.9).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let px = x0 + dx * t;
            let py = y0 + dy * t;
            let bx0 = ((px - rad - 0.5).floor() as i32).max(0);
            let by0 = ((py - rad - 0.5).floor() as i32).max(0);
            let bx1 = ((px + rad + 0.5).ceil() as i32).min(self.w as i32 - 1);
            let by1 = ((py + rad + 0.5).ceil() as i32).min(self.h as i32 - 1);
            for yy in by0..=by1 {
                for xx in bx0..=bx1 {
                    let d = (xx as f32 - px).hypot(yy as f32 - py);
                    if d <= rad + 0.5 {
                        let cov = (rad + 0.5 - d).clamp(0.0, 1.0);
                        self.put_px(xx, yy, col, cov * alpha);
                    }
                }
            }
        }
    }

    pub fn draw_thick_arc(&mut self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, thick: f32, col: u32, alpha: f32) {
        let span = (a1 - a0).abs();
        let steps = ((span * r / 3.0) as usize).max(8);
        let mut px = cx + a0.cos() * r;
        let mut py = cy + a0.sin() * r;
        for i in 1..=steps {
            let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
            let nx = cx + a.cos() * r;
            let ny = cy + a.sin() * r;
            self.draw_thick_line(px, py, nx, ny, thick, col, alpha);
            px = nx;
            py = ny;
        }
    }

    pub fn draw_quad_bezier(&mut self, x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32, thick: f32, col: u32, alpha: f32) {
        let steps = 16usize;
        let mut px = x0;
        let mut py = y0;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            let nx = u * u * x0 + 2.0 * u * t * cx + t * t * x1;
            let ny = u * u * y0 + 2.0 * u * t * cy + t * t * y1;
            self.draw_thick_line(px, py, nx, ny, thick, col, alpha);
            px = nx;
            py = ny;
        }
    }

    pub fn fill_triangle(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), col: u32) {
        let min_x = p0.0.min(p1.0).min(p2.0).floor().max(0.0) as i32;
        let max_x = p0.0.max(p1.0).max(p2.0).ceil().min(self.w as f32 - 1.0) as i32;
        let min_y = p0.1.min(p1.1).min(p2.1).floor().max(0.0) as i32;
        let max_y = p0.1.max(p1.1).max(p2.1).ceil().min(self.h as f32 - 1.0) as i32;
        let area = (p1.0 - p0.0) * (p2.1 - p0.1) - (p2.0 - p0.0) * (p1.1 - p0.1);
        if area.abs() < 1e-4 {
            return;
        }
        let s = area.signum();
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let w0 = ((p1.0 - p0.0) * (py - p0.1) - (px - p0.0) * (p1.1 - p0.1)) * s;
                let w1 = ((p2.0 - p1.0) * (py - p1.1) - (px - p1.0) * (p2.1 - p1.1)) * s;
                let w2 = ((p0.0 - p2.0) * (py - p2.1) - (px - p2.0) * (p0.1 - p2.1)) * s;
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    self.put_px(x, y, col, 1.0);
                }
            }
        }
    }

    pub fn fill_gradient_v(&mut self, x: i32, y: i32, w: i32, h: i32, top_col: u32, bot_col: u32) {
        if h <= 0 || w <= 0 {
            return;
        }
        let r0 = (top_col & 0xff) as f32;
        let g0 = ((top_col >> 8) & 0xff) as f32;
        let b0 = ((top_col >> 16) & 0xff) as f32;
        let a0 = ((top_col >> 24) & 0xff) as f32;
        let r1 = (bot_col & 0xff) as f32;
        let g1 = ((bot_col >> 8) & 0xff) as f32;
        let b1 = ((bot_col >> 16) & 0xff) as f32;
        let a1 = ((bot_col >> 24) & 0xff) as f32;
        for row in 0..h {
            let t = row as f32 / (h - 1).max(1) as f32;
            let col = rgba(
                (r0 + (r1 - r0) * t) as u8,
                (g0 + (g1 - g0) * t) as u8,
                (b0 + (b1 - b0) * t) as u8,
                (a0 + (a1 - a0) * t) as u8,
            );
            self.fill_rect(x, y + row, w, 1, col);
        }
    }

    pub fn draw_radial_menu_bg(&mut self) {
        let cx = self.w as f32 * 0.5;
        let rx = self.w as f32 * 1.1;
        let ry = self.h as f32 * 0.9;
        for y in 0..self.h {
            let ny = y as f32 / ry;
            let ny2 = ny * ny;
            let row = y * self.w;
            for x in 0..self.w {
                let nx = (x as f32 - cx) / rx;
                let t = ((nx * nx + ny2).sqrt() / 0.62).clamp(0.0, 1.0);
                // #1d4230 -> #0d1f18
                let r = (0x1d as f32 + (0x0d as f32 - 0x1d as f32) * t) as u8;
                let g = (0x42 as f32 + (0x1f as f32 - 0x42 as f32) * t) as u8;
                let b = (0x30 as f32 + (0x18 as f32 - 0x30 as f32) * t) as u8;
                self.buf[row + x] = rgba(r, g, b, 255);
            }
        }
    }

    pub fn blit_icon(&mut self, icon: &IconImage, dx: i32, dy: i32, dw: usize, dh: usize, alpha_mul: f32) {
        if dw == 0 || dh == 0 {
            return;
        }
        for y in 0..dh {
            let sy = (y * icon.h / dh).min(icon.h - 1);
            let py = dy + y as i32;
            if py < 0 || py >= self.h as i32 {
                continue;
            }
            for x in 0..dw {
                let sx = (x * icon.w / dw).min(icon.w - 1);
                let px = dx + x as i32;
                if px < 0 || px >= self.w as i32 {
                    continue;
                }
                let src = icon.px[sy * icon.w + sx];
                let sa = (src >> 24) & 0xff;
                if sa > 0 {
                    let i = py as usize * self.w + px as usize;
                    self.buf[i] = blend_u32(self.buf[i], src, alpha_mul);
                }
            }
        }
    }

    /// Blits an icon filled bottom-up by `fill` (0.0..=1.0) over the icon's tight opaque vertical bounds.
    /// Rows below the fill line render at full alpha (with a subtle bright crest on the fill line for partial fills);
    /// rows above render dimmed at `empty_alpha`. Single-pass so semi-transparent edges never double-blend.
    pub fn blit_icon_meter(
        &mut self,
        icon: &IconImage,
        dx: i32,
        dy: i32,
        dw: usize,
        dh: usize,
        fill: f32,
        empty_alpha: f32,
    ) {
        if dw == 0 || dh == 0 || icon.w == 0 || icon.h == 0 {
            return;
        }
        let mut min_y = dh;
        let mut max_y = 0usize;
        let mut found = false;
        for y in 0..dh {
            let sy = (y * icon.h / dh).min(icon.h - 1);
            let row = sy * icon.w;
            if (0..icon.w).any(|sx| (icon.px[row + sx] >> 24) & 0xff > 0) {
                if !found {
                    min_y = y;
                    found = true;
                }
                max_y = y;
            }
        }
        if !found {
            return;
        }
        let span = max_y - min_y + 1;
        let f = fill.clamp(0.0, 1.0);
        let filled_rows = if f <= 0.005 {
            0
        } else if f >= 0.995 {
            span
        } else {
            ((span as f32) * f)
                .ceil()
                .clamp(1.0, (span.saturating_sub(1)).max(1) as f32) as usize
        };
        let fill_top_y = if filled_rows == 0 {
            dh
        } else {
            (max_y + 1).saturating_sub(filled_rows).max(min_y)
        };
        let partial = filled_rows > 0 && filled_rows < span;
        let crest = rgba(0xff, 0xfa, 0xd4, 255);

        for y in 0..dh {
            let sy = (y * icon.h / dh).min(icon.h - 1);
            let py = dy + y as i32;
            if py < 0 || py >= self.h as i32 {
                continue;
            }
            let lit = y >= fill_top_y;
            let on_crest = partial && y == fill_top_y;
            let alpha_mul = if lit { 1.0 } else { empty_alpha };
            for x in 0..dw {
                let sx = (x * icon.w / dw).min(icon.w - 1);
                let px = dx + x as i32;
                if px < 0 || px >= self.w as i32 {
                    continue;
                }
                let src = icon.px[sy * icon.w + sx];
                let sa = (src >> 24) & 0xff;
                if sa > 0 {
                    let i = py as usize * self.w + px as usize;
                    let mut out = blend_u32(self.buf[i], src, alpha_mul);
                    if on_crest && sa > 128 {
                        let luma = (src & 0xff) + ((src >> 8) & 0xff) + ((src >> 16) & 0xff);
                        if luma > 120 {
                            out = blend_u32(out, crest, 0.45);
                        }
                    }
                    self.buf[i] = out;
                }
            }
        }
    }

    pub fn fill_pixel_panel(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        bg: u32,
        hi: u32,
        lo: u32,
        border: u32,
    ) {
        if w < 8 || h < 8 {
            self.fill_rect(x, y, w, h, bg);
            return;
        }
        // Main fill with 3px notched corners
        self.fill_rect(x + 3, y, w - 6, h, bg);
        self.fill_rect(x, y + 3, w, h - 6, bg);
        self.fill_rect(x + 1, y + 2, w - 2, h - 4, bg);
        self.fill_rect(x + 2, y + 1, w - 4, h - 2, bg);

        // Inner 2px bevel (top/left highlight, bottom/right shade)
        self.fill_rect(x + 4, y + 2, w - 8, 2, hi);
        self.fill_rect(x + 2, y + 4, 2, h - 8, hi);
        self.fill_rect(x + 4, y + h - 4, w - 8, 2, lo);
        self.fill_rect(x + w - 4, y + 4, 2, h - 8, lo);

        // Crisp 2px outer border with stepped 2px corner notches
        self.fill_rect(x + 4, y, w - 8, 2, border);
        self.fill_rect(x + 4, y + h - 2, w - 8, 2, border);
        self.fill_rect(x, y + 4, 2, h - 8, border);
        self.fill_rect(x + w - 2, y + 4, 2, h - 8, border);
        self.fill_rect(x + 2, y + 2, 2, 2, border);
        self.fill_rect(x + w - 4, y + 2, 2, 2, border);
        self.fill_rect(x + 2, y + h - 4, 2, 2, border);
        self.fill_rect(x + w - 4, y + h - 4, 2, 2, border);
    }

    pub fn fill_pixel_bevel_rect(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        fill: u32,
        hi: u32,
        lo: u32,
        border: u32,
    ) {
        if w < 6 || h < 6 {
            self.fill_rect(x, y, w, h, fill);
            return;
        }
        // Main fill with 2px notched corners
        self.fill_rect(x + 2, y + 1, w - 4, h - 2, fill);
        self.fill_rect(x + 1, y + 2, w - 2, h - 4, fill);

        // Top highlight strip & bottom 3px shade lip
        let hi_h = if h >= 20 { 2 } else { 1 };
        let lo_h = if h >= 22 { 3 } else { 2 };
        self.fill_rect(x + 2, y + 2, w - 4, hi_h, hi);
        self.fill_rect(x + 2, y + 2, hi_h, (h - 4 - lo_h).max(0), hi);
        self.fill_rect(x + 2, y + h - 2 - lo_h, w - 4, lo_h, lo);

        // Hard 2px pixel border (1px for tiny chips < 18px tall)
        let bt = if h >= 18 { 2 } else { 1 };
        self.fill_rect(x + 2, y, w - 4, bt, border);
        self.fill_rect(x + 2, y + h - bt, w - 4, bt, border);
        self.fill_rect(x, y + 2, bt, h - 4, border);
        self.fill_rect(x + w - bt, y + 2, bt, h - 4, border);
        self.fill_rect(x + 1, y + 1, bt, bt, border);
        self.fill_rect(x + w - 1 - bt, y + 1, bt, bt, border);
        self.fill_rect(x + 1, y + h - 1 - bt, bt, bt, border);
        self.fill_rect(x + w - 1 - bt, y + h - 1 - bt, bt, bt, border);
    }

    pub fn draw_focus_brackets(&mut self, rect: Rect, col: u32, time: f32) {
        let p = if (time * 5.0).sin() > 0.0 { 1 } else { 0 };
        let x0 = rect.x - 3 - p;
        let y0 = rect.y - 3 - p;
        let x1 = rect.x + rect.w + 3 + p;
        let y1 = rect.y + rect.h + 3 + p;
        let w = x1 - x0;
        let h = y1 - y0;
        let dim = rgba(
            (col & 0xff) as u8,
            ((col >> 8) & 0xff) as u8,
            ((col >> 16) & 0xff) as u8,
            150,
        );
        self.stroke_rect(x0 + 1, y0 + 1, w - 2, h - 2, 1, dim);
        let bl = 8.min(w / 3).min(h / 2).max(4);
        self.fill_rect(x0, y0, bl, 2, col);
        self.fill_rect(x0, y0, 2, bl, col);
        self.fill_rect(x1 - bl, y0, bl, 2, col);
        self.fill_rect(x1 - 2, y0, 2, bl, col);
        self.fill_rect(x0, y1 - 2, bl, 2, col);
        self.fill_rect(x0, y1 - bl, 2, bl, col);
        self.fill_rect(x1 - bl, y1 - 2, bl, 2, col);
        self.fill_rect(x1 - 2, y1 - bl, 2, bl, col);
    }

    pub fn blit_sprite_sub_nearest(
        &mut self,
        frame: &crate::assets::SpriteFrame,
        sx0: usize,
        sx1: usize,
        dx: i32,
        dy: i32,
        dw: i32,
        dh: i32,
    ) {
        let sx1 = sx1.min(frame.w);
        if dw <= 0 || dh <= 0 || frame.h == 0 || sx0 >= sx1 {
            return;
        }
        let sub_w = sx1 - sx0;
        let x0 = dx.max(0);
        let y0 = dy.max(0);
        let x1 = (dx + dw).min(self.w as i32);
        let y1 = (dy + dh).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for py in y0..y1 {
            let sy = (((py - dy) as usize) * frame.h / (dh as usize)).min(frame.h - 1);
            let srow = &frame.px[sy * frame.w..(sy + 1) * frame.w];
            let drow = &mut self.buf[py as usize * self.w..];
            for px in x0..x1 {
                let sx = sx0 + (((px - dx) as usize) * sub_w / (dw as usize)).min(sub_w - 1);
                let c = srow[sx];
                if c != 0 {
                    drow[px as usize] = c;
                }
            }
        }
    }

    pub fn blit_sprite_nearest(
        &mut self,
        frame: &crate::assets::SpriteFrame,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    ) {
        if w <= 0 || h <= 0 || frame.w == 0 || frame.h == 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for py in y0..y1 {
            let sy = (((py - y) as usize) * frame.h / (h as usize)).min(frame.h - 1);
            let srow = &frame.px[sy * frame.w..(sy + 1) * frame.w];
            let drow = &mut self.buf[py as usize * self.w..];
            for px in x0..x1 {
                let sx = (((px - x) as usize) * frame.w / (w as usize)).min(frame.w - 1);
                let c = srow[sx];
                if c != 0 {
                    drow[px as usize] = c;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        _fonts: &mut FontCache,
        text: &str,
        x: f32,
        y: f32,
        px: u16,
        col: u32,
        align: TextAlign,
        alpha: f32,
    ) {
        if alpha <= 0.005 || text.is_empty() {
            return;
        }
        let scale = pixel_font::scale_for_px(px);
        let width = pixel_font::measure_text(text, px);
        let mut cx = match align {
            TextAlign::Left => x.round() as i32,
            TextAlign::Center => (x - width * 0.5).round() as i32,
            TextAlign::Right => (x - width).round() as i32,
        };
        let top_y = (y - (pixel_font::CAP_H * scale) as f32 * 0.5).round() as i32;
        let a = (((col >> 24) & 0xff) as f32 * alpha).clamp(0.0, 255.0) as u8;
        if a == 0 {
            return;
        }
        let draw_col = rgba((col & 0xff) as u8, ((col >> 8) & 0xff) as u8, ((col >> 16) & 0xff) as u8, a);

        for ch in text.chars() {
            let gl = pixel_font::glyph(ch);
            for (r, row) in gl.rows.iter().enumerate() {
                let py = top_y + r as i32 * scale;
                for (c_idx, b) in row.bytes().enumerate() {
                    if b == b'#' {
                        self.fill_rect(cx + c_idx as i32 * scale, py, scale, scale, draw_col);
                    }
                }
            }
            cx += (gl.w + pixel_font::TRACKING) * scale;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_outlined(
        &mut self,
        fonts: &mut FontCache,
        text: &str,
        x: f32,
        y: f32,
        px: u16,
        fill: u32,
        outline: u32,
        thick: i32,
        align: TextAlign,
        alpha: f32,
    ) {
        let scale = pixel_font::scale_for_px(px);
        let t = thick.max(1).max(scale.min(2));
        for (ox, oy) in [(-t, 0), (t, 0), (0, -t), (0, t), (-t, -t), (t, -t), (-t, t), (t, t)] {
            self.draw_text(fonts, text, x + ox as f32, y + oy as f32, px, outline, align, alpha);
        }
        self.draw_text(fonts, text, x, y, px, fill, align, alpha);
    }

    /// 16-bit SNES/Neo Geo style arcade text with stepped drop shadow, hard ink outline,
    /// and three-band vertical shading across each glyph row.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_arcade(
        &mut self,
        fonts: &mut FontCache,
        text: &str,
        x: f32,
        y: f32,
        px: u16,
        top_col: u32,
        mid_col: u32,
        bot_col: u32,
        outline_col: u32,
        align: TextAlign,
        alpha: f32,
    ) {
        if alpha <= 0.005 || text.is_empty() {
            return;
        }
        let scale = pixel_font::scale_for_px(px);
        let t = scale.clamp(1, 3);
        let sx = (scale / 2).max(1);
        let sy = scale.clamp(2, 4);

        // 1. Stepped drop shadow
        self.draw_text(fonts, text, x + sx as f32, y + sy as f32, px, outline_col, align, alpha);

        // 2. Crisp 8-neighbor pixel outline
        for (ox, oy) in [(-t, 0), (t, 0), (0, -t), (0, t), (-t, -t), (t, -t), (-t, t), (t, t)] {
            self.draw_text(fonts, text, x + ox as f32, y + oy as f32, px, outline_col, align, alpha);
        }

        // 3. Three-tone vertical arcade bevel fill
        let width = pixel_font::measure_text(text, px);
        let mut cx = match align {
            TextAlign::Left => x.round() as i32,
            TextAlign::Center => (x - width * 0.5).round() as i32,
            TextAlign::Right => (x - width).round() as i32,
        };
        let top_y = (y - (pixel_font::CAP_H * scale) as f32 * 0.5).round() as i32;
        let to_col = |c: u32| -> u32 {
            let a = (((c >> 24) & 0xff) as f32 * alpha).clamp(0.0, 255.0) as u8;
            rgba((c & 0xff) as u8, ((c >> 8) & 0xff) as u8, ((c >> 16) & 0xff) as u8, a)
        };
        let c_top = to_col(top_col);
        let c_mid = to_col(mid_col);
        let c_bot = to_col(bot_col);

        for ch in text.chars() {
            let gl = pixel_font::glyph(ch);
            for (r, row) in gl.rows.iter().enumerate() {
                let py = top_y + r as i32 * scale;
                let row_col = if r <= 2 {
                    c_top
                } else if r <= 5 {
                    c_mid
                } else {
                    c_bot
                };
                for (c_idx, b) in row.bytes().enumerate() {
                    if b == b'#' {
                        self.fill_rect(cx + c_idx as i32 * scale, py, scale, scale, row_col);
                    }
                }
            }
            cx += (gl.w + pixel_font::TRACKING) * scale;
        }
    }

    /// Draw the chunky 16-bit extruded REX RUMBLE logo for the Press screen.
    pub fn draw_logo(&mut self, fonts: &mut FontCache, cx: f32, cy: f32, time: f32) {
        let bob = ((time * 2.0).sin() * 6.0).round();
        let y0 = cy + bob;
        let ink = rgba(0x20, 0x14, 0x0f, 255);
        let brown = rgba(0x4a, 0x23, 0x0b, 255);
        let orange = rgba(0xef, 0x6c, 0x35, 255);
        let gold = rgba(0xff, 0xd2, 0x3f, 255);
        let cream = rgba(0xff, 0xf5, 0xc0, 255);

        for &(word, wy, px, extrude, out_t) in &[
            ("REX", y0 - 70.0, 138u16, 14i32, 6i32),
            ("RUMBLE", y0 + 50.0, 92u16, 10i32, 5i32),
        ] {
            // 1. Stepped dark brown 3D extrusion
            let mut dy = extrude;
            while dy >= 4 {
                self.draw_text(fonts, word, cx + (dy / 4) as f32, wy + dy as f32, px, brown, TextAlign::Center, 1.0);
                dy -= 4;
            }
            // 2. Fiery orange base shadow lip
            self.draw_text(fonts, word, cx, wy + out_t as f32 + 2.0, px, ink, TextAlign::Center, 1.0);
            // 3. Hard INK outline around face
            for (ox, oy) in [
                (-out_t, 0), (out_t, 0), (0, -out_t), (0, out_t),
                (-out_t, -out_t), (out_t, -out_t), (-out_t, out_t), (out_t, out_t),
            ] {
                self.draw_text(fonts, word, cx + ox as f32, wy + oy as f32, px, ink, TextAlign::Center, 1.0);
            }
            // 4. Three-band pixel-arcade bevel fill
            let scale = pixel_font::scale_for_px(px);
            let width = pixel_font::measure_text(word, px);
            let mut gx = (cx - width * 0.5).round() as i32;
            let top_y = (wy - (pixel_font::CAP_H * scale) as f32 * 0.5).round() as i32;
            for ch in word.chars() {
                let gl = pixel_font::glyph(ch);
                for (r, row) in gl.rows.iter().enumerate() {
                    let py = top_y + r as i32 * scale;
                    let col = if r <= 1 {
                        cream
                    } else if r <= 4 {
                        gold
                    } else {
                        orange
                    };
                    for (c_idx, b) in row.bytes().enumerate() {
                        if b == b'#' {
                            self.fill_rect(gx + c_idx as i32 * scale, py, scale, scale, col);
                        }
                    }
                }
                gx += (gl.w + pixel_font::TRACKING) * scale;
            }
        }
        let _ = PI;
    }
}

#[cfg(test)]
mod tests {
    use super::{rgba, Canvas};
    use crate::assets::IconImage;

    fn solid_icon(w: usize, h: usize, col: u32) -> IconImage {
        IconImage {
            w,
            h,
            px: vec![col; w * h],
        }
    }

    fn red(px: u32) -> u32 {
        px & 0xff
    }

    #[test]
    fn blit_icon_meter_fills_bottom_up() {
        let icon = solid_icon(8, 10, rgba(200, 200, 200, 255));

        let mut c_empty = Canvas::new(10, 12);
        c_empty.blit_icon_meter(&icon, 1, 1, 8, 10, 0.0, 0.25);
        assert!(red(c_empty.buf[1 * 10 + 4]) < 80);
        assert!(red(c_empty.buf[10 * 10 + 4]) < 80);

        let mut c_full = Canvas::new(10, 12);
        c_full.blit_icon_meter(&icon, 1, 1, 8, 10, 1.0, 0.25);
        assert!(red(c_full.buf[1 * 10 + 4]) > 180);
        assert!(red(c_full.buf[10 * 10 + 4]) > 180);

        let mut c_half = Canvas::new(10, 12);
        c_half.blit_icon_meter(&icon, 1, 1, 8, 10, 0.5, 0.25);
        let top = red(c_half.buf[2 * 10 + 4]);
        let bot = red(c_half.buf[10 * 10 + 4]);
        assert!(top < 80, "expected dimmed top row, got {top}");
        assert!(bot > 180, "expected lit bottom row, got {bot}");
        assert!(bot > top);
    }
}
