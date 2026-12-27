// cjk — wide-glyph (Chinese/emoji) rendering for aginx-term (M38a).
//
// The 5x8 bitmap font in font.rs stays the ASCII fast path and the boot
// fallback; this module rasterizes codepoints that need more than 8 rows
// through ab_glyph against a Noto Sans Mono CJK SC subset (OFL; the frozen
// asset rootfs/usr/share/fonts/agterm-cjk.otf rides the aginx-term PACKAGE
// since L0 — font_path probes the pkgfiles tree). If no font file is found
// (package absent, recovery boot, adb-pushed aginx-term) the terminal
// degrades to today's '?' fallback for CJK instead of failing to start.
//
// ab_glyph has no hinting; at terminal cell sizes (>= ~24 px) rasterizing
// at the exact pixel size and alpha-blending the coverage is enough
// (docs/DEVICE.md 软件侧 #3). Coverage is cached per (char, px) — the
// grid redraws cells constantly, rasterizing every frame would be silly.
// Cap the cache so a pathological scrollback of unique glyphs can't grow
// it without bound.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use ab_glyph::{Font, FontArc, Glyph, Point, PxScale, ScaleFont};

const FONT_PATH: &str = "/usr/share/fonts/agterm-cjk.otf";
// L0 (刀4): the font left the image with aginx-term itself — it rides the
// package tree now. Same layout rule as every tree package: files/ members
// land under /var/lib/aginx/pkgfiles/<name>/.
const PKGFILES_FONT_PATH: &str =
    "/var/lib/aginx/pkgfiles/aginx-term/share/fonts/agterm-cjk.otf";
#[allow(dead_code)]
const HOST_DEV_FONT_PATH: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../rootfs/usr/share/fonts/agterm-cjk.otf");
const CACHE_CAP: usize = 2048;

/// Override for the host/adb dev loop (`aginx-term --ppm`, pre-rebake pushes):
/// AGINX_TERM_CJK_FONT=/path/to/agterm-cjk.otf. On device the font lives in
/// the aginx-term package tree (L0); the baked path is probed first so a
/// dev-pushed binary on an old full image still finds its font.
fn font_path() -> String {
    if let Ok(p) = std::env::var("AGINX_TERM_CJK_FONT") {
        return p;
    }
    if std::path::Path::new(FONT_PATH).exists() {
        FONT_PATH.to_string()
    } else if std::path::Path::new(PKGFILES_FONT_PATH).exists() {
        PKGFILES_FONT_PATH.to_string()
    } else {
        #[cfg(not(test))]
        {
            return HOST_DEV_FONT_PATH.to_string();
        }
        #[cfg(test)]
        {
            PKGFILES_FONT_PATH.to_string()
        }
    }
}

