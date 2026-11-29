use crate::{
    ROWS,
    device_features::{
        ADVANCED_SLOTS, DksAction, HoldClick, Pair, PerformanceOptions, SYSTEM_KEYS,
    },
    keyboard::{Keyboard, Result},
    macros::Step,
    travel,
};
use eframe::egui;
use std::{collections::BTreeSet, time::Instant};

fn read_due(ui: &egui::Ui, retry: &mut Option<Instant>) -> bool {
    if let Some(delay) = retry.and_then(|time| time.checked_duration_since(Instant::now())) {
        ui.ctx().request_repaint_after(delay);
        false
    } else {
        true
    }
}

fn schedule_read(ui: &egui::Ui, retry: &mut Option<Instant>) {
    let delay = std::time::Duration::from_secs(5);
    *retry = Some(Instant::now() + delay);
    ui.ctx().request_repaint_after(delay);
}

const LAYERS: [&str; 4] = ["Windows", "Fn do Windows", "Mac", "Fn do Mac"];
const PLUS: &[(u16, &str)] = &[
    (0x00, "Sem ação"),
    (0x01, "Transparente"),
    (0x28, "Enter"),
    (0x29, "Esc"),
    (0x2a, "Apagar"),
    (0x2b, "Tab"),
    (0x2c, "Espaço"),
    (0x2d, "-"),
    (0x2e, "="),
    (0x2f, "["),
    (0x30, "]"),
    (0x31, "\\"),
    (0x32, "#"),
    (0x33, ";"),
    (0x34, "'"),
    (0x35, "`"),
    (0x36, ","),
    (0x37, "."),
    (0x38, "/"),
    (0x39, "Caps Lock"),
    (0x46, "Captura de tela"),
    (0x47, "Scroll Lock"),
    (0x48, "Pausa"),
    (0x49, "Insert"),
    (0x4a, "Home"),
    (0x4b, "Pág. anterior"),
    (0x4c, "Delete"),
    (0x4d, "End"),
    (0x4e, "Pág. seguinte"),
    (0x4f, "Direita"),
    (0x50, "Esquerda"),
    (0x51, "Baixo"),
    (0x52, "Cima"),
    (0x53, "Num Lock"),
    (0x54, "Num /"),
    (0x55, "Num *"),
    (0x56, "Num -"),
    (0x57, "Num +"),
    (0x58, "Num Enter"),
    (0x63, "Num ponto"),
    (0x64, "Tecla ISO"),
    (0x65, "Menu"),
    (0x87, "Tecla ABNT / Ro"),
    (0xe0, "Ctrl esquerdo"),
    (0xe1, "Shift esquerdo"),
    (0xe2, "Alt esquerdo"),
    (0xe3, "Win esquerdo"),
    (0xe4, "Ctrl direito"),
    (0xe5, "Shift direito"),
    (0xe6, "Alt direito"),
    (0xe7, "Win direito"),
];

fn digits() -> impl Iterator<Item = (u16, String)> {
    (0..10).map(|i| (0x1e + i, ((i + 1) % 10).to_string()))
}

pub fn key_name(value: u16) -> String {
    let known = PLUS
        .iter()
        .chain(SYSTEM_KEYS)
        .find(|(code, _)| *code == value);
    if let Some((_, name)) = known {
        return (*name).into();
    }
    match value {
        4..=29 => char::from(b'A' + (value - 4) as u8).to_string(),
        0x1e..=0x27 => ((value - 0x1e + 1) % 10).to_string(),
        0x3a..=0x45 => format!("F{}", value - 0x39),
        0x59..=0x62 => format!("Num {}", (value - 0x58) % 10),
        0x68..=0x73 => format!("F{}", value - 0x68 + 13),
        0x7700..=0x770f => format!("Macro M{}", value - 0x7700 + 1),
        0x7e05..=0x7e18 => format!("DKS {}", value - 0x7e05 + 1),
        0x5700..=0x5713 => format!("Toque / segurar {}", value - 0x5700 + 1),
        0x5714..=0x5727 => format!("Alternância {}", value - 0x5714 + 1),
        _ => format!("Código {value:04X}"),
    }
}

