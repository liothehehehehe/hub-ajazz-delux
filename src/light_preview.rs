use crate::{
    ROWS, device_features,
    keyboard::{Keyboard, Lighting},
    keymap,
};
use eframe::egui::{self, Color32, Painter, Rect, Stroke, StrokeKind};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

pub type KeyEdits = [Option<[u8; 3]>; device_features::MATRIX_SIZE];
type Colors = [[u8; 3]; device_features::MATRIX_SIZE];

struct Sample {
    light: Lighting,
    colors: Option<Colors>,
}

#[derive(Default)]
pub struct Preview {
    sample: Option<Sample>,
    job: Option<mpsc::Receiver<Option<Sample>>>,
    next_read: Option<Instant>,
    started: Option<Instant>,
    draft_phase: Option<(u8, u8, Instant)>,
    taps: Vec<(usize, Instant)>,
}

impl Preview {
    pub fn update(&mut self, ctx: &egui::Context, read_palette: bool) {
        if let Some(job) = &self.job {
            match job.try_recv() {
                Ok(sample) => {
                    let custom = sample
                        .as_ref()
                        .is_some_and(|sample| sample.colors.is_some());
                    if let Some(sample) = sample {
                        self.set_sample(sample);
                    }
                    self.next_read = Some(
                        Instant::now() + Duration::from_millis(if custom { 900 } else { 450 }),
                    );
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.job = None,
            }
        }
        if device_features::calibration_in_progress() {
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }
        if let Some(wait) = self
            .next_read
            .and_then(|next| next.checked_duration_since(Instant::now()))
        {
            ctx.request_repaint_after(wait);
            return;
        }

        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        if std::thread::Builder::new()
            .name("mad68-rgb-preview".into())
            .spawn(move || {
                let _ = sender.send(read_sample(read_palette).ok());
                repaint.request_repaint();
            })
            .is_ok()
        {
            self.job = Some(receiver);
        } else {
            self.next_read = Some(Instant::now() + Duration::from_secs(4));
            ctx.request_repaint_after(Duration::from_secs(4));
        }
    }

    fn set_sample(&mut self, mut sample: Sample) {
        if sample.colors.is_none() {
            sample.colors = self.sample.as_ref().and_then(|previous| previous.colors);
        }
        if self.sample.as_ref().is_none_or(|current| {
            (current.light.effect, current.light.speed) != (sample.light.effect, sample.light.speed)
        }) {
            self.started = Some(Instant::now());
            self.taps.clear();
        }
        self.sample = Some(sample);
    }

    pub fn confirmed(&mut self, light: Lighting) {
        let colors = self.sample.as_mut().and_then(|sample| sample.colors.take());
        self.set_sample(Sample { light, colors });
        self.refresh();
    }

    pub fn refresh(&mut self) {
        self.next_read = None;
        // Discard any snapshot begun before a local edit.
        self.job = None;
    }

    pub fn palette_color(&self, key: usize) -> Option<[u8; 3]> {
        Some(balanced(self.sample.as_ref()?.colors?[key], false))
    }

    pub fn record_key(&mut self, key: usize, color: [u8; 3]) {
        if let Some(colors) = self
            .sample
            .as_mut()
            .and_then(|sample| sample.colors.as_mut())
        {
            colors[key] = color;
        }
    }

    pub fn glow(&mut self, ctx: &egui::Context) -> Option<Glow> {
        let sample = self.sample.as_ref()?;
        let light = sample.light;
        if matches!(light.effect, 31 | 39) {
            return self.reactive_glow(ctx, light);
        }
        let elapsed = self
            .started
            .map_or(0.0, |started| started.elapsed().as_secs_f32());
        render(ctx, sample, elapsed)
    }

    pub fn draft_glow(
        &mut self,
        ctx: &egui::Context,
        light: Lighting,
        edits: &KeyEdits,
    ) -> Option<Glow> {
        if self
            .draft_phase
            .is_none_or(|(effect, speed, _)| (effect, speed) != (light.effect, light.speed))
        {
            self.draft_phase = Some((light.effect, light.speed, Instant::now()));
            self.taps.clear();
        }
        if matches!(light.effect, 31 | 39) {
            return self.reactive_glow(ctx, light);
        }
        let colors = (light.effect == 1).then(|| {
            let confirmed = self
                .sample
                .as_ref()
                .and_then(|sample| sample.colors)
                .unwrap_or([[0; 3]; device_features::MATRIX_SIZE]);
            std::array::from_fn(|key| edits[key].unwrap_or(confirmed[key]))
        });
        let sample = Sample { light, colors };
        let elapsed = self
            .draft_phase
            .map_or(0.0, |(_, _, started)| started.elapsed().as_secs_f32());
        render(ctx, &sample, elapsed)
    }

    fn reactive_glow(&mut self, ctx: &egui::Context, light: Lighting) -> Option<Glow> {
        let now = Instant::now();
        let lifetime = Duration::from_millis(900 - 2 * u64::from(light.speed));
        self.taps
            .retain(|&(_, time)| now.duration_since(time) < lifetime);
        ctx.input(|input| {
            if !input.focused {
                return;
            }
            for event in &input.events {
                if let egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat: false,
                    ..
                } = event
                    && let Some(slot) = key_slot(physical_key.unwrap_or(*key))
                {
                    self.taps.retain(|&(previous, _)| previous != slot);
                    self.taps.push((slot, now));
                }
            }
        });
        if self.taps.is_empty() || light.brightness == 0 {
            return None;
        }
        let mut colors = [[0; 3]; device_features::MATRIX_SIZE];
        let base = balanced(light.channels, true);
        for &(key, time) in &self.taps {
            let fade = 1.0 - now.duration_since(time).as_secs_f32() / lifetime.as_secs_f32();
            let rgb = if light.effect == 31 {
                base
            } else {
                rainbow((key as f32 * 0.618).fract())
            };
            colors[key] = rgb.map(|channel| (f32::from(channel) * fade * fade) as u8);
        }
        ctx.request_repaint_after(Duration::from_millis(32));
        Some(Glow {
            colors,
            brightness: brightness(light),
        })
    }
}

