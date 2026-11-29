use crate::{ROWS, keyboard::Performance, light_preview, mice::Tab, ux};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, StrokeKind, pos2, vec2};

// Widths are in key units. The five rows share a 16-unit grid.
pub(crate) fn units(key: usize) -> f32 {
    match key {
        13 => 2.0,
        15 | 28 => 1.5,
        30 | 57 => 1.75,
        43 | 45 => 2.25,
        60..=62 => 1.25,
        66 => 6.25,
        _ => 1.0,
    }
}

#[derive(Default)]
pub struct KeyStyle {
    pub selected: bool,
    pub performance: Option<Performance>,
    pub pending: bool,
    pub show_actuation: bool,
    pub show_rapid: bool,
    pub measurement: Option<(u16, bool)>,
}

const PHOTO_WIDTH: f32 = 1480.0;
const PHOTO_HEIGHT: f32 = 520.0;

pub fn photo_uv() -> Rect {
    let min = pos2(60.0, 536.0);
    Rect::from_min_max(
        min / 1600.0,
        (min + vec2(PHOTO_WIDTH, PHOTO_HEIGHT)) / 1600.0,
    )
}

pub fn tiles(photo: Rect) -> impl Iterator<Item = (usize, &'static str, Rect)> {
    // The row boundaries account for the slightly deeper front edge in this view.
    let rows = [0.066, 0.233, 0.400, 0.568, 0.748, 0.922];
    let left = photo.left() + 0.021 * photo.width();
    let unit = 0.951 * photo.width() / 16.0;
    ROWS.into_iter().enumerate().flat_map(move |(row, keys)| {
        let mut x = left;
        let y0 = photo.top() + rows[row] * photo.height();
        let y1 = photo.top() + rows[row + 1] * photo.height();
        keys.iter().map(move |&(key, label)| {
            let next = x + units(key) * unit;
            let tile = Rect::from_min_max(pos2(x, y0), pos2(next, y1));
            x = next;
            (key, label, tile)
        })
    })
}

pub fn show(
    ui: &mut egui::Ui,
    photos: &ux::DevicePhotos,
    max_height: f32,
    glow: Option<&light_preview::Glow>,
    styling: impl Fn(usize) -> KeyStyle,
) -> Option<(usize, &'static str)> {
    let aspect = PHOTO_WIDTH / PHOTO_HEIGHT;
    let width = ui.available_width().min(880.0).min(max_height * aspect);
    let (area, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), width / aspect),
        egui::Sense::hover(),
    );
    let case = Rect::from_center_size(area.center(), vec2(width, area.height()));
    let painter = ui.painter();
    let photo = photos.paint(painter, Tab::Keyboard, case, Color32::WHITE)?;
    if let Some(glow) = glow {
        light_preview::paint(painter, photo, glow);
    }

    let mut clicked = None;
    for (key, label, cell) in tiles(photo) {
        let style = styling(key);
        let hit = ui.interact(
            cell,
            ui.id().with(("physical-key", key)),
            egui::Sense::click(),
        );
        hit.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, style.selected, label)
        });
        let tile = cell.shrink(2.0);
        if style.selected || hit.hovered() || hit.has_focus() {
            painter.rect(
                tile,
                4,
                Color32::from_rgba_unmultiplied(65, 193, 175, if style.selected { 34 } else { 17 }),
                Stroke::new(
                    if style.selected { 1.75_f32 } else { 1.0_f32 },
                    ux::accent(),
                ),
                StrokeKind::Inside,
            );
        }
        let small = (tile.height() * 0.29).clamp(8.0, 10.0);
        let mut description = label.to_owned();
        let mm = |value| format!("{:.2}", f32::from(value) / 100.0);
        let ink = painter.with_clip_rect(tile);
        if style.pending {
            ink.circle_filled(
                tile.right_top() + vec2(-7.0, 7.0),
                2.4,
                Color32::from_rgb(238, 177, 103),
            );
            description.push_str(" · rascunho");
        }
        if let Some((value, raw)) = style.measurement {
            let value = if raw { value.to_string() } else { mm(value) };
            ink.text(
                tile.center_bottom() - vec2(0.0, 4.0),
                Align2::CENTER_BOTTOM,
                &value,
                FontId::monospace(small),
                ux::accent(),
            );
            description.push_str(&format!(" · Leitura ao vivo {value}"));
        } else if let Some(data) = style.performance {
            let actuation = mm(data.actuation);
            if style.show_actuation {
                ink.text(
                    tile.right_bottom() - vec2(3.0, 3.0),
                    Align2::RIGHT_BOTTOM,
                    &actuation,
                    FontId::monospace(small),
                    Color32::from_rgb(245, 188, 133),
                );
            }
            description.push_str(&format!(" · Atuação {actuation} mm"));
            if data.rapid {
                let press = mm(data.press);
                let release = mm(data.release);
                if style.show_rapid && tile.width() >= 31.0 {
                    let size = (tile.width() * 0.18).clamp(6.0, 8.0);
                    for (anchor, alignment, value, color) in [
                        (
                            tile.left_bottom() + vec2(3.0, -4.0),
                            Align2::LEFT_BOTTOM,
                            &press,
                            ux::BLUE,
                        ),
                        (
                            tile.right_bottom() - vec2(3.0, 4.0),
                            Align2::RIGHT_BOTTOM,
                            &release,
                            ux::GREEN,
                        ),
                    ] {
                        ink.text(anchor, alignment, value, FontId::monospace(size), color);
                    }
                } else if style.show_rapid {
                    ink.text(
                        tile.center_bottom() - vec2(0.0, 4.0),
                        Align2::CENTER_BOTTOM,
                        "RT",
                        FontId::monospace(7.0),
                        ux::accent(),
                    );
                }
                description.push_str(&format!(
                    " · Rapid Trigger: pressionar {press} mm, soltar {release} mm"
                ));
            }
        }
        if hit
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(description)
            .clicked()
        {
            clicked = Some((key, label));
        }
    }
    clicked
}

#[cfg(test)]
#[test]
fn physical_rows_share_the_same_grid_and_cover_68_distinct_keys() {
    let mut keys = std::collections::BTreeSet::new();
    for row in ROWS {
        assert_eq!(row.iter().map(|&(key, _)| units(key)).sum::<f32>(), 16.0);
        assert!(row.iter().all(|&(key, _)| keys.insert(key)));
    }
    assert_eq!(keys.len(), 68);
}

#[cfg(test)]
#[test]
fn key_regions_match_the_reference_photo() {
    let photo = Rect::from_min_max(pos2(16.875, 150.75), pos2(433.125, 297.0));
    let bounds: Vec<_> = tiles(photo).collect();
    for (position, expected) in [
        (pos2(99.0, 195.0), 17),
        (pos2(413.0, 172.0), 14),
        (pos2(196.0, 274.0), 66),
        (pos2(386.0, 247.0), 58),
    ] {
        let hits: Vec<_> = bounds
            .iter()
            .filter(|(_, _, rect)| rect.contains(position))
            .map(|(key, _, _)| *key)
            .collect();
        assert_eq!(hits, [expected]);
    }
}
