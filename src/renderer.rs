use crate::ascii::AsciiGrid;
use fontdue::{Font, FontSettings, Metrics};
use std::collections::HashMap;

struct CachedGlyph {
    metrics: Metrics,
    bitmap: Vec<u8>,
}

pub struct AsciiRenderer {
    font: Font,
    cached_size_tenths: u32,
    cache: HashMap<char, CachedGlyph>,
    pub cell_w: usize,
    pub cell_h: usize,
    ascent: f32,
}

impl AsciiRenderer {
    pub fn new() -> Result<Self, String> {
        let candidates = [
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\CascadiaMono.ttf",
            r"C:\Windows\Fonts\lucon.ttf",
            r"C:\Windows\Fonts\cour.ttf",
        ];
        let bytes = candidates
            .iter()
            .find_map(|p| std::fs::read(p).ok())
            .ok_or_else(|| "Font monospace sistem (Consolas/Cascadia/Courier) tidak ditemukan.".to_owned())?;

        let font = Font::from_bytes(bytes, FontSettings::default())
            .map_err(|e| format!("Gagal memuat font monospace: {e}"))?;

        let mut r = Self {
            font,
            cached_size_tenths: 0,
            cache: HashMap::new(),
            cell_w: 7,
            cell_h: 13,
            ascent: 10.0,
        };
        r.prepare(12.0, 1.08);
        Ok(r)
    }

    pub fn prepare(&mut self, font_size: f32, line_height: f32) {
        let size = font_size.clamp(6.0, 32.0);
        let key = (size * 10.0).round() as u32;
        if self.cached_size_tenths != key {
            self.cache.clear();
            self.cached_size_tenths = key;
        }
        let m = self.font.metrics('M', size);
        self.cell_w = m.advance_width.ceil().max(4.0) as usize;
        self.cell_h = (size * line_height.clamp(0.85, 1.6)).ceil().max(5.0) as usize;
        self.ascent = self
            .font
            .horizontal_line_metrics(size)
            .map(|lm| lm.ascent)
            .unwrap_or(size * 0.78);
    }

    pub fn output_dims(&self, cols: usize, rows: usize, even_for_video: bool) -> (usize, usize) {
        let mut w = (cols * self.cell_w).max(2);
        let mut h = (rows * self.cell_h).max(2);
        if even_for_video {
            if w % 2 == 1 {
                w += 1;
            }
            if h % 2 == 1 {
                h += 1;
            }
        }
        (w, h)
    }

    fn glyph(&mut self, ch: char) -> &CachedGlyph {
        let size = self.cached_size_tenths as f32 / 10.0;
        self.cache.entry(ch).or_insert_with(|| {
            let (metrics, bitmap) = self.font.rasterize(ch, size);
            CachedGlyph { metrics, bitmap }
        })
    }

    /// Rasterisasi AsciiGrid menjadi buffer RGB24 (dipakai preview, PNG, & MP4)
    pub fn render_rgb(
        &mut self,
        grid: &AsciiGrid,
        font_size: f32,
        line_height: f32,
        even_for_video: bool,
    ) -> (usize, usize, Vec<u8>) {
        self.prepare(font_size, line_height);
        let (out_w, out_h) = self.output_dims(grid.cols, grid.rows, even_for_video);
        let mut buf = vec![0_u8; out_w * out_h * 3];

        // Fill background
        let [br, bg, bb] = grid.bg;
        for px in buf.chunks_exact_mut(3) {
            px[0] = br;
            px[1] = bg;
            px[2] = bb;
        }

        let cell_w = self.cell_w;
        let cell_h = self.cell_h;
        let baseline_offset = ((cell_h as f32 - font_size) * 0.5 + self.ascent).round() as i32;

        for row in 0..grid.rows {
            let y0 = row * cell_h;
            for col in 0..grid.cols {
                let idx = row * grid.cols + col;
                let ch = grid.chars[idx];
                if ch == ' ' {
                    continue;
                }
                let x0 = col * cell_w;
                let [fr, fg, fb] = grid.colors[idx];

                // Raster blok penuh tanpa celah agar mode Blocks tajam
                if matches!(ch, '░' | '▒' | '▓' | '█') {
                    let level: u8 = match ch {
                        '░' => 64,
                        '▒' => 132,
                        '▓' => 196,
                        _ => 255,
                    };
                    for dy in 0..cell_h {
                        let py = y0 + dy;
                        if py >= out_h {
                            break;
                        }
                        for dx in 0..cell_w {
                            let px = x0 + dx;
                            if px >= out_w {
                                break;
                            }
                            let a = level as u32;
                            let inv = 255 - a;
                            let p = (py * out_w + px) * 3;
                            buf[p] = ((fr as u32 * a + br as u32 * inv) / 255) as u8;
                            buf[p + 1] = ((fg as u32 * a + bg as u32 * inv) / 255) as u8;
                            buf[p + 2] = ((fb as u32 * a + bb as u32 * inv) / 255) as u8;
                        }
                    }
                    continue;
                }

                let g = self.glyph(ch);
                if g.metrics.width == 0 || g.metrics.height == 0 {
                    continue;
                }

                let center_pad = ((cell_w as i32 - g.metrics.advance_width.round() as i32) / 2).max(0);
                let gx0 = x0 as i32 + center_pad + g.metrics.xmin;
                let gy0 = y0 as i32 + baseline_offset - g.metrics.height as i32 - g.metrics.ymin;

                for dy in 0..g.metrics.height {
                    let py = gy0 + dy as i32;
                    if py < 0 || py >= out_h as i32 {
                        continue;
                    }
                    for dx in 0..g.metrics.width {
                        let px = gx0 + dx as i32;
                        if px < 0 || px >= out_w as i32 {
                            continue;
                        }
                        let alpha = g.bitmap[dy * g.metrics.width + dx] as u32;
                        if alpha == 0 {
                            continue;
                        }
                        let inv = 255 - alpha;
                        let p = (py as usize * out_w + px as usize) * 3;
                        buf[p] = ((fr as u32 * alpha + buf[p] as u32 * inv) / 255) as u8;
                        buf[p + 1] = ((fg as u32 * alpha + buf[p + 1] as u32 * inv) / 255) as u8;
                        buf[p + 2] = ((fb as u32 * alpha + buf[p + 2] as u32 * inv) / 255) as u8;
                    }
                }
            }
        }

        (out_w, out_h, buf)
    }
}