fn render(ctx: &egui::Context, sample: &Sample, elapsed: f32) -> Option<Glow> {
    let glow = sample.glow(elapsed)?;
    let Lighting { effect, speed, .. } = sample.light;
    if effect == 30 || (speed > 0 && matches!(effect, 6..=9 | 11 | 13 | 19 | 23 | 26 | 28 | 36)) {
        ctx.request_repaint_after(Duration::from_millis(32));
    }
    Some(glow)
}

fn key_slot(key: egui::Key) -> Option<usize> {
    ROWS.iter()
        .flat_map(|row| row.iter())
        .find_map(|&(slot, label)| {
            let name = match label {
                "Ins" => "Insert",
                "Del" => "Delete",
                "PgUp" => "PageUp",
                "PgDn" => "PageDown",
                "Espaço" => "Space",
                "Cima" => "Up",
                "Baixo" => "Down",
                "Esq." => "Left",
                "Dir." => "Right",
                _ => label,
            };
            (egui::Key::from_name(name) == Some(key)).then_some(slot)
        })
}

fn brightness(light: Lighting) -> f32 {
    (f32::from(light.brightness) / 210.0).clamp(0.0, 1.0).sqrt()
}
fn read_sample(read_palette: bool) -> crate::keyboard::Result<Sample> {
    let keyboard = Keyboard::connect()?;
    let light = keyboard.read_lighting()?;
    let colors = if read_palette || light.effect == 1 {
        Some(keyboard.read_key_colors()?)
    } else {
        None
    };
    Ok(Sample { light, colors })
}

fn balanced(rgb: [u8; 3], _global: bool) -> [u8; 3] {
    rgb
}

impl Sample {
    fn glow(&self, elapsed: f32) -> Option<Glow> {
        let light = self.light;
        if light.brightness == 0 || matches!(light.effect, 0 | 31 | 39) {
            return None;
        }
        let base = balanced(light.channels, true);
        let colors = match light.effect {
            1 => self.colors.as_ref()?.map(|key| balanced(key, false)),
            2 | 3 => [base; device_features::MATRIX_SIZE],
            _ => {
                let mut colors = [[0; 3]; device_features::MATRIX_SIZE];
                let phase = if light.speed == 0 {
                    0.0
                } else {
                    elapsed * (0.12 + 1.52 * f32::from(light.speed) / 255.0)
                };
                for (row, keys) in ROWS.iter().enumerate() {
                    let mut left = 0.0;
                    for &(key, _) in *keys {
                        let width = keymap::units(key);
                        let x = (left + width * 0.5) / 16.0;
                        left += width;
                        let y = (row as f32 + 0.5) / ROWS.len() as f32;
                        colors[key] = effect_color(light.effect, base, x, y, phase, elapsed);
                    }
                }
                colors
            }
        };
        Some(Glow {
            colors,
            brightness: brightness(light),
        })
    }
}

fn rainbow(hue: f32) -> [u8; 3] {
    let [r, g, b, _] =
        Color32::from(egui::ecolor::Hsva::new(hue.rem_euclid(1.0), 0.94, 1.0, 1.0)).to_array();
    [r, g, b]
}

