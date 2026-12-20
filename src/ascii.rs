use image::{imageops::FilterType, DynamicImage};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharsetPreset {
    Classic,
    Detailed,
    Blocks,
    Minimal,
    Binary,
    Custom,
}

impl CharsetPreset {
    pub const ALL: [Self; 6] = [
        Self::Classic,
        Self::Detailed,
        Self::Blocks,
        Self::Minimal,
        Self::Binary,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Detailed => "Detailed",
            Self::Blocks => "Blocks",
            Self::Minimal => "Minimal",
            Self::Binary => "Binary",
            Self::Custom => "Custom",
        }
    }

    pub fn chars(self) -> &'static str {
        match self {
            Self::Classic => " .:-=+*#%@",
            Self::Detailed => " .'`^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$",
            Self::Blocks => " ░▒▓█",
            Self::Minimal => " .:+*#",
            Self::Binary => " 01",
            Self::Custom => " .:-=+*#%@",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorMode {
    Monochrome,
    Original,
    Amber,
    Phosphor,
    CustomTint,
}

impl ColorMode {
    pub const ALL: [Self; 5] = [
        Self::Monochrome,
        Self::Original,
        Self::Amber,
        Self::Phosphor,
        Self::CustomTint,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Monochrome => "Mono",
            Self::Original => "Color",
            Self::Amber => "Amber",
            Self::Phosphor => "Green",
            Self::CustomTint => "Tint",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DitherMode {
    None,
    Bayer4x4,
}

#[derive(Clone, PartialEq, Debug)]
pub struct AsciiSettings {
    pub cols: u32,
    pub char_aspect: f32,
    pub font_size: f32,
    pub line_height: f32,
    pub preset: CharsetPreset,
    pub custom_ramp: String,
    pub invert: bool,
    pub brightness: f32,
    pub contrast: f32,
    pub gamma: f32,
    pub edge_boost: f32,
    pub dither: DitherMode,
    pub color_mode: ColorMode,
    pub fg_mono: [u8; 3],
    pub custom_tint: [u8; 3],
    pub bg_color: [u8; 3],
    pub target_fps: u32,
    pub include_audio: bool,
}

impl Default for AsciiSettings {
    fn default() -> Self {
        Self {
            cols: 120,
            char_aspect: 0.50,
            font_size: 12.0,
            line_height: 1.08,
            preset: CharsetPreset::Classic,
            custom_ramp: " .:-=+*#%@".to_owned(),
            invert: false,
            brightness: 0.0,
            contrast: 1.15,
            gamma: 1.0,
            edge_boost: 0.0,
            dither: DitherMode::None,
            color_mode: ColorMode::Original,
            fg_mono: [232, 235, 240],
            custom_tint: [120, 195, 255],
            bg_color: [11, 12, 15],
            target_fps: 15,
            include_audio: true,
        }
    }
}

impl AsciiSettings {
    pub fn active_ramp(&self) -> Vec<char> {
        let src = if self.preset == CharsetPreset::Custom {
            if self.custom_ramp.chars().count() >= 2 {
                self.custom_ramp.as_str()
            } else {
                CharsetPreset::Classic.chars()
            }
        } else {
            self.preset.chars()
        };
        let mut ramp: Vec<char> = src.chars().collect();
        if self.invert {
            ramp.reverse();
        }
        ramp
    }
}

pub struct AsciiGrid {
    pub cols: usize,
    pub rows: usize,
    pub chars: Vec<char>,
    pub colors: Vec<[u8; 3]>,
    pub bg: [u8; 3],
}

const BAYER_4X4: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

#[inline]
fn adjust_channel(v: f32, brightness: f32, contrast: f32, gamma: f32) -> f32 {
    let c = ((v - 0.5) * contrast + 0.5 + brightness).clamp(0.0, 1.0);
    c.powf(1.0 / gamma.max(0.1))
}

#[inline]
fn tint_rgb(lum: f32, tint: [u8; 3]) -> [u8; 3] {
    let k = lum.clamp(0.08, 1.0);
    [
        (tint[0] as f32 * k).round().min(255.0) as u8,
        (tint[1] as f32 * k).round().min(255.0) as u8,
        (tint[2] as f32 * k).round().min(255.0) as u8,
    ]
}

pub fn convert_image(img: &DynamicImage, settings: &AsciiSettings) -> AsciiGrid {
    let cols = settings.cols.clamp(20, 320) as usize;
    let src_w = img.width().max(1) as f32;
    let src_h = img.height().max(1) as f32;
    let rows = ((src_h / src_w) * cols as f32 * settings.char_aspect)
        .round()
        .clamp(8.0, 220.0) as usize;

    let resized = img
        .resize_exact(cols as u32, rows as u32, FilterType::Triangle)
        .to_rgb8();

    let ramp = settings.active_ramp();
    let max_idx = (ramp.len() - 1) as f32;

    // Buffer luminansi untuk kalkulasi Sobel edge jika diaktifkan
    let total = cols * rows;
    let mut lums = vec![0.0_f32; total];
    let mut adj_rgb = vec![[0_u8; 3]; total];

    for y in 0..rows {
        for x in 0..cols {
            let p = resized.get_pixel(x as u32, y as u32).0;
            let r = adjust_channel(p[0] as f32 / 255.0, settings.brightness, settings.contrast, settings.gamma);
            let g = adjust_channel(p[1] as f32 / 255.0, settings.brightness, settings.contrast, settings.gamma);
            let b = adjust_channel(p[2] as f32 / 255.0, settings.brightness, settings.contrast, settings.gamma);
            let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 1.0);
            let idx = y * cols + x;
            lums[idx] = lum;
            adj_rgb[idx] = [
                (r * 255.0).round() as u8,
                (g * 255.0).round() as u8,
                (b * 255.0).round() as u8,
            ];
        }
    }

    let mut chars = Vec::with_capacity(total);
    let mut colors = Vec::with_capacity(total);
    let edge_threshold = 1.15 - settings.edge_boost * 0.78;

    let sample = |x: isize, y: isize| -> f32 {
        let cx = x.clamp(0, cols as isize - 1) as usize;
        let cy = y.clamp(0, rows as isize - 1) as usize;
        lums[cy * cols + cx]
    };

    for y in 0..rows {
        for x in 0..cols {
            let i = y * cols + x;
            let mut lum = lums[i];

            if settings.dither == DitherMode::Bayer4x4 {
                let bayer = (BAYER_4X4[y & 3][x & 3] / 16.0) - 0.5;
                lum = (lum + bayer * 0.14).clamp(0.0, 1.0);
            }

            let mut ch = ramp[(lum * max_idx).round().clamp(0.0, max_idx) as usize];

            if settings.edge_boost > 0.02 && x > 0 && y > 0 && x + 1 < cols && y + 1 < rows {
                let ix = x as isize;
                let iy = y as isize;
                let gx = -sample(ix - 1, iy - 1) - 2.0 * sample(ix - 1, iy) - sample(ix - 1, iy + 1)
                    + sample(ix + 1, iy - 1) + 2.0 * sample(ix + 1, iy) + sample(ix + 1, iy + 1);
                let gy = -sample(ix - 1, iy - 1) - 2.0 * sample(ix, iy - 1) - sample(ix + 1, iy - 1)
                    + sample(ix - 1, iy + 1) + 2.0 * sample(ix, iy + 1) + sample(ix + 1, iy + 1);
                let mag = (gx * gx + gy * gy).sqrt();
                if mag > edge_threshold {
                    let angle = gy.atan2(gx).abs();
                    ch = if angle < 0.35 || angle > 2.79 {
                        '|'
                    } else if angle > 1.22 && angle < 1.92 {
                        '-'
                    } else if gx * gy > 0.0 {
                        '\\'
                    } else {
                        '/'
                    };
                }
            }

            let color = match settings.color_mode {
                ColorMode::Monochrome => settings.fg_mono,
                ColorMode::Original => adj_rgb[i],
                ColorMode::Amber => tint_rgb(lum, [242, 174, 70]),
                ColorMode::Phosphor => tint_rgb(lum, [86, 232, 138]),
                ColorMode::CustomTint => tint_rgb(lum, settings.custom_tint),
            };

            chars.push(ch);
            colors.push(color);
        }
    }

    AsciiGrid {
        cols,
        rows,
        chars,
        colors,
        bg: settings.bg_color,
    }
}

impl AsciiGrid {
    pub fn to_plain_text(&self) -> String {
        let mut out = String::with_capacity((self.cols + 1) * self.rows);
        for y in 0..self.rows {
            let start = y * self.cols;
            for x in 0..self.cols {
                out.push(self.chars[start + x]);
            }
            if y + 1 < self.rows {
                out.push('\n');
            }
        }
        out
    }

    pub fn to_html(&self, title: &str) -> String {
        let [br, bg, bb] = self.bg;
        let mut html = format!(
            "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title>\
             <style>body{{margin:0;padding:24px;background:#{br:02x}{bg:02x}{bb:02x};display:flex;justify-content:center;}}\
             pre{{font-family:Consolas,'Cascadia Mono',monospace;font-size:10px;line-height:1.06;letter-spacing:0;margin:0;}}</style>\
             </head><body><pre>"
        );
        for y in 0..self.rows {
            let start = y * self.cols;
            let mut prev_col: Option<[u8; 3]> = None;
            for x in 0..self.cols {
                let col = self.colors[start + x];
                let ch = self.chars[start + x];
                if prev_col != Some(col) {
                    if prev_col.is_some() {
                        html.push_str("</span>");
                    }
                    html.push_str(&format!("<span style=\"color:#{:02x}{:02x}{:02x}\">", col[0], col[1], col[2]));
                    prev_col = Some(col);
                }
                match ch {
                    '<' => html.push_str("&lt;"),
                    '>' => html.push_str("&gt;"),
                    '&' => html.push_str("&amp;"),
                    c => html.push(c),
                }
            }
            if prev_col.is_some() {
                html.push_str("</span>");
            }
            html.push('\n');
        }
        html.push_str("</pre></body></html>");
        html
    }
}