fn code_picker(ui: &mut egui::Ui, id: &str, label: &str, value: &mut u16) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id)
            .selected_text(key_name(*value))
            .height(340.0)
            .show_ui(ui, |ui| {
                for (label, range) in [
                    ("Letras", 4..=29),
                    ("Funções", 0x3a..=0x45),
                    ("Funções F13–F24", 0x68..=0x73),
                    ("Teclado numérico", 0x59..=0x62),
                    ("Macros", 0x7700..=0x770f),
                    ("Toque / segurar", 0x5700..=0x5713),
                    ("Alternância", 0x5714..=0x5727),
                    ("DKS", 0x7e05..=0x7e18),
                ] {
                    ui.collapsing(label, |ui| {
                        for code in range {
                            ui.selectable_value(value, code, key_name(code));
                        }
                    });
                }
                ui.collapsing("Números", |ui| {
                    for (code, name) in digits() {
                        ui.selectable_value(value, code, name);
                    }
                });
                ui.collapsing("Teclado e modificadores", |ui| {
                    for &(code, name) in PLUS {
                        ui.selectable_value(value, code, name);
                    }
                });
                ui.collapsing("Sistema, mídia e iluminação", |ui| {
                    for &(code, name) in SYSTEM_KEYS {
                        ui.selectable_value(value, code, name);
                    }
                });
            });
        ui.add(
            egui::DragValue::new(value)
                .hexadecimal(4, false, true)
                .prefix("0x"),
        )
        .on_hover_text("Código da tecla em hexadecimal");
    });
}

fn physical_picker(ui: &mut egui::Ui, id: &str, label: &str, key: &mut usize) {
    let keys = ROWS.iter().flat_map(|row| row.iter());
    let name = keys
        .clone()
        .find(|(index, _)| *index == *key)
        .map_or("Selecione", |(_, name)| name);
    egui::ComboBox::from_id_salt(id)
        .selected_text(name)
        .height(320.0)
        .show_ui(ui, |ui| {
            for &(index, label) in keys {
                ui.selectable_value(key, index, label);
            }
        })
        .response
        .on_hover_text(label);
}

fn layer_picker(ui: &mut egui::Ui, id: &str, layer: &mut u8) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(LAYERS.get(*layer as usize).copied().unwrap_or("Selecione"))
        .show_ui(ui, |ui| {
            for (index, label) in LAYERS.iter().enumerate() {
                changed |= ui.selectable_value(layer, index as u8, *label).changed();
            }
        });
    changed
}

fn physical_code(key: egui::Key) -> Option<u16> {
    use egui::Key::*;
    let code = match key {
        Escape => 0x29,
        Enter => 0x28,
        Backspace => 0x2a,
        Tab => 0x2b,
        Space => 0x2c,
        ArrowRight => 0x4f,
        ArrowLeft => 0x50,
        ArrowDown => 0x51,
        ArrowUp => 0x52,
        Insert => 0x49,
        Home => 0x4a,
        PageUp => 0x4b,
        Delete => 0x4c,
        End => 0x4d,
        PageDown => 0x4e,
        Minus => 0x2d,
        Equals => 0x2e,
        OpenBracket => 0x2f,
        CloseBracket => 0x30,
        Backslash => 0x31,
        Semicolon => 0x33,
        Quote => 0x34,
        Backtick => 0x35,
        Comma => 0x36,
        Period => 0x37,
        Slash => 0x38,
        _ => {
            let name = format!("{key:?}");
            return match name.as_bytes() {
                [letter @ b'A'..=b'Z'] => Some(u16::from(*letter - b'A') + 4),
                [b'N', b'u', b'm', number @ b'0'..=b'9'] => {
                    Some(0x1e + u16::from((*number - b'0' + 9) % 10))
                }
                [b'F', ..] => match name[1..].parse::<u16>().ok()? {
                    n @ 1..=12 => Some(0x39 + n),
                    n @ 13..=24 => Some(0x68 + n - 13),
                    _ => None,
                },
                _ => None,
            };
        }
    };
    Some(code)
}

#[derive(Default)]
struct Recorder {
    last: Option<Instant>,
    held: BTreeSet<u16>,
}

impl Recorder {
    fn record(&mut self, ui: &egui::Ui, steps: &mut Vec<Step>) {
        if self.last.is_none() {
            return;
        }
        let events = ui.input(|input| input.events.clone());
        for event in events {
            if let egui::Event::Key {
                key,
                physical_key,
                pressed,
                repeat: false,
                modifiers,
                ..
            } = event
            {
                for (flag, code) in [
                    (modifiers.ctrl, 0xe0),
                    (modifiers.shift, 0xe1),
                    (modifiers.alt, 0xe2),
                    (modifiers.mac_cmd, 0xe3),
                ] {
                    self.key(steps, code, flag);
                }
                if let Some(code) = physical_code(physical_key.unwrap_or(key)) {
                    self.key(steps, code, pressed);
                }
            }
        }
    }

    fn key(&mut self, steps: &mut Vec<Step>, code: u16, pressed: bool) {
        if if pressed {
            self.held.insert(code)
        } else {
            self.held.remove(&code)
        } {
            let now = Instant::now();
            let delay = self.last.replace(now).map_or(0, |last| {
                now.duration_since(last).as_millis().min(65_024) as u16
            });
            if delay > 1 {
                steps.push(Step::Wait(delay));
            }
            steps.push(if pressed {
                Step::Down(code)
            } else {
                Step::Up(code)
            });
        }
    }

