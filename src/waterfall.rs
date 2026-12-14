use std::collections::VecDeque;
use eframe::egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorPalette {
    Turbo,
    Inferno,
    Viridis,
    Phosphor,
}

impl ColorPalette {
    pub const ALL: [ColorPalette; 4] = [
        ColorPalette::Turbo,
        ColorPalette::Inferno,
        ColorPalette::Viridis,
        ColorPalette::Phosphor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColorPalette::Turbo => "Turbo (SDR Classic)",
            ColorPalette::Inferno => "Inferno (Thermal)",
            ColorPalette::Viridis => "Viridis (Perceptual)",
            ColorPalette::Phosphor => "Green Phosphor",
        }
    }

    pub fn map_norm(self, t: f32) -> Color32 {
        let x = t.clamp(0.0, 1.0);
        match self {
            ColorPalette::Turbo => sample_stops(
                x,
                &[
                    (0.00, [0, 0, 0]),
                    (0.18, [22, 62, 168]),
                    (0.38, [24, 185, 215]),
                    (0.58, [95, 232, 102]),
                    (0.78, [248, 212, 46]),
                    (0.92, [242, 86, 28]),
                    (1.00, [255, 235, 235]),
                ],
            ),
            ColorPalette::Inferno => sample_stops(
                x,
                &[
                    (0.00, [0, 0, 0]),
                    (0.25, [66, 15, 117]),
                    (0.50, [147, 38, 103]),
                    (0.75, [221, 81, 58]),
                    (0.92, [252, 165, 10]),
                    (1.00, [252, 255, 164]),
                ],
            ),
            ColorPalette::Viridis => sample_stops(
                x,
                &[
                    (0.00, [0, 0, 0]),
                    (0.25, [59, 82, 139]),
                    (0.50, [33, 145, 140]),
                    (0.75, [94, 201, 98]),
                    (1.00, [253, 231, 37]),
                ],
            ),
            ColorPalette::Phosphor => sample_stops(
                x,
                &[
                    (0.00, [0, 0, 0]),
                    (0.30, [10, 58, 24]),
                    (0.60, [28, 148, 56]),
                    (0.85, [96, 235, 112]),
                    (1.00, [220, 255, 224]),
                ],
            ),
        }
    }
}

fn sample_stops(t: f32, stops: &[(f32, [u8; 3])]) -> Color32 {
    if t <= stops[0].0 {
        let c = stops[0].1;
        return Color32::from_rgb(c[0], c[1], c[2]);
    }
    for pair in stops.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if t <= t1 {
            let u = ((t - t0) / (t1 - t0).max(1e-5)).clamp(0.0, 1.0);
            let r = (c0[0] as f32 + (c1[0] as f32 - c0[0] as f32) * u) as u8;
            let g = (c0[1] as f32 + (c1[1] as f32 - c0[1] as f32) * u) as u8;
            let b = (c0[2] as f32 + (c1[2] as f32 - c0[2] as f32) * u) as u8;
            return Color32::from_rgb(r, g, b);
        }
    }
    let last = stops[stops.len() - 1].1;
    Color32::from_rgb(last[0], last[1], last[2])
}

pub struct WaterfallBuffer {
    pub width: usize,
    pub height: usize,
    rows_db: VecDeque<Vec<f32>>,
    pixels: Vec<Color32>,
    texture: Option<TextureHandle>,
    dirty: bool,
    lut: [Color32; 256],
    cached_palette: ColorPalette,
}

impl WaterfallBuffer {
    pub fn new(width: usize, height: usize, palette: ColorPalette) -> Self {
        let mut s = Self {
            width,
            height,
            rows_db: VecDeque::with_capacity(height),
            pixels: vec![Color32::BLACK; width * height],
            texture: None,
            dirty: true,
            lut: [Color32::BLACK; 256],
            cached_palette: palette,
        };
        s.rebuild_lut(palette);
        s
    }

    fn rebuild_lut(&mut self, palette: ColorPalette) {
        for i in 0..256 {
            self.lut[i] = palette.map_norm(i as f32 / 255.0);
        }
        self.cached_palette = palette;
        self.dirty = true;
    }

    pub fn clear(&mut self) {
        self.rows_db.clear();
        self.dirty = true;
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn push_spectrum(&mut self, bins_db: &[f32]) {
        if bins_db.is_empty() {
            return;
        }
        let resampled = resample_to_width(bins_db, self.width);
        if self.rows_db.len() >= self.height {
            self.rows_db.pop_back();
        }
        self.rows_db.push_front(resampled);
        self.dirty = true;
    }

    pub fn sample_db_at(&self, norm_x: f32, norm_y: f32) -> Option<f32> {
        let row_idx = ((norm_y.clamp(0.0, 0.9999)) * self.height as f32) as usize;
        let row = self.rows_db.get(row_idx)?;
        let col_idx = ((norm_x.clamp(0.0, 0.9999)) * row.len() as f32) as usize;
        row.get(col_idx).copied()
    }

    pub fn texture(
        &mut self,
        ctx: &Context,
        min_db: f32,
        max_db: f32,
        palette: ColorPalette,
    ) -> &TextureHandle {
        if palette != self.cached_palette {
            self.rebuild_lut(palette);
        }

        if self.dirty || self.texture.is_none() {
            let bg = self.lut[0];
            self.pixels.fill(bg);
            let inv_range = 1.0 / (max_db - min_db).max(1.0);

            for (y, row) in self.rows_db.iter().enumerate() {
                if y >= self.height {
                    break;
                }
                let row_offset = y * self.width;
                for (x, &db) in row.iter().enumerate().take(self.width) {
                    let norm = ((db - min_db) * inv_range).clamp(0.0, 1.0);
                    let idx = (norm * 255.0) as usize;
                    self.pixels[row_offset + x] = self.lut[idx];
                }
            }

            let image = ColorImage::new([self.width, self.height], self.pixels.clone());

            match &mut self.texture {
                Some(tex) => tex.set(image, TextureOptions::LINEAR),
                None => {
                    self.texture =
                        Some(ctx.load_texture("waterfall_tex", image, TextureOptions::LINEAR));
                }
            }
            self.dirty = false;
        }

        self.texture.as_ref().expect("waterfall texture initialized")
    }
}

fn resample_to_width(src: &[f32], target_width: usize) -> Vec<f32> {
    if src.len() == target_width {
        return src.to_vec();
    }
    let mut out = Vec::with_capacity(target_width);
    if src.len() > target_width {
        for x in 0..target_width {
            let s = x * src.len() / target_width;
            let e = ((x + 1) * src.len() / target_width).max(s + 1).min(src.len());
            let mut m = f32::NEG_INFINITY;
            for &v in &src[s..e] {
                if v > m {
                    m = v;
                }
            }
            out.push(m);
        }
    } else if src.len() == 1 {
        out.resize(target_width, src[0]);
    } else {
        let scale = (src.len() - 1) as f32 / (target_width.saturating_sub(1).max(1)) as f32;
        for x in 0..target_width {
            let pos = x as f32 * scale;
            let i0 = (pos.floor() as usize).min(src.len() - 1);
            let i1 = (i0 + 1).min(src.len() - 1);
            let frac = pos - i0 as f32;
            out.push(src[i0] + (src[i1] - src[i0]) * frac);
        }
    }
    out
}