fn effect_color(effect: u8, base: [u8; 3], x: f32, y: f32, phase: f32, elapsed: f32) -> [u8; 3] {
    let angle = ((y - 0.5) * 0.65).atan2(x - 0.5) / std::f32::consts::TAU;
    let radius = (x - 0.5).hypot((y - 0.5) * 0.65);
    let pulse = |position: f32| 0.5 + 0.5 * (position * std::f32::consts::TAU).cos();
    let dim = |color: [u8; 3], power: f32| color.map(|channel| (f32::from(channel) * power) as u8);
    match effect {
        4 => rainbow(y),
        5 => rainbow(x),
        6 => dim(base, 0.04 + 0.96 * pulse(phase - 0.5)),
        7 => dim(base, 0.06 + 0.94 * pulse(x - phase).powi(2)),
        8 => dim(base, 0.06 + 0.94 * pulse(y + x * 0.48 - phase).powi(2)),
        9 => dim(base, pulse(angle - phase).powi(5)),
        11 => dim(base, pulse(2.0 * angle + phase).powi(5)),
        13 => rainbow(phase * 0.4),
        19 => rainbow(angle + radius * 1.75 - phase),
        23 => rainbow(2.0 * angle - radius * 1.4 + phase),
        25 => {
            if ((x * 16.0) as u32 + (y * 5.0) as u32) % 2 == 0 {
                [235, 8, 12]
            } else {
                [10, 208, 41]
            }
        }
        26 => dim(
            rainbow((phase * 0.45).floor() * 0.174),
            0.04 + 0.96 * pulse(phase * 0.45 - 0.5),
        ),
        28 => rainbow(x * 0.67 + y * 0.26 - phase),
        30 => {
            let column = (x * 16.0).floor();
            let head = (elapsed * (0.52 + (column * 0.31).fract() * 0.32)
                + (column * 0.618).fract())
            .fract();
            dim(
                [35, 242, 89],
                (1.0 - (head - y).rem_euclid(1.0) * 2.7)
                    .clamp(0.0, 1.0)
                    .powi(2),
            )
        }
        36 => dim(
            base,
            pulse((x - 0.5).abs().min((y - 0.5).abs()) * 2.1 - phase).powi(4),
        ),
        _ => base,
    }
}
pub struct Glow {
    colors: Colors,
    brightness: f32,
}

pub fn paint(painter: &Painter, photo: Rect, glow: &Glow) {
    let scale = (photo.width() / 580.0).clamp(0.45, 1.25);
    let painter = painter.with_clip_rect(photo);
    for (width, opacity, inset) in [(5.5, 36.0, 1.9), (2.8, 69.0, 1.1), (1.25, 190.0, 0.55)] {
        for (key, _, rect) in keymap::tiles(photo) {
            let [r, g, b] = glow.colors[key];
            let peak = r.max(g).max(b);
            if peak == 0 {
                continue;
            }
            let vivid = |channel| (f32::from(channel) * 255.0 / f32::from(peak)) as u8;
            let intensity = (f32::from(peak) / 255.0).sqrt() * glow.brightness;
            let color = Color32::from_rgba_unmultiplied(
                vivid(r),
                vivid(g),
                vivid(b),
                (opacity * intensity) as u8,
            );
            painter.rect_stroke(
                rect.shrink(inset * scale),
                2.0 * scale,
                Stroke::new(width * scale, color),
                StrokeKind::Middle,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Lighting = Lighting {
        effect: 2,
        speed: 128,
        brightness: 176,
        channels: [255; 3],
    };

    #[test]
    fn restores_the_visible_white_from_its_raw_rgb() {
        let sample = Sample {
            light: WHITE,
            colors: None,
        };
        assert_eq!(sample.glow(0.0).unwrap().colors[17], [255; 3]);
        let off = Sample {
            light: Lighting { effect: 0, ..WHITE },
            colors: None,
        };
        assert!(off.glow(0.0).is_none());
        let cyan = balanced([101, 101, 101], true);
        assert_eq!(cyan, [101; 3]);
    }

    #[test]
    fn breathing_uses_time_and_rainbow_static_does_not() {
        let mut sample = Sample {
            light: Lighting {
                effect: 26,
                ..WHITE
            },
            colors: None,
        };
        let first = sample.glow(0.0).unwrap().colors;
        let later = sample.glow(0.8).unwrap().colors;
        assert_ne!(first[17], later[17]);
        assert_eq!(later[17], later[43]);
        sample.light.effect = 5;
        assert_eq!(
            sample.glow(0.0).unwrap().colors,
            sample.glow(0.8).unwrap().colors
        );
    }

    #[test]
    fn local_key_edits_keep_separate_colors_and_preserve_the_readback() {
        let mut preview = Preview::default();
        let mut colors = [[0; 3]; device_features::MATRIX_SIZE];
        colors[33] = [0, 255, 0];
        let light = Lighting { effect: 1, ..WHITE };
        preview.set_sample(Sample {
            light,
            colors: Some(colors),
        });
        let mut edits = [None; device_features::MATRIX_SIZE];
        edits[17] = Some([255, 0, 0]);
        edits[31] = Some([0, 0, 255]);
        let ctx = egui::Context::default();
        let glow = preview.draft_glow(&ctx, light, &edits).unwrap();
        assert_eq!(glow.colors[17], [255, 0, 0]);
        assert_eq!(glow.colors[31], [0, 0, 255]);
        assert_eq!(glow.colors[33], [0, 255, 0]);
        assert_eq!(preview.glow(&ctx).unwrap().colors[17], [0; 3]);
    }

    #[test]
    #[ignore = "Compara duas leituras do AK680 MAX conectado por USB."]
    fn rgb_batches_match_the_individual_reads() {
        let keyboard = Keyboard::connect().unwrap();
        let batch = keyboard.read_key_colors().unwrap();
        for key in crate::settings::slots() {
            assert_eq!(
                batch[key],
                keyboard.read_key_light(key).unwrap(),
                "key {key}"
            );
        }
    }
}