    fn stop(&mut self, steps: &mut Vec<Step>) {
        self.last = None;
        steps.extend(std::mem::take(&mut self.held).into_iter().map(Step::Up));
    }
}

#[derive(PartialEq, Eq, Clone, Copy, Default)]
pub enum Page {
    #[default]
    Remap,
    Advanced,
    Macros,
    Device,
}

#[derive(PartialEq, Eq, Clone, Copy, Default)]
enum Advanced {
    #[default]
    Pair,
    Dks,
    Hold,
    Toggle,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum RemapCategory {
    #[default]
    Keys,
    System,
    Macros,
    Lighting,
    Special,
}

pub struct Panel {
    layer: u8,
    key: usize,
    keycode: Option<u16>,
    remap_origin: Option<(u8, usize)>,
    remap_retry: Option<Instant>,
    remap_category: RemapCategory,
    advanced: Advanced,
    advanced_origin: Option<(Advanced, u8)>,
    advanced_retry: Option<Instant>,
    slot: u8,
    pair: Option<Pair>,
    pair_second: bool,
    dks: Option<[DksAction; 4]>,
    hold: Option<HoldClick>,
    macros: Option<Vec<Vec<Step>>>,
    macro_retry: Option<Instant>,
    macro_slot: usize,
    macro_key: u16,
    macro_ms: u16,
    macro_text: String,
    recorder: Recorder,
    options: Option<PerformanceOptions>,
    options_retry: Option<Instant>,
    confirm: String,
    firmware_path: String,
    catalogue: Option<std::sync::mpsc::Receiver<std::result::Result<Vec<String>, String>>>,
    calibrating: bool,
    monitor: bool,
    show_adc: bool,
    next_sample: Instant,
    analog: Option<[u16; 75]>,
    peak: [u16; 75],
    message: String,
    error: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            layer: 0,
            key: 17,
            keycode: None,
            remap_origin: None,
            remap_retry: None,
            remap_category: RemapCategory::Keys,
            advanced: Advanced::default(),
            advanced_origin: None,
            advanced_retry: None,
            slot: 0,
            pair: None,
            pair_second: false,
            dks: None,
            hold: None,
            macros: None,
            macro_retry: None,
            macro_slot: 0,
            macro_key: 4,
            macro_ms: 100,
            macro_text: String::new(),
            recorder: Recorder::default(),
            options: None,
            options_retry: None,
            confirm: String::new(),
            firmware_path: String::new(),
            catalogue: None,
            calibrating: false,
            monitor: false,
            show_adc: false,
            next_sample: Instant::now(),
            analog: None,
            peak: [0; 75],
            message: String::new(),
            error: false,
        }
    }
}

