use crate::ux;
use eframe::egui::{self, Color32, Rect, Stroke, StrokeKind, pos2, vec2};

// Each row is independent of the physical MAD68 matrix. These are destination
// HID usages, so the keypad and right-side modifiers keep their own codes.
const MAIN_ROWS: [&[(&str, u16, f32)]; 5] = [
    &[
        ("`", 0x35, 1.0),
        ("1", 0x1e, 1.0),
        ("2", 0x1f, 1.0),
        ("3", 0x20, 1.0),
        ("4", 0x21, 1.0),
        ("5", 0x22, 1.0),
        ("6", 0x23, 1.0),
        ("7", 0x24, 1.0),
        ("8", 0x25, 1.0),
        ("9", 0x26, 1.0),
        ("0", 0x27, 1.0),
        ("-", 0x2d, 1.0),
        ("=", 0x2e, 1.0),
        ("Backspace", 0x2a, 2.0),
    ],
    &[
        ("Tab", 0x2b, 1.5),
        ("Q", 0x14, 1.0),
        ("W", 0x1a, 1.0),
        ("E", 0x08, 1.0),
        ("R", 0x15, 1.0),
        ("T", 0x17, 1.0),
        ("Y", 0x1c, 1.0),
        ("U", 0x18, 1.0),
        ("I", 0x0c, 1.0),
        ("O", 0x12, 1.0),
        ("P", 0x13, 1.0),
        ("[", 0x2f, 1.0),
        ("]", 0x30, 1.0),
        ("\\", 0x31, 1.5),
    ],
    &[
        ("Caps Lock", 0x39, 1.75),
        ("A", 0x04, 1.0),
        ("S", 0x16, 1.0),
        ("D", 0x07, 1.0),
        ("F", 0x09, 1.0),
        ("G", 0x0a, 1.0),
        ("H", 0x0b, 1.0),
        ("J", 0x0d, 1.0),
        ("K", 0x0e, 1.0),
        ("L", 0x0f, 1.0),
        (";", 0x33, 1.0),
        ("'", 0x34, 1.0),
        ("Enter", 0x28, 2.25),
    ],
    &[
        ("Shift", 0xe1, 2.25),
        ("Z", 0x1d, 1.0),
        ("X", 0x1b, 1.0),
        ("C", 0x06, 1.0),
        ("V", 0x19, 1.0),
        ("B", 0x05, 1.0),
        ("N", 0x11, 1.0),
        ("M", 0x10, 1.0),
        (",", 0x36, 1.0),
        (".", 0x37, 1.0),
        ("/", 0x38, 1.0),
        ("Shift", 0xe5, 2.75),
    ],
    &[
        ("Ctrl", 0xe0, 1.25),
        ("Win", 0xe3, 1.25),
        ("Alt", 0xe2, 1.25),
        ("Espaço", 0x2c, 6.25),
        ("Alt", 0xe6, 1.25),
        ("Win", 0xe7, 1.25),
        ("Menu", 0x65, 1.25),
        ("Ctrl", 0xe4, 1.25),
    ],
];

const FUNCTIONS: [&str; 12] = [
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
];
const NAVIGATION: [(&str, u16, f32, f32); 13] = [
    ("PrtSc", 0x46, 0.0, 0.0),
    ("ScrLk", 0x47, 1.0, 0.0),
    ("Pause", 0x48, 2.0, 0.0),
    ("Ins", 0x49, 0.0, 1.2),
    ("Home", 0x4a, 1.0, 1.2),
    ("PgUp", 0x4b, 2.0, 1.2),
    ("Del", 0x4c, 0.0, 2.2),
    ("End", 0x4d, 1.0, 2.2),
    ("PgDn", 0x4e, 2.0, 2.2),
    ("↑", 0x52, 1.0, 4.2),
    ("←", 0x50, 0.0, 5.2),
    ("↓", 0x51, 1.0, 5.2),
    ("→", 0x4f, 2.0, 5.2),
];
const NUMPAD: [(&str, u16, f32, f32); 17] = [
    ("Num", 0x53, 0.0, 0.0),
    ("/", 0x54, 1.0, 0.0),
    ("*", 0x55, 2.0, 0.0),
    ("-", 0x56, 3.0, 0.0),
    ("7", 0x5f, 0.0, 1.0),
    ("8", 0x60, 1.0, 1.0),
    ("9", 0x61, 2.0, 1.0),
    ("+", 0x57, 3.0, 1.0),
    ("4", 0x5c, 0.0, 2.0),
    ("5", 0x5d, 1.0, 2.0),
    ("6", 0x5e, 2.0, 2.0),
    ("1", 0x59, 0.0, 3.0),
    ("2", 0x5a, 1.0, 3.0),
    ("3", 0x5b, 2.0, 3.0),
    ("Enter", 0x58, 3.0, 3.0),
    ("0", 0x62, 0.0, 4.0),
    (".", 0x63, 2.0, 4.0),
];
const SIZE: (f32, f32) = (23.2, 6.2);

