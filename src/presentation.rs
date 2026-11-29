use crate::mice::Tab;
use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};

pub fn square_window(window: &impl HasWindowHandle) {
    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::Win32(handle) = handle.as_raw()
    {
        let preference = DWMWCP_DONOTROUND;
        // The caller owns the window and keeps it alive for this call.
        unsafe {
            DwmSetWindowAttribute(
                handle.hwnd.get() as _,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&preference as *const i32).cast(),
                size_of::<i32>() as u32,
            );
        }
    }
}

pub struct Landscapes([Option<Landscape>; 3]);

impl Landscapes {
    pub fn load(ctx: &egui::Context) -> Self {
        Self(
            [
                (
                    "yard",
                    include_bytes!("../assets/zone-background.png").as_slice(),
                ),
                (
                    "laboratory",
                    include_bytes!("../assets/zone-laboratory.png").as_slice(),
                ),
                (
                    "checkpoint",
                    include_bytes!("../assets/zone-checkpoint.png").as_slice(),
                ),
            ]
            .map(|(name, bytes)| Landscape::load(ctx, name, bytes)),
        )
    }

    pub fn get(&self, tab: Tab) -> Option<&Landscape> {
        match tab {
            Tab::Overview | Tab::Settings => self.0[0].as_ref(),
            Tab::Keyboard => self.0[1].as_ref(),
            Tab::Delux => self.0[2].as_ref(),
            Tab::Kysona => None,
        }
    }
}

pub struct Landscape {
    image: egui::TextureHandle,
    blur: egui::TextureHandle,
}

impl Landscape {
    fn load(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<Self> {
        let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .ok()?
            .into_rgba8();
        let reduced = image::imageops::resize(
            &image,
            420,
            (420 * image.height() / image.width()).max(1),
            image::imageops::FilterType::Triangle,
        );
        let blur = image::imageops::blur(&reduced, 5.5);
        let upload = |name: String, image: &image::RgbaImage| {
            ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                ),
                egui::TextureOptions::LINEAR,
            )
        };
        Some(Self {
            image: upload(format!("zone-{name}"), &image),
            blur: upload(format!("zone-{name}-blur"), &blur),
        })
    }

    fn uv(&self, screen: Rect, sample: Rect) -> Rect {
        let size = self.image.size_vec2();
        let scale = (screen.width() / size.x).max(screen.height() / size.y);
        let image = Rect::from_center_size(screen.center(), size * scale);
        let uv = |position: Pos2| {
            let point = (position - image.min) / image.size();
            pos2(point.x, point.y)
        };
        Rect::from_min_max(uv(sample.min), uv(sample.max))
    }

    pub fn paint(&self, painter: &egui::Painter, screen: Rect) {
        painter.image(
            self.image.id(),
            screen,
            self.uv(screen, screen),
            Color32::from_gray(166),
        );
    }

    pub fn card(&self, painter: &egui::Painter, screen: Rect, card: Rect, hovered: bool) {
        let tint = Color32::from_gray(if hovered { 185 } else { 166 });
        painter.add(
            egui::epaint::RectShape::filled(card, 4, tint)
                .with_texture(self.blur.id(), self.uv(screen, card)),
        );
        painter.rect_filled(card, 4, Color32::from_rgba_unmultiplied(10, 13, 10, 37));
    }
}

pub struct Transition {
    started: Instant,
    target: Option<Tab>,
}

impl Transition {
    pub fn to(target: Tab) -> Self {
        Self {
            started: Instant::now(),
            target: Some(target),
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context) -> (Option<Tab>, f32) {
        let progress = (self.started.elapsed().as_secs_f32() / 0.42).min(1.0);
        let target = if progress >= 0.5 {
            self.target.take()
        } else {
            None
        };
        if progress < 1.0 {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        (target, progress)
    }
}

pub fn shade(ctx: &egui::Context, amount: f32, zone: bool) {
    let amount = amount.clamp(0.0, 1.0);
    if amount == 0.0 {
        return;
    }
    let alpha = (255.0 * amount * amount * (3.0 - 2.0 * amount)) as u8;
    let color = if zone {
        Color32::from_rgba_unmultiplied(9, 11, 8, alpha)
    } else {
        Color32::from_black_alpha(alpha)
    };
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("screen-fade"),
    ))
    .rect_filled(ctx.screen_rect(), 0, color);
}

pub struct Splash {
    started: Instant,
    zone: bool,
}

impl Splash {
    pub fn new(zone: bool) -> Self {
        Self {
            started: Instant::now(),
            zone,
        }
    }
}

impl eframe::App for Splash {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let seconds = self.started.elapsed().as_secs_f32();
        let opacity = (seconds / 0.27).min(1.0) * ((0.98 - seconds) / 0.20).clamp(0.0, 1.0);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(8, 9, 7)))
            .show(ctx, |ui| {
                let canvas = ui.max_rect();
                let mid = canvas.center();
                let ink = Color32::from_rgb(234, 227, 202).gamma_multiply(opacity);
                let accent = (if self.zone {
                    Color32::from_rgb(226, 176, 94)
                } else {
                    Color32::from_rgb(119, 217, 205)
                })
                .gamma_multiply(opacity);
                let painter = ui.painter();
                painter.rect_stroke(
                    canvas.shrink(1.0),
                    0,
                    egui::Stroke::new(1.0_f32, accent.gamma_multiply(0.5)),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    mid - vec2(0.0, 9.0),
                    egui::Align2::CENTER_CENTER,
                    "HUB",
                    egui::FontId::proportional(58.0),
                    ink,
                );
                let length = 88.0 * (seconds / 0.75).min(1.0);
                painter.rect_filled(
                    Rect::from_min_size(mid + vec2(-44.0, 39.0), vec2(length, 2.0)),
                    0,
                    accent,
                );
            });
        if seconds >= 0.98 || ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}