impl Panel {
    fn outcome<T>(&mut self, result: Result<T>, success: &str) -> Option<T> {
        self.error = result.is_err();
        match result {
            Ok(value) => {
                self.message = success.into();
                Some(value)
            }
            Err(error) => {
                self.message = error.to_string();
                None
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.calibrating || self.recorder.last.is_some()
    }

    pub fn message(&self, ui: &mut egui::Ui) {
        if !self.message.is_empty() {
            ui.colored_label(
                if self.error {
                    egui::Color32::LIGHT_RED
                } else {
                    crate::ux::muted()
                },
                &self.message,
            );
        }
    }

    pub fn measurement(&self, key: usize) -> Option<(u16, bool)> {
        (self.monitor || self.calibrating || self.show_adc).then_some(())?;
        let raw = self.show_adc && !self.calibrating;
        self.analog.map(|values| (values[key], raw))
    }

    pub fn map_selected(&self, page: Page, key: usize) -> bool {
        if page == Page::Advanced
            && self.advanced == Advanced::Pair
            && let Some(pair) = self.pair.filter(|pair| pair.mode != 0)
        {
            return key == pair.first || key == pair.second;
        }
        self.key == key
    }

    pub fn select_physical(&mut self, page: Page, key: usize) {
        self.key = key;
        if page == Page::Advanced
            && self.advanced == Advanced::Pair
            && let Some(pair) = self.pair.as_mut().filter(|pair| pair.mode != 0)
        {
            if self.pair_second {
                pair.second = key;
            } else {
                pair.first = key;
            }
        }
    }

    pub fn refresh_remap(&mut self) {
        self.remap_origin = None;
        self.remap_retry = None;
        self.keycode = None;
    }

    pub fn invalidate_reads(&mut self) {
        self.refresh_remap();
        self.advanced_origin = None;
        self.advanced_retry = None;
        self.pair = None;
        self.dks = None;
        self.hold = None;
        if self.recorder.last.is_none() {
            self.macros = None;
            self.macro_retry = None;
        }
        self.options = None;
        self.options_retry = None;
    }

    pub fn show(&mut self, page: Page, ui: &mut egui::Ui, present: bool) {
        if !present && !self.busy() {
            ui.colored_label(
                crate::ux::muted(),
                "Conecte o MAD68 para carregar os ajustes.",
            );
            return;
        }
        match page {
            Page::Remap => return,
            Page::Advanced => self.advanced(ui),
            Page::Macros => self.macro_panel(ui),
            Page::Device => self.device(ui),
        }
        self.message(ui);
    }

    pub fn remap(&mut self, ui: &mut egui::Ui, target_height: f32, present: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Camada");
            for (layer, label) in LAYERS.into_iter().enumerate() {
                if crate::ux::section_button(
                    ui,
                    label,
                    self.layer == layer as u8,
                    crate::ux::accent(),
                ) {
                    self.layer = layer as u8;
                }
            }
            ui.separator();
            ui.label("Origem");
            physical_picker(ui, "remap-position", "Escolher tecla física", &mut self.key);
            if present
                && (self.remap_origin != Some((self.layer, self.key))
                    || self.keycode.is_none() && read_due(ui, &mut self.remap_retry))
            {
                self.remap_origin = Some((self.layer, self.key));
                let result =
                    Keyboard::connect().and_then(|board| board.read_keycode(self.layer, self.key));
                self.keycode = self.outcome(result, "");
                if self.keycode.is_none() {
                    schedule_read(ui, &mut self.remap_retry);
                }
            }
        });
        let mut code = self.keycode.unwrap_or(u16::MAX);
        let width = ui.available_width();
        crate::ux::panel_frame()
            .fill(crate::ux::sidebar())
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.set_width(width - 14.0);
                use RemapCategory::*;
                ui.horizontal_wrapped(|ui| {
                    for (category, label) in [
                        (Keys, "Teclado"),
                        (System, "Sistema e mídia"),
                        (Macros, "Macros"),
                        (Lighting, "Iluminação"),
                        (Special, "Especiais"),
                    ] {
                        if crate::ux::section_button(
                            ui,
                            label,
                            self.remap_category == category,
                            crate::ux::accent(),
                        ) {
                            self.remap_category = category;
                        }
                    }
                });
                ui.separator();
                ui.add_enabled_ui(self.keycode.is_some(), |ui| {
                    if self.remap_category == Keys {
                        crate::remap_keyboard::show(ui, &mut code, target_height);
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            let mut option = |value, label| {
                                ui.selectable_value(&mut code, value, label);
                            };
                            match self.remap_category {
                                Keys => (),
                                System | Lighting => {
                                    for &(value, label) in SYSTEM_KEYS {
                                        if (value >= 0x7800) == (self.remap_category == Lighting) {
                                            option(value, label.into());
                                        }
                                    }
                                }
                                Macros => {
                                    for value in 0x7700..=0x770f {
                                        option(value, key_name(value));
                                    }
                                }
                                Special => {
                                    for value in
                                        [0, 1, 0x32, 0x64, 0x87].into_iter().chain(0x68..=0x73)
                                    {
                                        option(value, key_name(value));
                                    }
                                }
                            }
                        });
                    }
                });
            });
        if self.keycode.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(crate::ux::accent(), format!("Destino · {}", key_name(code)));
                ui.menu_button("Código", |ui| {
                    code_picker(ui, "remap-code", "Ação", &mut code);
                });
                if ui.button("Salvar associação no teclado").clicked() {
                    let result = Keyboard::connect()
                        .and_then(|board| board.remap(self.layer, self.key, code));
                    self.outcome(result, "Associação confirmada pelo teclado.");
                }
                if !self.message.is_empty() {
                    ui.colored_label(
                        if self.error {
                            egui::Color32::LIGHT_RED
                        } else {
                            crate::ux::muted()
                        },
                        &self.message,
                    );
                }
            });
            self.keycode = Some(code);
        } else if !present {
            ui.colored_label(crate::ux::muted(), "Conecte o MAD68 para remapear.");
        } else if self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, &self.message);
        }
    }

    fn advanced(&mut self, ui: &mut egui::Ui) {
        crate::ux::section_title(ui, "Teclas avançadas");
        ui.horizontal_wrapped(|ui| {
            for (mode, name) in [
                (Advanced::Pair, "RS / SOCD"),
                (Advanced::Dks, "DKS"),
                (Advanced::Hold, "Toque / segurar"),
                (Advanced::Toggle, "Alternância"),
            ] {
                ui.selectable_value(&mut self.advanced, mode, name);
            }
            ui.add(
                egui::DragValue::new(&mut self.slot)
                    .range(0..=ADVANCED_SLOTS - 1)
                    .custom_formatter(|value, _| format!("Slot {}", value as u8 + 1))
                    .custom_parser(|text| {
                        text.trim_start_matches("Slot ")
                            .parse::<u8>()
                            .ok()
                            .map(|value| f64::from(value.saturating_sub(1)))
                    }),
            );
        });
        let missing = match self.advanced {
            Advanced::Pair => self.pair.is_none(),
            Advanced::Dks => self.dks.is_none(),
            Advanced::Hold | Advanced::Toggle => self.hold.is_none(),
        };
        if self.advanced_origin != Some((self.advanced, self.slot))
            || missing && read_due(ui, &mut self.advanced_retry)
        {
            self.advanced_origin = Some((self.advanced, self.slot));
            let slot = self.slot;
            match self.advanced {
                Advanced::Pair => {
                    let result = Keyboard::connect().and_then(|board| board.read_pair(slot));
                    self.pair = self.outcome(result, "Associação lida.");
                }
                Advanced::Dks => {
                    let result = Keyboard::connect().and_then(|board| board.read_dks(slot));
                    self.dks = self.outcome(result, "Ações DKS lidas.");
                }
                Advanced::Hold | Advanced::Toggle => {
                    let address = slot
                        + if self.advanced == Advanced::Toggle {
                            20
                        } else {
                            0
                        };
                    let result =
                        Keyboard::connect().and_then(|board| board.read_hold_click(address));
                    self.hold = self.outcome(result, "Ação lida do teclado.");
                }
            }
            if self.error {
                schedule_read(ui, &mut self.advanced_retry);
            }
        }
        match self.advanced {
            Advanced::Pair => self.pair_editor(ui),
            Advanced::Dks => self.dks_editor(ui),
            Advanced::Hold | Advanced::Toggle => self.hold_editor(ui),
        }
    }

    fn pair_editor(&mut self, ui: &mut egui::Ui) {
        let Some(mut value) = self.pair else { return };
        let modes = [
            "Desativado",
            "Rappy Snappy",
            "SOCD · última tecla",
            "SOCD · primeira tecla",
            "SOCD · segunda tecla",
            "SOCD · neutro",
            "OKS",
        ];
        egui::ComboBox::from_label("Modo")
            .selected_text(modes[value.mode as usize])
            .show_ui(ui, |ui| {
                for (index, name) in modes.into_iter().enumerate() {
                    ui.selectable_value(&mut value.mode, index as u8, name);
                }
            });
        ui.add_enabled_ui(value.mode != 0, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Selecionar no mapa");
                ui.selectable_value(&mut self.pair_second, false, "Tecla 1");
                ui.selectable_value(&mut self.pair_second, true, "Tecla 2");
            });
            ui.horizontal(|ui| {
                ui.label("Camada");
                layer_picker(ui, "pair-layer", &mut value.layer);
                ui.label("Tecla 1");
                physical_picker(ui, "pair-first", "Primeira tecla", &mut value.first);
                ui.label("Tecla 2");
                physical_picker(ui, "pair-second", "Segunda tecla", &mut value.second);
            });
            if value.mode == 1 {
                travel(
                    ui,
                    "Diferença mínima de percurso",
                    &mut value.threshold,
                    0..=350,
                );
            }
        });
        if value.mode == 1 {
            let mut rapid = value.rapid != 0;
            if ui.checkbox(&mut rapid, "Disparo rápido no par").changed() {
                value.rapid = u8::from(rapid);
            }
            let mut global = value.global_actuation != 0;
            if ui.checkbox(&mut global, "Usar atuação global").changed() {
                value.global_actuation = u8::from(global);
            }
        }
        self.pair = Some(value);
        if ui.button("Salvar associação avançada").clicked() {
            let result = Keyboard::connect().and_then(|board| board.write_pair(self.slot, value));
            if let Some(actual) = self.outcome(result, "Associação avançada confirmada.") {
                self.pair = Some(actual);
            }
        }
    }

    fn dks_editor(&mut self, ui: &mut egui::Ui) {
        let Some(mut actions) = self.dks else { return };
        for (i, action) in actions.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                code_picker(ui, "dks-code", &format!("Ação {}", i + 1), &mut action.key);
                ui.horizontal(|ui| {
                    ui.label("Eventos de percurso");
                    for bit in 0..10 {
                        let mut on = action.events & (1 << bit) != 0;
                        if ui.checkbox(&mut on, (bit + 1).to_string()).changed() {
                            action.events ^= 1 << bit;
                        }
                    }
                });
            });
        }
        self.dks = Some(actions);
        ui.horizontal(|ui| {
            layer_picker(ui, "dks-layer", &mut self.layer);
            physical_picker(
                ui,
                "dks-position",
                "Tecla física para associar",
                &mut self.key,
            );
        });
        if ui.button("Salvar DKS e associar à tecla").clicked() {
            let result = Keyboard::connect()
                .and_then(|board| board.bind_dks(self.slot, self.key, self.layer, actions));
            self.outcome(result, "Ações DKS confirmadas.");
        }
    }

    fn hold_editor(&mut self, ui: &mut egui::Ui) {
        let Some(mut action) = self.hold else { return };
        let toggle = self.advanced == Advanced::Toggle;
        let address = self.slot + if toggle { 20 } else { 0 };
        code_picker(
            ui,
            "tap-code",
            if toggle {
                "Tecla alternada"
            } else {
                "Ao tocar"
            },
            &mut action.tap,
        );
        if !toggle {
            code_picker(ui, "hold-code", "Ao segurar", &mut action.hold);
            ui.add(
                egui::DragValue::new(&mut action.delay)
                    .range(0..=2000)
                    .suffix(" ms"),
            )
            .on_hover_text("Tempo para reconhecer que a tecla foi segurada");
        }
        if toggle {
            action.hold = 0;
            action.delay = 200;
        }
        self.hold = Some(action);
        ui.horizontal(|ui| {
            layer_picker(ui, "hold-layer", &mut self.layer);
            physical_picker(
                ui,
                "hold-position",
                "Tecla física para associar",
                &mut self.key,
            );
            if ui.button("Salvar ação e associar à tecla").clicked() {
                let result = Keyboard::connect()
                    .and_then(|board| board.bind_hold_click(address, self.key, self.layer, action));
                self.outcome(result, "Ação e associação confirmadas.");
            }
        });
    }

    fn macro_panel(&mut self, ui: &mut egui::Ui) {
        if self.macros.is_none()
            && self.recorder.last.is_none()
            && read_due(ui, &mut self.macro_retry)
        {
            let result = Keyboard::connect().and_then(|board| board.read_macros());
            self.macros = self.outcome(result, "");
            self.macro_slot = 0;
            if self.macros.is_none() {
                schedule_read(ui, &mut self.macro_retry);
            }
        }
        let Some(macros) = &mut self.macros else {
            ui.colored_label(crate::ux::muted(), "Aguardando a leitura dos slots M1–M16…");
            return;
        };
        let mut saved = None;
        ui.columns(3, |columns| {
            let [slots, sequence, editor] = columns else {
                unreachable!("three macro columns")
            };
            let slot_count = macros.len();
            crate::ux::panel_frame().show(slots, |ui| {
                ui.set_width(ui.available_width());
                crate::ux::section_title(ui, "Slots de macro");
                ui.add_enabled_ui(self.recorder.last.is_none(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for i in 0..slot_count {
                            let title = format!("M{}", i + 1);
                            if ui.selectable_label(self.macro_slot == i, title).clicked() {
                                self.macro_slot = i;
                            }
                        }
                    });
                });
            });
            let steps = &mut macros[self.macro_slot];
            crate::ux::panel_frame().show(editor, |ui| {
                ui.set_width(ui.available_width());
                crate::ux::section_title(ui, "Gravação e ajustes");
                ui.horizontal_wrapped(|ui| {
                    if self.recorder.last.is_some() {
                        if ui.button("Parar gravação").clicked() {
                            self.recorder.stop(steps);
                        }
                    } else if ui.button("Gravar teclas nesta janela").clicked() {
                        self.recorder.last = Some(Instant::now());
                        ui.memory_mut(|mem| {
                            if let Some(id) = mem.focused() {
                                mem.surrender_focus(id);
                            }
                        });
                    }
                });
                self.recorder.record(ui, steps);
                ui.add_enabled_ui(self.recorder.last.is_none(), |ui| {
                    code_picker(ui, "macro-code", "Tecla", &mut self.macro_key);
                    ui.horizontal_wrapped(|ui| {
                        for (label, step) in [
                            ("Adicionar toque", Step::Tap(self.macro_key)),
                            ("Adicionar pressão", Step::Down(self.macro_key)),
                            ("Adicionar soltura", Step::Up(self.macro_key)),
                        ] {
                            if ui.button(label).clicked() {
                                steps.push(step);
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut self.macro_ms)
                                .range(0..=65024)
                                .suffix(" ms"),
                        );
                        if ui.button("Adicionar pausa").clicked() {
                            steps.push(Step::Wait(self.macro_ms));
                        }
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.macro_text)
                            .hint_text("Texto da macro"),
                    );
                    if ui.button("Adicionar texto").clicked() && !self.macro_text.is_empty() {
                        steps.push(Step::Text(std::mem::take(&mut self.macro_text)));
                    }
                    ui.separator();
                    if ui.button("Salvar macro no teclado").clicked() {
                        saved = Some(
                            Keyboard::connect()
                                .and_then(|board| board.save_macro(self.macro_slot, steps)),
                        );
                    }
                });
            });
            crate::ux::panel_frame().show(sequence, |ui| {
                ui.set_width(ui.available_width());
                crate::ux::section_title(ui, &format!("Sequência · M{}", self.macro_slot + 1));
                if steps.is_empty() {
                    ui.colored_label(crate::ux::muted(), "Nenhuma ação neste slot.");
                }
                ui.add_enabled_ui(self.recorder.last.is_none(), |ui| {
                    let mut remove = None;
                    let mut swap = None;
                    let length = steps.len();
                    for (index, step) in steps.iter().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.label(step.label());
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(index > 0, egui::Button::new("Subir"))
                                    .clicked()
                                {
                                    swap = Some((index, index - 1));
                                }
                                if ui
                                    .add_enabled(index + 1 < length, egui::Button::new("Descer"))
                                    .clicked()
                                {
                                    swap = Some((index, index + 1));
                                }
                                if ui.button("Remover").clicked() {
                                    remove = Some(index);
                                }
                            });
                        });
                    }
                    if let Some(index) = remove {
                        steps.remove(index);
                    }
                    if let Some((a, b)) = swap {
                        steps.swap(a, b);
                    }
                    if ui
                        .add_enabled(!steps.is_empty(), egui::Button::new("Limpar edição"))
                        .clicked()
                    {
                        steps.clear();
                    }
                });
            });
        });
        if let Some(result) = saved {
            self.outcome(result, "Macro confirmada. Associe M1–M16 na tela Remapear.");
        }
    }

    pub fn performance_options(&mut self, ui: &mut egui::Ui) {
        crate::ux::section_title(ui, "Opções de desempenho");
        ui.add_enabled_ui(!self.calibrating, |ui| {
            if !self.calibrating && self.options.is_none() && read_due(ui, &mut self.options_retry)
            {
                self.options = self.outcome(
                    Keyboard::connect().and_then(|board| board.read_options()),
                    "",
                );
                if self.options.is_none() {
                    schedule_read(ui, &mut self.options_retry);
                }
            }
            if let Some(mut options) = self.options {
                ui.columns(2, |panels| {
                    crate::ux::panel_frame().fill(crate::ux::sidebar()).show(
                        &mut panels[0],
                        |ui| {
                            ui.set_width(ui.available_width());
                            ui.strong("Zonas mortas");
                            travel(
                                ui,
                                "Zona morta ao pressionar",
                                &mut options.dead_zone[0],
                                0..=50,
                            );
                            travel(
                                ui,
                                "Zona morta ao soltar",
                                &mut options.dead_zone[1],
                                0..=50,
                            );
                            if ui.button("Aplicar zonas mortas").clicked() {
                                let result = Keyboard::connect()
                                    .and_then(|board| board.set_dead_zones(options.dead_zone));
                                self.outcome(result, "Zonas mortas confirmadas.");
                            }
                        },
                    );
                    crate::ux::panel_frame().fill(crate::ux::sidebar()).show(
                        &mut panels[1],
                        |ui| {
                            ui.set_width(ui.available_width());
                            ui.strong("Comportamento do teclado");
                            for (label, flag) in
                                ["Inverter WASD e setas", "Camada Mac", "Bloquear Windows"]
                                    .into_iter()
                                    .zip(options.flags[1..4].iter_mut())
                            {
                                let mut enabled = *flag != 0;
                                if ui.checkbox(&mut enabled, label).changed() {
                                    *flag = u8::from(enabled);
                                }
                            }
                            let mut limit_six = options.flags[4] == 0;
                            if ui
                                .checkbox(&mut limit_six, "Limitar a 6 teclas simultâneas")
                                .changed()
                            {
                                options.flags[4] = u8::from(!limit_six);
                            }
                            let mut bottom = options.bottom_optimize != 0;
                            if ui
                                .checkbox(
                                    &mut bottom,
                                    "Prevenir disparos acidentais no fim de curso",
                                )
                                .changed()
                            {
                                options.bottom_optimize = u8::from(bottom);
                            }
                            if ui.button("Aplicar opções").clicked() {
                                let result = Keyboard::connect()
                                    .and_then(|board| board.set_performance_flags(options));
                                self.outcome(result, "Opções confirmadas.");
                            }
                        },
                    );
                });
                self.options = Some(options);
            }
        });
    }

    pub fn calibration(&mut self, ui: &mut egui::Ui) {
        crate::ux::section_title(ui, "Calibração e teste de percurso");
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.monitor, "Mostrar percurso ao vivo");
            ui.checkbox(&mut self.show_adc, "Mostrar leitura bruta dos sensores");
        });
        if self.monitor || self.calibrating || self.show_adc {
            if Instant::now() >= self.next_sample {
                self.next_sample = Instant::now() + std::time::Duration::from_millis(90);
                let use_adc = self.show_adc && !self.calibrating;
                match Keyboard::connect().and_then(|board| {
                    if use_adc {
                        board.analog_adc()
                    } else {
                        board.analog_travel()
                    }
                }) {
                    Ok(values) => {
                        self.analog = Some(values);
                        for (peak, value) in self.peak.iter_mut().zip(values) {
                            *peak = (*peak).max(value);
                        }
                    }
                    Err(error) => {
                        self.message = error.to_string();
                        self.error = true;
                        self.monitor = false;
                        self.show_adc = false;
                    }
                }
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(90));
        }
        if self.calibrating {
            let pressed = crate::settings::slots()
                .into_iter()
                .filter(|&key| self.peak[key] >= 100)
                .count();
            ui.label(format!("Pressione cada tecla até o fim e segure por um segundo. Percurso detectado em {pressed}/68 teclas."));
            if ui.button("Concluir calibração").clicked() {
                let result = Keyboard::connect().and_then(|board| board.calibrating(false));
                if self
                    .outcome(result, "Calibração concluída pelo teclado.")
                    .is_some()
                {
                    self.calibrating = false;
                }
            }
        } else {
            ui.horizontal(|ui| {
                ui.label("Digite CALIBRAR para começar");
                ui.text_edit_singleline(&mut self.confirm);
                if ui
                    .add_enabled(
                        self.confirm == "CALIBRAR",
                        egui::Button::new("Iniciar calibração"),
                    )
                    .clicked()
                {
                    let result = Keyboard::connect().and_then(|board| board.calibrating(true));
                    if self.outcome(result, "Calibração iniciada.").is_some() {
                        self.peak = [0; 75];
                        self.calibrating = true;
                        self.confirm.clear();
                    }
                }
            });
        }
    }

    fn device(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(!self.calibrating, |ui| {
            ui.heading("Recuperação e firmware");
            ui.horizontal(|ui| {
                ui.label("Confirmação");
                ui.text_edit_singleline(&mut self.confirm);
            });
            if ui
                .add_enabled(
                    self.confirm == "TECLAS",
                    egui::Button::new("Restaurar associações de fábrica"),
                )
                .clicked()
            {
                let result = Keyboard::connect().and_then(|board| board.restore_keymap());
                self.outcome(result, "Restauração de teclas enviada ao dispositivo.");
                self.confirm.clear();
            }
            if ui
                .add_enabled(
                    self.confirm == "FÁBRICA",
                    egui::Button::new("Restaurar teclado de fábrica"),
                )
                .clicked()
            {
                let result = Keyboard::connect().and_then(|board| board.factory_reset());
                self.outcome(result, "Restauração de fábrica enviada ao dispositivo.");
                self.confirm.clear();
            }
            ui.label(
                "Digite TECLAS para restaurar só as associações ou FÁBRICA para o teclado inteiro.",
            );
            if ui.button("Identificar firmware e protocolo USB").clicked() {
                let result = Keyboard::connect()
                    .and_then(|board| Ok((board.firmware_version()?, board.protocol_version()?)));
                if let Some((firmware, protocol)) = self.outcome(result, "") {
                    self.message = format!(
                        "MAD68 HE RGB · USB 373B:1058 · firmware {firmware} · protocolo {protocol}."
                    );
                }
            }
            ui.horizontal(|ui| {
                ui.label("Arquivo de firmware");
                ui.text_edit_singleline(&mut self.firmware_path);
                if ui.button("Verificar dados do pacote").clicked() {
                    let result = crate::firmware::PackageInfo::read(std::path::Path::new(self.firmware_path.trim().trim_matches('"')));
                    if let Some(package) = self.outcome(result, "") {
                        self.message = format!("Cabeçalho do MAD68 reconhecido. Versão {} · {} bytes · CRC declarado {:08X}.", package.version, package.payload_length, package.checksum);
                    }
                }
            });
            if ui.add_enabled(self.catalogue.is_none(), egui::Button::new("Consultar versões oficiais")).clicked() {
                let (send, receive) = std::sync::mpsc::channel();
                let context = ui.ctx().clone();
                std::thread::spawn(move || {
                    let result = crate::firmware::official_versions().map_err(|error| error.to_string());
                    let _ = send.send(result);
                    context.request_repaint();
                });
                self.catalogue = Some(receive);
                self.message = "Consultando o catálogo oficial…".into();
                self.error = false;
            }
            if let Some(receive) = &self.catalogue {
                match receive.try_recv() {
                    Ok(result) => {
                        self.catalogue = None;
                        self.error = result.is_err();
                        self.message = result.map_or_else(|error| error, |versions| {
                            if versions.is_empty() { "O catálogo oficial não oferece pacotes para este modelo.".into() }
                            else { format!("Versões no catálogo oficial: {}.", versions.join(", ")) }
                        });
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.catalogue = None;
                        self.error = true;
                        self.message = "A consulta do catálogo foi interrompida.".into();
                    }
                }
            }
            ui.hyperlink_to("Abrir atualizador oficial da MAD", "https://hub.f.gg/");
        });
    }
}