fn for_each_key(mut visit: impl FnMut(&'static str, u16, Rect)) {
    let mut key = |label, code, x, y, w, h| {
        visit(label, code, Rect::from_min_size(pos2(x, y), vec2(w, h)));
    };
    key("Esc", 0x29, 0.0, 0.0, 1.0, 1.0);
    for (index, label) in FUNCTIONS.into_iter().enumerate() {
        let x = 2.0 + index as f32 + (index / 4) as f32 * 0.5;
        key(label, 0x3a + index as u16, x, 0.0, 1.0, 1.0);
    }
    for (row, keys) in MAIN_ROWS.into_iter().enumerate() {
        let mut x = 0.0;
        for &(label, code, width) in keys {
            key(label, code, x, 1.2 + row as f32, width, 1.0);
            x += width;
        }
    }
    for (label, code, x, y) in NAVIGATION {
        key(label, code, 15.6 + x, y, 1.0, 1.0);
    }
    for (label, code, x, y) in NUMPAD {
        let width = if code == 0x62 { 2.0 } else { 1.0 };
        let height = if matches!(code, 0x57 | 0x58) {
            2.0
        } else {
            1.0
        };
        key(label, code, 19.2 + x, 1.2 + y, width, height);
    }
}

pub fn show(ui: &mut egui::Ui, selected: &mut u16, max_height: f32) {
    let width = ui
        .available_width()
        .min(1010.0)
        .min(max_height * SIZE.0 / SIZE.1);
    let unit = width / SIZE.0;
    let (area, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), SIZE.1 * unit),
        egui::Sense::hover(),
    );
    let origin = pos2(area.center().x - width / 2.0, area.top());
    for_each_key(|label, code, bounds| {
        let tile = Rect::from_min_max(
            origin + bounds.min.to_vec2() * unit,
            origin + bounds.max.to_vec2() * unit,
        )
        .shrink(1.6);
        let hit = ui.interact(
            tile,
            ui.id().with(("destination", code)),
            egui::Sense::click(),
        );
        let name = crate::parity::key_name(code);
        if hit.clicked() {
            *selected = code;
        }
        let active = *selected == code;
        hit.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, &name)
        });
        let fill = if active {
            ux::selected_fill(ux::accent())
        } else if hit.hovered() {
            Color32::from_gray(51)
        } else {
            Color32::from_gray(32)
        };
        let border = if active || hit.has_focus() {
            ux::accent()
        } else {
            ux::border()
        };
        let painter = ui.painter();
        painter.rect(
            tile,
            5,
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        ux::key_legend(
            &painter.with_clip_rect(tile),
            tile.center(),
            label,
            (unit * 0.29).clamp(9.0, 12.0),
            if active { ux::accent() } else { ux::text() },
        );
        hit.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_keyboard_has_distinct_destinations_and_nonoverlapping_keys() {
        let mut keys = std::collections::BTreeMap::new();
        let board = Rect::from_min_size(egui::Pos2::ZERO, vec2(SIZE.0 + 0.001, SIZE.1 + 0.001));
        for_each_key(|label, code, rect| {
            assert!(board.contains_rect(rect), "{label} outside the board");
            assert!(
                keys.values()
                    .all(|other: &Rect| !other.shrink(0.001).intersects(rect.shrink(0.001))),
                "{label} overlaps another key"
            );
            assert!(
                keys.insert(code, rect).is_none(),
                "{label} repeats usage {code:#x}"
            );
        });
        assert_eq!(keys.len(), 104);
        assert!(keys[&0xe4].center().x > keys[&0xe0].center().x);
        assert!(keys[&0x58].center().x > keys[&0x28].center().x);
        assert_eq!(keys[&0x62].width(), 2.0);
    }

    #[test]
    fn clicking_keypad_enter_selects_its_code_without_using_the_main_enter() {
        let context = egui::Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 420.0));
        let mut point = None;
        for_each_key(|_, code, rect| {
            if code == 0x58 {
                point =
                    Some(egui::Pos2::ZERO + rect.center().to_vec2() * (screen.width() / SIZE.0));
            }
        });
        let point = point.unwrap();
        let mut selected = 0x28;
        for events in [
            vec![],
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let _ = context.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(context, |ui| show(ui, &mut selected, f32::INFINITY));
                },
            );
        }
        assert_eq!(selected, 0x58);
    }
}