/// Terminal cell width of `ch` in monospace cells: 0 for combining marks,
/// variation selectors, and zero-width formatters; 2 for CJK, fullwidth forms,
/// and standard wide emoji (matching Rust `unicode-width` used by Grok/Ratatui);
/// 1 otherwise (including box drawing, block elements, braille, geometric arrows).
pub fn char_width(ch: char) -> usize {
    let c = ch as u32;
    if c == 0 {
        return 0;
    }
    match c {
        // Zero-width combining marks, variation selectors, ZWJ/ZWNJ, soft hyphen, BOM
        0x00AD
        | 0x0300..=0x036F
        | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1DFF
        | 0x200B..=0x200F
        | 0x202A..=0x202E
        | 0x2060..=0x206F
        | 0x20D0..=0x20FF
        | 0xFE00..=0xFE0F
        | 0xFE20..=0xFE2F
        | 0xFEFF
        | 0xE0100..=0xE01EF => 0,
        // Wide CJK, fullwidth punctuation, and standard wide emoji
        0x1100..=0x115F
        | 0x231A..=0x231B
        | 0x2329..=0x232A
        | 0x23E9..=0x23EC
        | 0x23F0
        | 0x23F3
        | 0x25FD..=0x25FE
        | 0x2614..=0x2615
        | 0x2648..=0x2653
        | 0x267F
        | 0x2693
        | 0x26A1
        | 0x26AA..=0x26AB
        | 0x26BD..=0x26BE
        | 0x26C4..=0x26C5
        | 0x26CE
        | 0x26D4
        | 0x26EA
        | 0x26F2..=0x26F3
        | 0x26F5
        | 0x26FA
        | 0x26FD
        | 0x2705
        | 0x270A..=0x270B
        | 0x2728
        | 0x274C
        | 0x274E
        | 0x2753..=0x2755
        | 0x2757
        | 0x2795..=0x2797
        | 0x27B0
        | 0x27BF
        | 0x2B1B..=0x2B1C
        | 0x2B50
        | 0x2B55
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0xA4CF
        | 0xA960..=0xA97F
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE19
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F004
        | 0x1F0CF
        | 0x1F18E
        | 0x1F191..=0x1F19A
        | 0x1F200..=0x1F2FF
        | 0x1F300..=0x1F64F
        | 0x1F680..=0x1F6FF
        | 0x1F7E0..=0x1F7EB
        | 0x1F900..=0x1F9FF
        | 0x1FA70..=0x1FAFF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

fn font() -> Option<&'static FontArc> {
    static FONT: OnceLock<Option<FontArc>> = OnceLock::new();
    FONT.get_or_init(|| std::fs::read(font_path()).ok().and_then(|b| FontArc::try_from_vec(b).ok()))
        .as_ref()
}

struct Raster {
    w: usize,
    h: usize,
    cov: Vec<u8>,
}

type RasterCache = Mutex<HashMap<(char, u32), Arc<Raster>>>;
type PropCache = Mutex<HashMap<(char, u32), Arc<PropGlyph>>>;

static CACHE: OnceLock<RasterCache> = OnceLock::new();

fn lock_cache<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn raster(ch: char, px: f32) -> Option<Arc<Raster>> {
    let font = font()?;
    let gid = font.glyph_id(ch);
    if gid == ab_glyph::GlyphId(0) {
        return None; // not in the subset — caller falls back to '?'
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (ch, px.to_bits());
    if let Some(r) = lock_cache(cache).get(&key) {
        return Some(Arc::clone(r));
    }
    // ab_glyph's PxScale is pixels of LINE HEIGHT (ascent+descent+gap), not
    // per-em (see Font::pt_to_px_scale). This font's line is 1.448 em tall, so
    // an unadjusted PxScale renders glyphs ~0.69x. Convert our em-sized `px`
    // into the line-height space; the baseline offset stays ascent/em-scaled.
    let upem = font.units_per_em().unwrap_or(1000.0);
    let line_h = font.height_unscaled();
    let scale = px * line_h / upem;
    let ascent = font.ascent_unscaled() * px / upem;
    let glyph = Glyph {
        id: gid,
        scale: PxScale { x: scale, y: scale },
        position: Point { x: 0.0, y: ascent },
    };
    let og = font.outline_glyph(glyph)?;
    // og.draw emits (x, y) already relative to px_bounds.min (the rasterizer
    // is sized to the bounds); size cov from the bounds and index directly.
    let b = og.px_bounds();
    let rw = b.width().max(0.0) as usize;
    let rh = b.height().max(0.0) as usize;
    let mut cov = vec![0u8; rw * rh];
    og.draw(|x, y, c| {
        if (x as usize) < rw && (y as usize) < rh {
            cov[y as usize * rw + x as usize] = (c.clamp(0.0, 1.0) * 255.0) as u8;
        }
    });
    let r = Arc::new(Raster { w: rw, h: rh, cov });
    let mut guard = lock_cache(cache);
    if guard.len() >= CACHE_CAP {
        guard.clear(); // simple bound; glyph mixes are small and re-rasterize cheap
    }
    guard.insert(key, Arc::clone(&r));
    Some(r)
}

/// Blit `ch` into the cell box (x..x+box_w, y..y+box_h), ink centered in
/// the box, alpha-blended over whatever is already there (the row bg).
/// Returns false when the glyph can't render (no font / not in subset) —
/// the caller then draws the bitmap '?' fallback.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    box_w: usize,
    box_h: usize,
    px: f32,
    ch: char,
    color: u32,
) -> bool {
    let Some(r) = raster(ch, px) else {
        return false;
    };
    let dx = x + (box_w as i32 - r.w as i32) / 2;
    let dy = y + (box_h as i32 - r.h as i32) / 2;
    let (fr, fg, fb) = ((color >> 16) & 0xFF, (color >> 8) & 0xFF, color & 0xFF);
    for j in 0..r.h {
        let py = dy + j as i32;
        if py < 0 || py >= h as i32 {
            continue;
        }
        for i in 0..r.w {
            let pxx = dx + i as i32;
            if pxx < 0 || pxx >= w as i32 {
                continue;
            }
            let a = r.cov[j * r.w + i] as u32;
            if a == 0 {
                continue;
            }
            let idx = py as usize * pitch + pxx as usize;
            let p = pix[idx];
            let (pr, pg, pb) = ((p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF);
            // signed: the boot faces draw glyphs over the IDLE_BG cast
            // (r=0x02) with an r=0x00 foreground — unsigned f-b underflows
            let mix = |f: u32, b: u32| ((b as i32 + ((f as i32 - b as i32) * a as i32) / 255) as u32) & 0xFF;
            pix[idx] = (mix(fr, pr) << 16) | (mix(fg, pg) << 8) | mix(fb, pb);
        }
    }
    true
}

// ---------------- Proportional anti-aliased UI typography (Phone Shell v2) ----------------

struct PropGlyph {
    w: usize,
    h: usize,
    min_x: i32,
    min_y: i32,
    adv: i32,
    cov: Vec<u8>,
}

static PROP_CACHE: OnceLock<PropCache> = OnceLock::new();

pub fn has_font() -> bool {
    font().is_some()
}

fn raster_prop(ch: char, px: f32) -> Option<Arc<PropGlyph>> {
    let f = font()?;
    let key = (ch, px.to_bits());
    let cache = PROP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(g) = lock_cache(cache).get(&key) {
        return Some(Arc::clone(g));
    }

    let upem = f.units_per_em().unwrap_or(1000.0);
    let line_h = f.height_unscaled();
    let sc = PxScale::from(px * line_h / upem);
    let ascent = f.ascent_unscaled() * px / upem;
    let gid = f.glyph_id(ch);
    if gid == ab_glyph::GlyphId(0) && !ch.is_whitespace() {
        return None;
    }

    let scaled = f.as_scaled(sc);
    let adv = if ch == ' ' {
        (px * 0.32).round().max(4.0) as i32
    } else if ch == '·' || ch == '•' {
        (px * 0.56).round().max(8.0) as i32
    } else {
        scaled.h_advance(gid).round().max(2.0) as i32
    };

    let glyph = Glyph {
        id: gid,
        scale: sc,
        position: Point { x: 0.0, y: ascent },
    };

    let res = Arc::new(if let Some(og) = f.outline_glyph(glyph) {
        let b = og.px_bounds();
        let rw = b.width().ceil().max(0.0) as usize;
        let rh = b.height().ceil().max(0.0) as usize;
        let mut cov = vec![0u8; rw * rh];
        og.draw(|x, y, c| {
            let ux = x as usize;
            let uy = y as usize;
            if ux < rw && uy < rh {
                cov[uy * rw + ux] = (c.clamp(0.0, 1.0) * 255.0) as u8;
            }
        });
        let min_x = if ch == '·' || ch == '•' {
            (adv - rw as i32) / 2
        } else {
            b.min.x.floor() as i32
        };
        PropGlyph {
            w: rw,
            h: rh,
            min_x,
            min_y: b.min.y.floor() as i32,
            adv,
            cov,
        }
    } else {
        PropGlyph {
            w: 0,
            h: 0,
            min_x: 0,
            min_y: 0,
            adv,
            cov: Vec::new(),
        }
    });

    let mut guard = lock_cache(cache);
    if guard.len() >= CACHE_CAP {
        guard.clear();
    }
    guard.insert(key, Arc::clone(&res));
    Some(res)
}

/// Measure pixel width of `s` rendered with proportional anti-aliased OTF typography.
pub fn measure_prop(s: &str, px: f32, tracking: i32) -> i32 {
    if !has_font() {
        return s
            .chars()
            .map(|c| {
                let w = if char_width(c) == 2 { px } else { px * 0.55 };
                w.round() as i32 + tracking
            })
            .sum::<i32>()
            .saturating_sub(tracking)
            .max(0);
    }
    let px_bits = px.to_bits();
    let cache = PROP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut total = 0i32;
    let mut count = 0i32;
    // Fast path: check cached advances under a single lock with zero Vec/Arc clones;
    // only drop the lock to rasterize on a cold cache miss.
    {
        let mut guard = Some(lock_cache(cache));
        for ch in s.chars() {
            let adv = if let Some(g) = guard.as_ref().and_then(|m| m.get(&(ch, px_bits))) {
                g.adv
            } else {
                drop(guard.take());
                let a = raster_prop(ch, px)
                    .or_else(|| raster_prop('?', px))
                    .map(|g| g.adv)
                    .unwrap_or((px * 0.55) as i32);
                guard = Some(lock_cache(cache));
                a
            };
            total += adv;
            count += 1;
        }
    }
    if count > 1 {
        total += tracking * (count - 1);
    }
    total.max(0)
}

/// Draw anti-aliased proportional text (ASCII + digits + CJK on unified baseline).
/// Set `bold = true` for crisp faux-semibold weight on titles and hero numbers.
#[allow(clippy::too_many_arguments)]
pub fn draw_prop(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    s: &str,
    px: f32,
    tracking: i32,
    bold: bool,
    color: u32,
) -> i32 {
    let mut cur_x = x;
    let fr = ((color >> 16) & 0xFF) as i32;
    let fg = ((color >> 8) & 0xFF) as i32;
    let fb = (color & 0xFF) as i32;

    for ch in s.chars() {
        let Some(g) = raster_prop(ch, px).or_else(|| raster_prop('?', px)) else {
            cur_x += (px * 0.55) as i32 + tracking;
            continue;
        };
        let gx0 = cur_x + g.min_x;
        let gy0 = y + g.min_y;
        let passes = if bold { 2 } else { 1 };
        for pass in 0..passes {
            let x_off = pass;
            for j in 0..g.h {
                let py = gy0 + j as i32;
                if py < 0 || py >= h as i32 {
                    continue;
                }
                let row_off = py as usize * pitch;
                let cov_row = j * g.w;
                for i in 0..g.w {
                    let pxx = gx0 + i as i32 + x_off;
                    if pxx < 0 || pxx >= w as i32 {
                        continue;
                    }
                    let mut a = g.cov[cov_row + i] as i32;
                    if a == 0 {
                        continue;
                    }
                    if bold && pass == 1 {
                        a = (a * 145) >> 8;
                    }
                    let idx = row_off + pxx as usize;
                    let dst = pix[idx];
                    let dr = ((dst >> 16) & 0xFF) as i32;
                    let dg = ((dst >> 8) & 0xFF) as i32;
                    let db = (dst & 0xFF) as i32;
                    let nr = (dr + (((fr - dr) * a + 128) >> 8)).clamp(0, 255) as u32;
                    let ng = (dg + (((fg - dg) * a + 128) >> 8)).clamp(0, 255) as u32;
                    let nb = (db + (((fb - db) * a + 128) >> 8)).clamp(0, 255) as u32;
                    pix[idx] = (nr << 16) | (ng << 8) | nb;
                }
            }
        }
        cur_x += g.adv + tracking;
    }
    cur_x
}

/// Draw a single baseline-aligned, anti-aliased glyph inside a monospace terminal cell
/// `(x..x+box_w, y..y+box_h)` clipped strictly to the cell box so adjacent cells never bleed.
/// Returns `false` if `agterm-cjk.otf` is absent or lacks `ch` (caller falls back to bitmap).
#[allow(clippy::too_many_arguments)]
pub fn draw_mono_cell(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    box_w: usize,
    box_h: usize,
    px: f32,
    ch: char,
    bold: bool,
    color: u32,
) -> bool {
    let Some(g) = raster_prop(ch, px) else {
        return false;
    };
    if g.w == 0 || g.h == 0 {
        return true;
    }
    let fr = ((color >> 16) & 0xFF) as i32;
    let fg = ((color >> 8) & 0xFF) as i32;
    let fb = (color & 0xFF) as i32;

    // Center horizontally inside the monospace cell (preserving natural advance balance
    // while keeping baseline exact vertically via `g.min_y`).
    let gx0 = if g.w as i32 <= box_w as i32 {
        x + (box_w as i32 - g.w as i32) / 2
    } else {
        x
    };
    // Position baseline so both tall brackets/ascenders and deep descenders (g, y, p, q, [])
    // fit cleanly inside `box_h` with breathing room for underlines at the bottom edge.
    let y_pad = ((box_h as f32 - px * 1.16) * 0.35).round().max(0.0) as i32;
    let gy0 = y + y_pad + g.min_y;
    let clip_x0 = x.max(0);
    let clip_x1 = (x + box_w as i32).min(w as i32);
    let clip_y0 = y.max(0);
    let clip_y1 = (y + box_h as i32).min(h as i32);

    let passes = if bold { 2 } else { 1 };
    for pass in 0..passes {
        for j in 0..g.h {
            let py = gy0 + j as i32;
            if py < clip_y0 || py >= clip_y1 {
                continue;
            }
            let row_off = py as usize * pitch;
            let cov_row = j * g.w;
            for i in 0..g.w {
                let pxx = gx0 + i as i32 + pass;
                if pxx < clip_x0 || pxx >= clip_x1 {
                    continue;
                }
                let mut a = g.cov[cov_row + i] as i32;
                if a == 0 {
                    continue;
                }
                if bold && pass == 1 {
                    a = (a * 150) >> 8;
                }
                let idx = row_off + pxx as usize;
                let dst = pix[idx];
                let dr = ((dst >> 16) & 0xFF) as i32;
                let dg = ((dst >> 8) & 0xFF) as i32;
                let db = (dst & 0xFF) as i32;
                let nr = (dr + (((fr - dr) * a + 128) >> 8)).clamp(0, 255) as u32;
                let ng = (dg + (((fg - dg) * a + 128) >> 8)).clamp(0, 255) as u32;
                let nb = (db + (((fb - db) * a + 128) >> 8)).clamp(0, 255) as u32;
                pix[idx] = (nr << 16) | (ng << 8) | nb;
            }
        }
    }
    true
}
