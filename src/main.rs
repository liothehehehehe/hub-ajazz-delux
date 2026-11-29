#![windows_subsystem = "windows"]

mod app_icon;
mod battery;
mod desktop;
mod desktop_shortcut;
mod device_features;
mod firmware;
mod keyboard;
mod keymap;
mod light_preview;
mod macros;
mod mice;
mod official_profile;
mod parity;
#[cfg(test)]
mod parity_tests;
mod presentation;
mod remap_keyboard;
mod settings;
mod taskbar_battery;
mod tray_menu;
mod ux;

use desktop::{Desktop, Event};
use eframe::egui::{self, Color32, Vec2};
use keyboard::{Keyboard, Lighting, Performance};
use settings::{Profile, Store};
use std::time::{Duration, Instant};

const ROWS: [&[(usize, &str)]; 5] = [
    &[
        (0, "Esc"),
        (1, "1"),
        (2, "2"),
        (3, "3"),
        (4, "4"),
        (5, "5"),
        (6, "6"),
        (7, "7"),
        (8, "8"),
        (9, "9"),
        (10, "0"),
        (11, "-"),
        (12, "="),
        (13, "Backspace"),
        (14, "Home"),
    ],
    &[
        (15, "Tab"),
        (16, "Q"),
        (17, "W"),
        (18, "E"),
        (19, "R"),
        (20, "T"),
        (21, "Y"),
        (22, "U"),
        (23, "I"),
        (24, "O"),
        (25, "P"),
        (26, "["),
        (27, "]"),
        (28, "\\"),
        (29, "Del"),
    ],
    &[
        (30, "Caps"),
        (31, "A"),
        (32, "S"),
        (33, "D"),
        (34, "F"),
        (35, "G"),
        (36, "H"),
        (37, "J"),
        (38, "K"),
        (39, "L"),
        (40, ";"),
        (41, "'"),
        (43, "Enter"),
        (44, "PgUp"),
    ],
    &[
        (45, "Shift"),
        (47, "Z"),
        (48, "X"),
        (49, "C"),
        (50, "V"),
        (51, "B"),
        (52, "N"),
        (53, "M"),
        (54, ","),
        (55, "."),
        (56, "/"),
        (57, "Shift dir."),
        (58, "Cima"),
        (59, "PgDn"),
    ],
    &[
        (60, "Ctrl esq."),
        (61, "Win"),
        (62, "Alt"),
        (66, "Espaço"),
        (69, "Alt dir."),
        (70, "Fn"),
        (71, "Ctrl dir."),
        (72, "Esq."),
        (73, "Baixo"),
        (74, "Dir."),
    ],
];

const ORDERS: [(&str, [usize; 3]); 6] = [
    ("RGB", [0, 1, 2]),
    ("RBG", [0, 2, 1]),
    ("GRB", [1, 0, 2]),
    ("GBR", [1, 2, 0]),
    ("BRG", [2, 0, 1]),
    ("BGR", [2, 1, 0]),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum KeyboardPage {
    Remap,
    Lighting,
    #[default]
    Performance,
    Advanced,
    Macros,
    Device,
    Profiles,
}

impl KeyboardPage {
    fn editor(self) -> Option<parity::Page> {
        match self {
            Self::Remap => Some(parity::Page::Remap),
            Self::Advanced => Some(parity::Page::Advanced),
            Self::Macros => Some(parity::Page::Macros),
            Self::Device => Some(parity::Page::Device),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PerformancePage {
    #[default]
    Travel,
    Calibration,
    Options,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LightDraft {
    effect: u8,
    effect_speed: u8,
    desired: [u8; 3],
    brightness: u8,
    order: usize,
    gains: [u8; 3],
}

impl Default for LightDraft {
    fn default() -> Self {
        Self {
            effect: 2,
            effect_speed: 128,
            desired: [255; 3],
            brightness: 120,
            order: 0,
            gains: [100; 3],
        }
    }
}

impl LightDraft {
    fn calibrated_white() -> Self {
        Self {
            brightness: 176,
            gains: [100, 43, 44],
            ..Self::default()
        }
    }

    fn channels(self) -> [u8; 3] {
        self.channels_for(self.desired)
    }

    fn channels_for(self, rgb: [u8; 3]) -> [u8; 3] {
        let corrected = std::array::from_fn::<u8, 3, _>(|i| {
            ((u16::from(rgb[i]) * u16::from(self.gains[i]) + 50) / 100) as u8
        });
        ORDERS[self.order].1.map(|index| corrected[index])
    }

    fn edit_summary(self, saved: Self) -> String {
        let mut changes = Vec::new();
        if self.effect != saved.effect {
            changes.push("efeito");
        }
        if self.effect_speed != saved.effect_speed {
            changes.push("velocidade");
        }
        if self.brightness != saved.brightness {
            changes.push("brilho");
        }
        if self.desired != saved.desired {
            changes.push("cor");
        }
        if self.order != saved.order || self.gains != saved.gains {
            changes.push("calibração RGB");
        }
        changes.join(", ")
    }
}

fn edit_performance_fields(
    current: Performance,
    before: Performance,
    after: Performance,
) -> Performance {
    Performance {
        actuation: if before.actuation == after.actuation {
            current.actuation
        } else {
            after.actuation
        },
        rapid: if before.rapid == after.rapid {
            current.rapid
        } else {
            after.rapid
        },
        press: if before.press == after.press {
            current.press
        } else {
            after.press
        },
        release: if before.release == after.release {
            current.release
        } else {
            after.release
        },
    }
}

fn performance_differences(
    pairs: impl IntoIterator<Item = (Performance, Performance)>,
) -> Vec<&'static str> {
    let mut differences = [false; 4];
    for (a, b) in pairs {
        differences[0] |= a.actuation != b.actuation;
        differences[1] |= a.rapid != b.rapid;
        differences[2] |= a.press != b.press;
        differences[3] |= a.release != b.release;
    }
    ["atuação", "Rapid Trigger", "pressionar", "soltar"]
        .into_iter()
        .zip(differences)
        .filter_map(|(label, differs)| differs.then_some(label))
        .collect()
}

fn mixed_performance(mut values: impl Iterator<Item = Performance>) -> Vec<&'static str> {
    let Some(first) = values.next() else {
        return Vec::new();
    };
    performance_differences(values.map(|value| (first, value)))
}

#[cfg(test)]
#[test]
fn editing_one_field_preserves_other_values_in_a_mixed_selection() {
    let reference = Performance {
        actuation: 100,
        rapid: false,
        press: 20,
        release: 20,
    };
    let other = Performance {
        actuation: 200,
        rapid: true,
        press: 40,
        release: 50,
    };
    let edited = Performance {
        actuation: 120,
        ..reference
    };
    assert_eq!(
        edit_performance_fields(other, reference, edited),
        Performance {
            actuation: 120,
            ..other
        }
    );
    assert_eq!(
        mixed_performance([reference, other].into_iter()),
        ["atuação", "Rapid Trigger", "pressionar", "soltar"]
    );
}

#[cfg(test)]
#[test]
fn calibrated_white_preview_uses_the_same_channels_as_the_keyboard_command() {
    let draft = LightDraft::calibrated_white();
    assert_eq!(draft.desired, [255, 255, 255]);
    assert_eq!(draft.channels(), [255, 110, 112]);
}

struct App {
    desktop: std::io::Result<Desktop>,
    device_tab: mice::Tab,
    photos: ux::DevicePhotos,
    zone_theme: bool,
    landscapes: Option<presentation::Landscapes>,
    transition: Option<presentation::Transition>,
    entrance: Option<Instant>,
    gallery_lighting: light_preview::Preview,
    mouse_connections: Option<[Option<bool>; 2]>,
    mouse_charges: battery::MouseCharges,
    drawer_open: bool,
    drawer_locked: bool,
    monitor_error: Option<String>,
    keyboard_present: Option<bool>,
    delux: mice::Panel,
    keyboard_page: KeyboardPage,
    keyboard_menu: Option<egui::Rect>,
    keyboard_menu_pinned: bool,
    parity: parity::Panel,
    light: LightDraft,
    light_saved: LightDraft,
    multi_select: bool,
    selected_keys: std::collections::BTreeSet<usize>,
    store: Store,
    active_mode: Option<u64>,
    draft: Profile,
    draft_key: usize,
    profile_file: String,
    confirm_full_profile: Option<u64>,
    quitting: bool,
    startup: bool,
    shortcut: Result<bool, String>,
    settings_feedback: Option<(bool, String)>,
    key: usize,
    label: &'static str,
    performance_drafts: [Option<Performance>; device_features::MATRIX_SIZE],
    performance_map: [Option<Performance>; device_features::MATRIX_SIZE],
    performance_loading: bool,
    performance_page: PerformancePage,
    show_actuation: bool,
    show_rapid: bool,
    current_light: Option<Lighting>,
    key_light_drafts: light_preview::KeyEdits,
    sent: Option<[u8; 3]>,
    status: String,
    error: bool,
}

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        background: bool,
        monitor_error: Option<String>,
    ) -> Self {
        let (store, load_error) = Store::open();
        let zone_theme = store.get().zone_theme;
        ux::configure(&cc.egui_ctx, zone_theme);
        presentation::square_window(cc);
        let desktop = Desktop::start(cc.egui_ctx.clone(), store.clone());
        let draft = store.get().profiles[0].clone();
        let mut app = Self {
            desktop,
            device_tab: mice::Tab::Overview,
            photos: ux::DevicePhotos::load(&cc.egui_ctx),
            zone_theme,
            landscapes: None,
            transition: None,
            entrance: (!background).then(Instant::now),
            gallery_lighting: light_preview::Preview::default(),
            mouse_connections: None,
            mouse_charges: [None; 2],
            drawer_open: false,
            drawer_locked: false,
            monitor_error,
            keyboard_present: None,
            delux: mice::Panel::default(),
            keyboard_page: KeyboardPage::default(),
            keyboard_menu: None,
            keyboard_menu_pinned: false,
            parity: parity::Panel::default(),
            light: LightDraft::default(),
            light_saved: LightDraft::default(),
            multi_select: false,
            selected_keys: Default::default(),
            store,
            draft,
            draft_key: 17,
            profile_file: String::new(),
            confirm_full_profile: None,
            quitting: false,
            startup: desktop::startup_enabled(),
            shortcut: Ok(false),
            settings_feedback: None,
            active_mode: None,
            key: 17,
            label: "W",
            performance_drafts: [None; device_features::MATRIX_SIZE],
            performance_map: [None; device_features::MATRIX_SIZE],
            performance_loading: false,
            performance_page: PerformancePage::Travel,
            show_actuation: true,
            show_rapid: false,
            current_light: None,
            key_light_drafts: [None; device_features::MATRIX_SIZE],
            sent: None,
            status: String::new(),
            error: false,
        };
        if let Some(error) = load_error {
            app.status = error;
            app.error = true;
        }
        if background && app.has_tray() {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        app
    }

    fn read_lighting(&mut self) {
        let result = Keyboard::connect().and_then(|board| {
            let light = board.read_lighting()?;
            self.current_light = Some(light);
            self.gallery_lighting.confirmed(light);
            let clean = self.light == self.light_saved;
            self.light_saved.effect = light.effect;
            self.light_saved.effect_speed = light.speed.max(1);
            self.light_saved.brightness = light.brightness.clamp(1, 210);
            if clean {
                self.light = self.light_saved;
            }
            Ok(())
        });
        self.error = result.is_err();
        self.status = result.map_or_else(|e| e.to_string(), |()| "Leitura USB concluída.".into());
    }

    fn read_performance(&mut self) {
        if self.performance_loading {
            return;
        }
        self.performance_loading = self.desktop.as_ref().is_ok_and(Desktop::read_performance);
        if !self.performance_loading {
            let result = Keyboard::connect()
                .and_then(|board| board.read_keys(&settings::slots()))
                .map_err(|error| error.to_string());
            self.finish_performance_read(result);
        }
    }

    fn set_performance_map(&mut self, values: Vec<Performance>) {
        for (key, value) in settings::slots().into_iter().zip(values) {
            if let Some(draft) = self.performance_drafts[key]
                && let Some(previous) = self.performance_map[key]
            {
                self.performance_drafts[key] =
                    Some(edit_performance_fields(value, previous, draft));
            }
            self.performance_map[key] = Some(value);
            if self.performance_drafts[key] == Some(value) {
                self.performance_drafts[key] = None;
            }
        }
    }

    fn finish_performance_read(&mut self, result: Result<Vec<Performance>, String>) {
        self.performance_loading = false;
        let visible = self.device_tab == mice::Tab::Keyboard
            && self.keyboard_page == KeyboardPage::Performance;
        if visible {
            self.error = result.is_err();
        }
        match result {
            Ok(values) => {
                self.set_performance_map(values);
                let settings = self.store.get();
                let matches = |profile: &Profile| {
                    settings::slots().into_iter().all(|key| {
                        self.performance_map[key].is_some_and(|value| value == profile.keys[key])
                    })
                };
                let mut compatible = settings.profiles.iter().filter(|profile| matches(profile));
                self.active_mode = self
                    .active_mode
                    .or(settings.last_profile)
                    .and_then(|id| settings.profile(id))
                    .filter(|profile| matches(profile))
                    .map(|profile| profile.id)
                    .or_else(|| {
                        let first = compatible.next()?;
                        compatible.next().is_none().then_some(first.id)
                    });
                if visible {
                    self.status = "Leitura USB concluída.".into();
                }
            }
            Err(error) => {
                self.performance_map.fill(None);
                if visible {
                    self.status = error;
                }
            }
        }
    }

    fn has_tray(&self) -> bool {
        self.desktop.as_ref().is_ok_and(|desktop| desktop.tray)
    }

    fn handle_desktop_events(&mut self, context: &egui::Context) {
        while let Some(event) = self.desktop.as_ref().ok().and_then(Desktop::next) {
            match event {
                Event::Applied(id, values, status) => {
                    self.active_mode = Some(id);
                    self.set_performance_map(values);
                    self.status = status;
                    self.error = false;
                }
                Event::PerformanceRead(result) => self.finish_performance_read(result),
                Event::WhiteRestored(light) => {
                    self.current_light = Some(light);
                    self.gallery_lighting.confirmed(light);
                    let clean = self.light == self.light_saved;
                    self.light_saved = LightDraft::calibrated_white();
                    if clean {
                        self.light = self.light_saved;
                    }
                    self.status = "Branco calibrado reaplicado.".into();
                    self.error = false;
                }
                Event::KeyboardPresence(present) => {
                    self.keyboard_present = Some(present);
                    self.parity.invalidate_reads();
                    if !present {
                        self.active_mode = None;
                        self.performance_map.fill(None);
                        self.current_light = None;
                        self.gallery_lighting = light_preview::Preview::default();
                    } else {
                        if self.device_tab == mice::Tab::Keyboard
                            && self.keyboard_page == KeyboardPage::Lighting
                        {
                            self.read_lighting();
                        }
                        self.read_performance();
                    }
                }
                Event::MouseStatus(connections, charges) => {
                    self.mouse_connections = Some(connections);
                    self.mouse_charges = charges;
                    if charges[1].is_some_and(|sample| {
                        !sample.stale && matches!(sample.charge, battery::Charge::Level { .. })
                    }) {
                        self.delux.awake();
                    }
                }
                Event::Show(tab) => {
                    if let Some(tab) = tab {
                        self.navigate(tab, context);
                    }
                    context.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    context.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                Event::Exit => {
                    self.quitting = true;
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Event::Status(status, error) => {
                    self.status = status;
                    self.error = error;
                }
            }
        }
    }

    fn mode_controls(&mut self, ui: &mut egui::Ui) {
        let profiles = self.store.get().profiles;
        let enabled = self.desktop.is_ok() && self.keyboard_present != Some(false);
        let width = ux::card_width(ui, profiles.len());
        ui.horizontal_wrapped(|ui| {
            for profile in profiles {
                if ux::profile_card(
                    ui,
                    width,
                    &profile.name,
                    &profile.bind,
                    self.active_mode == Some(profile.id),
                    enabled,
                ) && let Ok(desktop) = &self.desktop
                {
                    desktop.apply(profile.id);
                    self.status = format!("Aplicando {}…", profile.name);
                    self.error = false;
                }
            }
        });
        if let Some(warning) = self
            .desktop
            .as_ref()
            .map_or_else(|e| Some(e.to_string()), |d| d.warning.clone())
        {
            ui.label(warning);
        }
    }

    fn navigate(&mut self, tab: mice::Tab, context: &egui::Context) {
        if self.device_tab != tab && self.transition.is_none() {
            self.transition = Some(presentation::Transition::to(tab));
            context.request_repaint();
        }
    }

    fn open_tab(&mut self, tab: mice::Tab, context: &egui::Context) {
        self.device_tab = tab;
        self.keyboard_menu = None;
        self.keyboard_menu_pinned = false;
        match tab {
            mice::Tab::Keyboard => self.refresh_keyboard_page(),
            mice::Tab::Settings => {
                self.startup = desktop::startup_enabled();
                self.shortcut = desktop_shortcut::enabled().map_err(|error| error.to_string());
                self.settings_feedback = None;
                context.request_repaint();
            }
            mice::Tab::Overview => {
                self.gallery_lighting.refresh();
                context.request_repaint();
            }
            _ => context.request_repaint(),
        }
    }

    fn device_link(&self, tab: mice::Tab) -> ux::DeviceLink {
        use ux::DeviceLink::{Cable, Checking, Disconnected, Wireless};
        if tab == mice::Tab::Keyboard {
            return match self.keyboard_present {
                Some(true) => Cable,
                Some(false) => Disconnected,
                None => Checking,
            };
        }
        let index = usize::from(tab == mice::Tab::Delux);
        match self.mouse_connections.map(|read| read[index]) {
            Some(Some(true)) => Cable,
            Some(Some(false)) => Wireless,
            Some(None) => Disconnected,
            None => Checking,
        }
    }

    fn overview(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        if self.keyboard_present != Some(false) {
            self.gallery_lighting.update(ui.ctx(), false);
        }
        let glow = self.gallery_lighting.glow(ui.ctx());
        ui.add_space(26.0);
        let mut selected = None;
        let gutter = 14.0;
        let gallery = ui.available_width().min(1280.0);
        let widths = gallery - gutter;
        let offset = (ui.available_width() - gallery) / 2.0;
        let scene = self
            .landscapes
            .as_ref()
            .filter(|_| self.zone_theme)
            .and_then(|landscapes| landscapes.get(mice::Tab::Overview));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gutter;
            if offset > gutter {
                ui.add_space(offset - gutter);
            }
            for (tab, fraction) in [(mice::Tab::Keyboard, 0.66), (mice::Tab::Delux, 0.34)] {
                let link = self.device_link(tab);
                let charge = self.device_charge(tab, link);
                if ux::device_card(
                    ui,
                    &self.photos,
                    tab,
                    (widths * fraction).floor(),
                    link,
                    charge,
                    glow.as_ref().filter(|_| tab == mice::Tab::Keyboard),
                    scene.map(|scene| (scene, screen)),
                ) {
                    selected = Some(tab);
                }
            }
        });
        if let Some(tab) = selected {
            self.navigate(tab, ui.ctx());
        }
        if let Some(error) = &self.monitor_error {
            ui.colored_label(Color32::LIGHT_RED, format!("Monitor de bateria: {error}"));
        }
    }

    fn device_charge(&self, tab: mice::Tab, link: ux::DeviceLink) -> Option<battery::MouseCharge> {
        self.mouse_charges[usize::from(tab == mice::Tab::Delux)].filter(|sample| {
            tab != mice::Tab::Keyboard
                && link
                    == if sample.wired {
                        ux::DeviceLink::Cable
                    } else {
                        ux::DeviceLink::Wireless
                    }
        })
    }

    fn report(&mut self, result: std::io::Result<()>, success: &str) {
        self.error = result.is_err();
        self.status = result.map_or_else(|e| e.to_string(), |()| success.into());
    }

    fn save_profile(&mut self) -> std::io::Result<()> {
        let old = self.store.get().profiles;
        let mut next = old.clone();
        self.draft.name = self.draft.name.trim().into();
        self.draft.bind = self.draft.bind.trim().into();
        if let Some(existing) = next.iter_mut().find(|p| p.id == self.draft.id) {
            *existing = self.draft.clone();
        } else {
            next.push(self.draft.clone());
        }
        let desktop = self
            .desktop
            .as_mut()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        desktop.configure(&next)?;
        if let Err(error) = self.store.update(|settings| settings.profiles = next) {
            let _ = desktop.configure(&old);
            return Err(error);
        }
        if desktop.tray {
            desktop.warning = None;
        }
        self.active_mode = self.active_mode.filter(|id| *id != self.draft.id);
        Ok(())
    }

    fn profiles(&mut self, ui: &mut egui::Ui) {
        let settings = self.store.get();
        ui.heading("Perfis do teclado");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("perfil")
                .selected_text(&self.draft.name)
                .show_ui(ui, |ui| {
                    for profile in &settings.profiles {
                        if ui
                            .selectable_label(self.draft.id == profile.id, &profile.name)
                            .clicked()
                        {
                            self.draft = profile.clone();
                        }
                    }
                });
            if ui.button("Duplicar perfil").clicked() {
                self.draft.id = settings
                    .profiles
                    .iter()
                    .map(|p| p.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);
                self.draft.name = format!("{} (cópia {})", self.draft.name, self.draft.id);
                self.draft.bind.clear();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Nome");
            ui.text_edit_singleline(&mut self.draft.name);
            ui.label("Atalho");
            ui.text_edit_singleline(&mut self.draft.bind).on_hover_text(
                "Exemplo: Ctrl+Shift+1. Use Ctrl, Alt ou Shift com letra, número, tecla F ou seta. Em branco, o perfil fica sem atalho.");
        });
        let keys = ROWS.into_iter().flatten();
        let key_label = keys
            .clone()
            .find(|&&(key, _)| key == self.draft_key)
            .map_or("", |&(_, name)| name);
        egui::ComboBox::from_label("Tecla do perfil")
            .selected_text(key_label)
            .show_ui(ui, |ui| {
                for &(key, name) in keys {
                    ui.selectable_value(&mut self.draft_key, key, name);
                }
            });
        performance_controls(ui, &mut self.draft.keys[self.draft_key]);
        ui.horizontal(|ui| {
            if ui.button("Salvar perfil").clicked() {
                let result = self.save_profile();
                self.report(result, "Perfil salvo e atalho disponível.");
            }
            if settings.profile(self.draft.id).is_some()
                && ui
                    .button(if self.draft.device.is_some() {
                        "Aplicar só desempenho"
                    } else {
                        "Aplicar perfil salvo"
                    })
                    .clicked()
                && let Ok(desktop) = &self.desktop
            {
                desktop.apply(self.draft.id);
            }
        });
        ui.separator();
        if let Some(saved) = settings.profile(self.draft.id)
            && let Some(device) = &saved.device
        {
            let confirmation = self.confirm_full_profile == Some(saved.id);
            if confirmation {
                ui.label(
                    "O perfil completo grava associações, macros, opções e iluminação no teclado.",
                );
                ui.horizontal(|ui| {
                    if ui.button("Confirmar aplicação completa").clicked() {
                        self.confirm_full_profile = None;
                        let result = Keyboard::connect().and_then(|board| device.apply(&board, &saved.keys));
                        self.error = result.is_err();
                        self.active_mode = None;
                        self.status = match result {
                            Ok(()) => {
                                self.active_mode = Some(saved.id);
                                self.set_performance_map(settings::slots().into_iter().map(|key| saved.keys[key]).collect());
                                if let Ok(desktop) = &self.desktop {
                                    desktop.notify_profile(saved.id);
                                }
                                match self.store.update(|settings| settings.last_profile = Some(saved.id)) {
                                    Ok(()) => "Perfil completo aplicado ao AK680 MAX.".into(),
                                    Err(error) => format!("Perfil aplicado. O último modo não pôde ser salvo. {error}"),
                                }
                            },
                            Err(error) => format!("A aplicação parou. Algumas mudanças podem ter sido gravadas. {error}"),
                        };
                    }
                    if ui.button("Cancelar").clicked() { self.confirm_full_profile = None; }
                });
            } else if ui.button("Aplicar perfil completo salvo").clicked() {
                self.confirm_full_profile = Some(saved.id);
            }
        }
        ui.collapsing("Importar ou exportar perfil", |ui| {
            ui.text_edit_singleline(&mut self.profile_file)
                .on_hover_text("Caminho do perfil JSON do AK680 MAX");
            let path = std::path::PathBuf::from(self.profile_file.trim().trim_matches('"'));
            ui.add_enabled_ui(!path.as_os_str().is_empty(), |ui| {
                if ui.button("Exportar perfil selecionado").clicked() {
                    let result = settings::export_profile(&self.draft, &path);
                    self.report(result, "Perfil exportado.");
                }
                if ui.button("Importar como novo perfil").clicked() {
                    match settings::import_profile(&path) {
                        Ok(mut profile) => {
                            profile.id = settings
                                .profiles
                                .iter()
                                .map(|entry| entry.id)
                                .max()
                                .unwrap_or(0)
                                + 1;
                            profile.bind.clear();
                            self.draft = profile;
                            self.confirm_full_profile = None;
                            self.report(
                                Ok(()),
                                "Perfil carregado. Salve para disponibilizar no app.",
                            );
                        }
                        Err(error) => self.report(Err(error), ""),
                    }
                }
            });
        });
    }
    fn performance(&mut self, ui: &mut egui::Ui) {
        use PerformancePage::*;
        ui.add_enabled_ui(!device_features::calibration_in_progress(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (page, label) in [(Travel, "Curso")] {
                    if ux::section_button(ui, label, self.performance_page == page, ux::accent()) {
                        self.performance_page = page;
                    }
                }
            });
        });
        ui.separator();
        let present = self.keyboard_present != Some(false);
        match self.performance_page {
            Travel => self.performance_travel(ui),
            Calibration if present || self.parity.busy() => {
                self.parity.calibration(ui);
                self.parity.message(ui);
            }
            Options if present => {
                self.parity.performance_options(ui);
                self.parity.message(ui);
            }
            _ => {
                ui.colored_label(ux::muted(), "Conecte o AK680 MAX para carregar os ajustes.");
            }
        }
    }

    fn performance_travel(&mut self, ui: &mut egui::Ui) {
        let keys: Vec<_> = if self.multi_select {
            self.selected_keys.iter().copied().collect()
        } else {
            vec![self.key]
        };
        let selection = if self.multi_select {
            match self.selected_keys.len() {
                0 => "Selecione as teclas no mapa".into(),
                1 => ROWS
                    .iter()
                    .flat_map(|row| row.iter())
                    .find(|(key, _)| self.selected_keys.contains(key))
                    .map_or(String::new(), |(_, label)| format!("Tecla {label}")),
                count => format!("{count} teclas selecionadas"),
            }
        } else {
            format!("Tecla {}", self.label)
        };
        if !self.status.is_empty()
            && !matches!(
                self.status.as_str(),
                "Leitura USB concluída." | "Branco calibrado reaplicado."
            )
        {
            ui.colored_label(
                if self.error {
                    Color32::LIGHT_RED
                } else {
                    ux::muted()
                },
                &self.status,
            );
        }
        let Some(mut value) = self.performance_value(self.key) else {
            ui.colored_label(
                ux::muted(),
                if self.keyboard_present == Some(false) {
                    "Conecte o AK680 MAX para ajustar o curso."
                } else {
                    "Aguardando a leitura do teclado…"
                },
            );
            return;
        };
        ui.colored_label(ux::accent(), selection);
        let enabled = !self.performance_loading
            && !keys.is_empty()
            && keys.iter().all(|&key| self.performance_map[key].is_some());
        let mixed = mixed_performance(keys.iter().filter_map(|&key| self.performance_value(key)));
        if !mixed.is_empty() {
            ui.colored_label(
                ux::muted(),
                format!("Valores diferentes na seleção · {}", mixed.join(", ")),
            );
        }
        let before = value;
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal_top(|ui| {
                let gap = 10.0;
                ui.spacing_mut().item_spacing.x = gap;
                let width = ui.available_width();
                let actuation_width = (width * 0.33).max(220.0);
                let rapid_width = width - actuation_width - gap;
                for (card_width, rapid) in [(actuation_width, false), (rapid_width, true)] {
                    ui.allocate_ui_with_layout(
                        Vec2::new(card_width, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ux::panel_frame()
                                .fill(ux::stage_surface())
                                .inner_margin(egui::Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width(card_width - 26.0);
                                    if rapid {
                                        ux::section_title(ui, "Rapid Trigger");
                                        ui.weak("Rapid Trigger aguarda validação nesta variante.");
                                    } else {
                                        ux::section_title(ui, "Ponto de atuação");
                                        ui.colored_label(
                                            ux::muted(),
                                            "Distância do primeiro acionamento.",
                                        );
                                        ui.horizontal(|ui| {
                                            ux::switch_diagram(ui, value.actuation);
                                            travel_slider(ui, &mut value.actuation, 10..=340, true);
                                        });
                                    }
                                });
                        },
                    );
                }
            });
        });
        if before != value {
            for &key in &keys {
                if let Some(current) = self.performance_value(key) {
                    let next = edit_performance_fields(current, before, value);
                    self.performance_drafts[key] =
                        (Some(next) != self.performance_map[key]).then_some(next);
                }
            }
            ui.ctx().request_repaint();
        }
        let pending: Vec<_> = keys
            .into_iter()
            .filter(|&key| self.performance_drafts[key].is_some())
            .collect();
        let open_options = ui
            .horizontal_wrapped(|ui| {
                let text = if pending.len() > 1 {
                    format!("Aplicar a {} teclas", pending.len())
                } else {
                    "Gravar atuação no teclado".into()
                };
                if !pending.is_empty() {
                    let fields = performance_differences(pending.iter().filter_map(|&key| {
                        Some((self.performance_map[key]?, self.performance_drafts[key]?))
                    }));
                    ui.colored_label(ux::accent(), format!("Rascunho · {}", fields.join(", ")));
                }
                if ui
                    .add_enabled(
                        enabled && !pending.is_empty(),
                        egui::Button::new(text).fill(ux::selected_fill(ux::accent())),
                    )
                    .on_hover_text("O AK680 MAX grava o ponto de atuação na memória interna.")
                    .clicked()
                {
                    self.apply_performance(&pending);
                }
                if ui
                    .add_enabled(!pending.is_empty(), egui::Button::new("Descartar"))
                    .clicked()
                {
                    for &key in &pending {
                        self.performance_drafts[key] = None;
                    }
                    ui.ctx().request_repaint();
                }
                false
            })
            .inner;
        if open_options {
            self.performance_page = PerformancePage::Options;
        }
    }

    fn performance_value(&self, key: usize) -> Option<Performance> {
        self.performance_drafts[key].or(self.performance_map[key])
    }

    fn apply_performance(&mut self, keys: &[usize]) {
        let drafts = self.performance_drafts;
        let saved = self.performance_map;
        let merge = |key, old| match (saved[key], drafts[key]) {
            (Some(baseline), Some(draft)) => edit_performance_fields(old, baseline, draft),
            _ => old,
        };
        let result = match keys {
            [] => return,
            [key] => Keyboard::connect().and_then(|board| {
                let value = merge(*key, board.read_key(*key)?);
                board.apply_key(*key, value).map(|()| vec![value])
            }),
            _ => Keyboard::connect().and_then(|board| board.apply_mode(keys, merge)),
        };
        self.error = result.is_err();
        self.status = match result {
            Ok(values) => {
                self.active_mode = None;
                for (&key, actual) in keys.iter().zip(values) {
                    self.performance_map[key] = Some(actual);
                    self.performance_drafts[key] = None;
                }
                if keys.len() == 1 {
                    let label = ROWS
                        .iter()
                        .flat_map(|row| row.iter())
                        .find(|(key, _)| *key == keys[0])
                        .map_or("Tecla", |(_, label)| *label);
                    format!("{label} · ajuste confirmado pelo teclado.")
                } else {
                    format!("Ajuste confirmado em {} teclas.", keys.len())
                }
            }
            Err(error) => error.to_string(),
        };
    }

    fn apply_key_colors(&mut self) -> keyboard::Result<()> {
        let edits: Vec<_> = self
            .key_light_drafts
            .iter()
            .enumerate()
            .filter_map(|(key, color)| color.map(|rgb| (key, rgb)))
            .collect();
        let colors = Keyboard::connect()?.edit_key_colors(&edits)?;
        self.gallery_lighting.refresh();
        for (key, _) in edits {
            self.gallery_lighting.record_key(key, colors[key]);
            self.key_light_drafts[key] = None;
        }
        Ok(())
    }

    fn rgb(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |columns| {
            let [effects, colors] = columns else {
                unreachable!("two lighting columns")
            };
            ux::panel_frame().fill(ux::stage_surface()).show(effects, |ui| {
                ui.set_width(ui.available_width());
                ux::section_title(ui, "Efeitos");
                let cell_width =
                    ((ui.available_width() - 2.0 * ui.spacing().item_spacing.x) / 3.0).floor();
                egui::Grid::new("lighting-effects")
                    .num_columns(3)
                    .show(ui, |ui| {
                        for (index, &(effect, label, _, _)) in
                            device_features::EFFECTS.iter().enumerate()
                        {
                            let active = self.light.effect == effect;
                            let ink = if active { ux::accent() } else { ux::text() };
                            let mut button =
                                egui::Button::new(egui::RichText::new(label).size(12.0).color(ink))
                                    .truncate();
                            if active {
                                button = button
                                    .fill(ux::selected_fill(ux::accent()))
                                    .stroke(egui::Stroke::new(1.0_f32, ux::accent()));
                            }
                            if ui
                                .add_sized([cell_width, 28.0], button)
                                .on_hover_text(label)
                                .clicked()
                            {
                                self.light.effect = effect;
                                self.gallery_lighting.refresh();
                                ui.ctx().request_repaint();
                            }
                            if index % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
                ui.separator();
                let mut percent = (u16::from(self.light.brightness) * 100 + 105) / 210;
                if ui
                    .add(
                        egui::Slider::new(&mut percent, 1..=100)
                            .text("Brilho do teclado")
                            .suffix("%"),
                    )
                    .changed()
                {
                    self.light.brightness = ((percent * 210 + 50) / 100) as u8;
                }
                if device_features::EFFECTS
                    .iter()
                    .any(|entry| entry.0 == self.light.effect && entry.3)
                {
                    ui.add(
                        egui::Slider::new(&mut self.light.effect_speed, 1..=255).text("Velocidade"),
                    );
                }
            });
            ux::panel_frame().fill(ux::stage_surface()).show(colors, |ui| {
                ui.set_width(ui.available_width());
                let custom = self.light.effect == 1;
                if !custom {
                    ui.weak("Este efeito usa as cores do teclado. Escolha Personalizado por tecla para editar as suas.");
                    return;
                }
                let mut picked = false;
                let mut color = if custom {
                    self.key_light_drafts[self.key]
                        .or_else(|| self.gallery_lighting.palette_color(self.key))
                        .unwrap_or(self.light.desired)
                } else {
                    self.light.desired
                };
                let previous_color = color;
                ux::section_title(
                    ui,
                    if custom {
                        "Cor das teclas selecionadas"
                    } else {
                        "Cor"
                    },
                );
                ui.horizontal_wrapped(|ui| {
                    for (name, rgb) in [
                        ("Rosa", [236, 50, 135]),
                        ("Vermelho", [255, 45, 53]),
                        ("Laranja", [255, 128, 0]),
                        ("Amarelo", [255, 206, 42]),
                        ("Lima", [162, 216, 36]),
                        ("Verde", [19, 187, 100]),
                        ("Ciano", [40, 215, 222]),
                        ("Azul", [69, 124, 255]),
                        ("Roxo", [157, 75, 244]),
                        ("Branco", [255; 3]),
                    ] {
                        let swatch = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                        let (rect, hit) =
                            ui.allocate_exact_size(Vec2::splat(25.0), egui::Sense::click());
                        hit.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::Button,
                                true,
                                color == rgb,
                                name,
                            )
                        });
                        let stroke = if color == rgb || hit.has_focus() {
                            egui::Stroke::new(2.0_f32, ux::text())
                        } else {
                            egui::Stroke::NONE
                        };
                        ui.painter()
                            .rect(rect, 6, swatch, stroke, egui::StrokeKind::Inside);
                        if hit
                            .on_hover_text(name)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            color = rgb;
                            picked = true;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.color_edit_button_srgb(&mut color)
                        .on_hover_text("Escolher cor ou digitar HEX");
                    for (label, channel) in ["R", "G", "B"].into_iter().zip(&mut color) {
                        ui.label(label);
                        ui.add(egui::DragValue::new(channel).range(0..=255));
                    }
                    let [r, g, b] = color;
                    ui.monospace(format!("#{r:02X}{g:02X}{b:02X}"));
                });
                ui.add_space(4.0);
                ux::color_wheel(ui, &mut color);

                if picked || color != previous_color {
                    if custom {
                        if self.multi_select {
                            for &key in &self.selected_keys {
                                self.key_light_drafts[key] = Some(color);
                            }
                        } else {
                            self.key_light_drafts[self.key] = Some(color);
                        }
                    } else {
                        self.light.desired = color;
                    }
                    ui.ctx().request_repaint();
                }
            });
        });
        let selection = device_features::EFFECTS
            .iter()
            .find(|entry| entry.0 == self.light.effect);
        let channels = self.light.channels();
        let pending = self.light.edit_summary(self.light_saved);
        let custom = self.light.effect == 1;
        let pending_colors = self.key_light_drafts.iter().flatten().count();
        let mut discard = false;
        ui.add_space(5.0);
        let mut apply_effect = false;
        let mut color_key = false;
        let mut save_lights = false;
        ui.horizontal_wrapped(|ui| {
            if !pending.is_empty() {
                ui.colored_label(ux::accent(), format!("Rascunho · {pending}"));
            }
            if pending_colors > 0 {
                ui.colored_label(
                    ux::accent(),
                    format!("{pending_colors} teclas com cor em rascunho"),
                );
            }
            apply_effect = ui.button("Aplicar efeito").clicked();
            discard = ui
                .add_enabled(
                    !pending.is_empty() || pending_colors > 0,
                    egui::Button::new("Descartar"),
                )
                .clicked();
            let label = if self.multi_select && !self.selected_keys.is_empty() {
                format!("Pintar {} teclas", self.selected_keys.len())
            } else {
                format!("Pintar tecla {}", self.label)
            };
            color_key = if custom {
                ui.add_enabled(
                    pending_colors > 0,
                    egui::Button::new("Aplicar cores das teclas"),
                )
                .clicked()
            } else {
                ui.add_enabled(
                    !self.multi_select || !self.selected_keys.is_empty(),
                    egui::Button::new(label),
                )
                .clicked()
            };
            save_lights = ui.button("Salvar iluminação no teclado").clicked();
        });
        if discard {
            self.light = self.light_saved;
            self.key_light_drafts.fill(None);
            ui.ctx().request_repaint();
            return;
        }
        if custom && pending_colors > 0 && (apply_effect || color_key || save_lights) {
            match self.apply_key_colors() {
                Ok(()) => {
                    self.error = false;
                    self.status = format!("Cores confirmadas em {pending_colors} teclas.");
                }
                Err(error) => {
                    self.error = true;
                    self.status = error.to_string();
                    return;
                }
            }
        }
        if apply_effect {
            let speed = if selection.is_some_and(|entry| entry.3) {
                self.light.effect_speed
            } else {
                0
            };
            let result = Keyboard::connect().and_then(|board| {
                board.light_effect(Lighting {
                    effect: self.light.effect,
                    brightness: self.light.brightness,
                    speed,
                    channels,
                })
            });
            self.error = result.is_err();
            self.status = match result {
                Ok(light) => {
                    self.current_light = Some(light);
                    self.gallery_lighting.confirmed(light);
                    self.sent = Some(channels);
                    self.light_saved = self.light;
                    "Efeito confirmado pelo teclado.".into()
                }
                Err(error) => error.to_string(),
            };
        }
        if color_key && !custom {
            let keys: Vec<_> = if self.multi_select && !self.selected_keys.is_empty() {
                self.selected_keys.iter().copied().collect()
            } else {
                vec![self.key]
            };
            let result = Keyboard::connect().and_then(|board| board.paint_keys(&keys, channels));
            self.error = result.is_err();
            self.status = match result {
                Ok(()) => {
                    self.gallery_lighting.refresh();
                    format!(
                        "Cor confirmada em {} teclas. Use o efeito Personalizado por tecla para exibi-la.",
                        keys.len()
                    )
                }
                Err(error) => error.to_string(),
            };
        }
        if save_lights {
            let result = Keyboard::connect()
                .and_then(|board| {
                    board.light_effect(Lighting {
                        effect: self.light.effect,
                        brightness: self.light.brightness,
                        speed: self.light.effect_speed,
                        channels,
                    })
                })
                .map(|_| ());
            self.error = result.is_err();
            self.status = result.map_or_else(
                |error| error.to_string(),
                |()| "Iluminação salva no teclado.".into(),
            );
        }
        ui.collapsing("Leituras do teclado", |ui| {
            if let Some(light) = self.current_light {
                let [r, g, b] = light.channels;
                let label = device_features::EFFECTS
                    .iter()
                    .find(|effect| effect.0 == light.effect)
                    .map_or("Efeito do teclado", |effect| effect.1);
                ui.label(format!(
                    "{label} · brilho {} · RGB devolvido #{r:02X}{g:02X}{b:02X}",
                    light.brightness
                ));
            }
            if let Some([r, g, b]) = self.gallery_lighting.palette_color(self.key) {
                ui.label(format!(
                    "Cor armazenada em {} · #{r:02X}{g:02X}{b:02X}",
                    self.label
                ));
            }
            if let Some([r, g, b]) = self.sent {
                ui.label(format!("Último comando RGB · #{r:02X}{g:02X}{b:02X}"));
            }
        });
    }
}

fn performance_controls(ui: &mut egui::Ui, value: &mut Performance) {
    travel(ui, "Atuação", &mut value.actuation, 10..=340);
    ui.add_space(3.0);
}

fn travel(ui: &mut egui::Ui, label: &str, raw: &mut u16, range: std::ops::RangeInclusive<u16>) {
    ui.colored_label(ux::muted(), label);
    travel_slider(ui, raw, range, false);
}

fn travel_slider(
    ui: &mut egui::Ui,
    raw: &mut u16,
    range: std::ops::RangeInclusive<u16>,
    vertical: bool,
) {
    let mut mm = f64::from(*raw) / 100.0;
    let mm_range = f64::from(*range.start()) / 100.0..=f64::from(*range.end()) / 100.0;
    let width = (ui.available_width() - 100.0).clamp(100.0, 300.0);
    if ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = if vertical { 84.0 } else { width };
            let slider = egui::Slider::new(&mut mm, mm_range)
                .fixed_decimals(2)
                .step_by(0.02)
                .trailing_fill(true)
                .suffix(" mm");
            ui.add(if vertical { slider.vertical() } else { slider })
                .changed()
        })
        .inner
    {
        *raw = (mm * 100.0).round() as u16;
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _: &mut eframe::Frame) {
        self.handle_desktop_events(context);
        let mut shade = 0.0_f32;
        if let Some(transition) = &mut self.transition {
            let (target, progress) = transition.tick(context);
            shade = 1.0 - (2.0 * progress - 1.0).abs();
            if progress >= 1.0 {
                self.transition = None;
            }
            if let Some(tab) = target {
                self.open_tab(tab, context);
            }
        }
        if let Some(started) = self.entrance {
            let remaining = 1.0 - (started.elapsed().as_secs_f32() / 0.28).min(1.0);
            shade = shade.max(remaining);
            if remaining > 0.0 {
                context.request_repaint_after(Duration::from_millis(16));
            } else {
                self.entrance = None;
            }
        }
        let delux = self.device_link(mice::Tab::Delux);
        self.delux.poll(
            mice::Tab::Delux,
            context,
            delux,
            self.device_tab == mice::Tab::Delux,
        );
        if !self.quitting
            && self.has_tray()
            && context.input(|input| input.viewport().close_requested())
        {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            context.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let keyboard_badge = (self.device_tab == mice::Tab::Keyboard).then(|| {
            let settings = self.store.get();
            let mut label = self
                .active_mode
                .and_then(|id| settings.profile(id))
                .map_or_else(
                    || "Sem perfil ativo".into(),
                    |profile| format!("Perfil ativo · {}", profile.name),
                );
            let drafts = self.performance_drafts.iter().flatten().count();
            if drafts > 0 {
                label.push_str(&format!(" · {drafts} em rascunho"));
            }
            label
        });
        if self.zone_theme && self.landscapes.is_none() {
            self.landscapes = Some(presentation::Landscapes::load(context));
        }
        let actions = ux::window_bar(
            context,
            self.device_tab != mice::Tab::Overview,
            keyboard_badge.as_deref(),
        );
        if actions.menu {
            self.drawer_locked = !self.drawer_locked;
        }
        if actions.home {
            self.navigate(mice::Tab::Overview, context);
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(ux::background())
                    .inner_margin(egui::Margin::symmetric(24, 20)),
            )
            .show(context, |ui| {
                let screen = ui.max_rect().expand2(egui::vec2(24.0, 20.0));
                if self.zone_theme
                    && let Some(scene) = self
                        .landscapes
                        .as_ref()
                        .and_then(|images| images.get(self.device_tab))
                {
                    scene.paint(ui.painter(), screen);
                }
                match self.device_tab {
                    mice::Tab::Overview => {
                        egui::ScrollArea::vertical().show(ui, |ui| self.overview(ui, screen));
                    }
                    tab @ mice::Tab::Delux => {
                        let link = self.device_link(tab);
                        let charge = self.device_charge(tab, link);
                        self.delux.show(tab, ui, &self.photos, link, charge);
                    }
                    mice::Tab::Kysona => {}
                    mice::Tab::Keyboard => ux::centered(ui, 1320.0, |ui| self.keyboard_panel(ui)),
                    mice::Tab::Settings => self.settings_panel(ui),
                }
            });
        self.drawer(context);
        presentation::shade(context, shade, self.zone_theme);
    }
}

impl App {
    fn settings_panel(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("hub-settings").show(ui, |ui| {
            ux::centered(ui, 870.0, |ui| {
                ux::page_title(ui, "Configurações");
                ui.add_space(10.0);
                let width = ui.available_width();
                ux::panel_frame().show(ui, |ui| {
                    ui.set_width(width - 38.0);
                    ux::section_title(ui, "Preferências");
                    let mut zone = self.zone_theme;
                    if ui.checkbox(&mut zone, "Tema S.T.A.L.K.E.R.").changed() {
                        let result = self.store.update(|settings| settings.zone_theme = zone);
                        if result.is_ok() {
                            self.zone_theme = zone;
                            ux::configure(ui.ctx(), zone);
                            ui.ctx().request_repaint();
                        }
                        self.report_settings(result, "Tema atualizado.");
                    }
                    let mut startup = self.startup;
                    if ui.checkbox(&mut startup, "Abrir o hub ao entrar no Windows").changed() {
                        let result = desktop::set_startup(startup);
                        if result.is_ok() {
                            self.startup = startup;
                        }
                        self.report_settings(result, "Inicialização do Windows atualizada.");
                    }
                    let mut shortcut = self.shortcut.as_ref().copied().unwrap_or(false);
                    if ui.add_enabled(self.shortcut.is_ok(), egui::Checkbox::new(&mut shortcut, "Atalho na área de trabalho")).changed() {
                        let result = desktop_shortcut::set_enabled(shortcut);
                        if result.is_ok() {
                            self.shortcut = Ok(shortcut);
                        }
                        self.report_settings(result, "Atalho da área de trabalho atualizado.");
                    }
                    if let Err(error) = &self.shortcut {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                    let mut reconnect = self.store.get().restore_profile;
                    if ui.checkbox(&mut reconnect, "Reaplicar último perfil ao conectar o teclado").changed() {
                        let result = self.store.update(|settings| settings.restore_profile = reconnect);
                        self.report_settings(result, "Preferência de reconexão atualizada.");
                    }
                    if let Some((error, message)) = &self.settings_feedback {
                        ui.colored_label(if *error { Color32::LIGHT_RED } else { ux::accent() }, message);
                    }
                });
                ui.add_space(12.0);
                ux::panel_frame().show(ui, |ui| {
                    ui.set_width(width - 38.0);
                    ux::section_title(ui, "Integrações e fontes");
                    ui.colored_label(ux::muted(), concat!("Hub ", env!("CARGO_PKG_VERSION"), " · HIDAPI 2.6.7 · comunicação HID do Windows"));
                    ui.add_space(6.0);
                    ui.strong("AJAZZ AK680 MAX com fio e RGB");
                    ui.label("USB 0C45:80B2 · integração nativa de atuação, perfis e RGB.");
                    ui.horizontal_wrapped(|ui| {
                        ui.hyperlink_to("Protocolo ajazzdesktopify 0.1.0 (shorekeeper)", "https://github.com/shorekeeper/ajazzdesktopify/tree/2f72ff1dec56e0386c0be733a9683e67718d4783");
                        ui.hyperlink_to("Configurador oficial AJAZZ", "https://ajazz.driveall.cn/");
                    });
                    ui.add_space(6.0);
                    ui.strong("Delux M800DB 2022 · 3325 / 3335");
                    ui.label("USB 248A:5B2E (cabo) · 248A:5B2F (receptor).");
                    ui.label("O hub detecta esta revisão. Os ajustes do mouse exigem o configurador oficial.");
                    ui.hyperlink_to("DELUX M800DB DRIVER 1.0.0.1 · fonte oficial",
                        "https://www.deluxworld.com/en-service-12.html?gl=100");
                });
            });
        });
    }

    fn report_settings(&mut self, result: std::io::Result<()>, success: &str) {
        self.settings_feedback = Some(match result {
            Ok(()) => (false, success.into()),
            Err(error) => (true, error.to_string()),
        });
    }

    fn drawer(&mut self, context: &egui::Context) {
        const WIDTH: f32 = 206.0;
        let (screen, pointer, dragging, toggle, escape) = context.input(|input| {
            (
                input.screen_rect(),
                input.pointer.hover_pos(),
                input.pointer.any_down(),
                input.modifiers.alt && input.key_pressed(egui::Key::M),
                input.key_pressed(egui::Key::Escape),
            )
        });
        if toggle {
            self.drawer_locked = !self.drawer_locked;
        }
        let edge =
            pointer.is_some_and(|point| screen.contains(point) && point.x <= screen.left() + 13.0);
        let inside = pointer
            .is_some_and(|point| screen.contains(point) && point.x <= screen.left() + WIDTH + 12.0);
        if escape {
            self.drawer_locked = false;
            self.drawer_open = false;
        } else {
            self.drawer_open =
                self.drawer_locked || (edge && !dragging) || (self.drawer_open && inside);
        }
        let progress =
            context.animate_bool_with_time(egui::Id::new("drawer-slides"), self.drawer_open, 0.16);
        if progress <= 0.0 {
            return;
        }
        let mut next = None;
        let mut hide = false;
        egui::Area::new(egui::Id::new("hub-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.left_top() - Vec2::new(WIDTH * (1.0 - progress), 0.0))
            .constrain(false)
            .interactable(self.drawer_open)
            .show(context, |ui| {
                egui::Frame::new()
                    .fill(ux::sidebar())
                    .stroke(egui::Stroke::new(1.0_f32, ux::border()))
                    .inner_margin(egui::Margin::same(13))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(WIDTH - 28.0, screen.height() - 28.0));
                        ui.horizontal(|ui| {
                            ui.strong(desktop::TITLE);
                            if ui.small_button("Fechar").clicked() {
                                self.drawer_locked = false;
                                self.drawer_open = false;
                            }
                        });
                        ui.add_space(14.0);
                        for tab in [
                            mice::Tab::Overview,
                            mice::Tab::Keyboard,
                            mice::Tab::Delux,
                            mice::Tab::Settings,
                        ] {
                            let active = tab == self.device_tab;
                            if ui
                                .add_sized(
                                    [WIDTH - 28.0, 40.0],
                                    egui::Button::new(tab.label())
                                        .selected(active)
                                        .frame(active),
                                )
                                .clicked()
                            {
                                next = Some(tab);
                            }
                        }
                        if self.has_tray() {
                            ui.add_space(14.0);
                            ui.separator();
                            hide = ui.button("Enviar à bandeja").clicked();
                        }
                    });
            });
        if let Some(tab) = next {
            self.navigate(tab, context);
        }
        if next.is_some() || hide {
            self.drawer_open = false;
            self.drawer_locked = false;
        }
        if hide {
            context.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn refresh_keyboard_page(&mut self) {
        if self.keyboard_present == Some(false) {
            return;
        }
        match self.keyboard_page {
            KeyboardPage::Performance => self.read_performance(),
            KeyboardPage::Lighting => self.read_lighting(),
            KeyboardPage::Remap => self.parity.refresh_remap(),
            _ => (),
        }
    }

    fn keyboard_navigation(&mut self, ui: &egui::Ui) {
        use KeyboardPage::*;
        let content = ui.max_rect();
        let context = ui.ctx();
        let top = content.top() - 18.0;
        let band = egui::Rect::from_min_max(
            egui::pos2(context.screen_rect().left(), top - 5.0),
            egui::pos2(context.screen_rect().right(), top + 14.0),
        );
        let (pointer, toggle, escape) = context.input(|input| {
            (
                input.pointer.hover_pos(),
                input.modifiers.alt && input.key_pressed(egui::Key::K),
                input.key_pressed(egui::Key::Escape),
            )
        });
        if toggle {
            self.keyboard_menu_pinned = !self.keyboard_menu_pinned;
        }
        if escape {
            self.keyboard_menu_pinned = false;
            self.keyboard_menu = None;
            return;
        }
        let hovered = pointer.is_some_and(|point| {
            band.contains(point)
                || self
                    .keyboard_menu
                    .is_some_and(|menu| menu.expand(4.0).contains(point))
        });
        if !hovered && !self.keyboard_menu_pinned {
            self.keyboard_menu = None;
            return;
        }
        let response = egui::Area::new(egui::Id::new("keyboard-hover-navigation"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(content.left(), top))
            .show(context, |ui| {
                ux::panel_frame()
                    .fill(ux::sidebar())
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 5],
                        blur: 12,
                        spread: 0,
                        color: Color32::from_black_alpha(180),
                    })
                    .show(ui, |ui| {
                        ui.set_width(content.width() - 30.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.strong("AJAZZ AK680 MAX");
                            ui.colored_label(
                                ux::muted(),
                                self.device_link(mice::Tab::Keyboard).label(),
                            );
                            if self.performance_loading && self.keyboard_page == Performance {
                                ui.spinner();
                                ui.colored_label(ux::muted(), "Lendo teclas…");
                            }
                        });
                        ui.add_enabled_ui(!self.parity.busy(), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (page, title) in [
                                    (Lighting, "Iluminação"),
                                    (Performance, "Desempenho"),
                                    (Profiles, "Perfis e atalhos"),
                                    (Device, "Outros ajustes"),
                                ] {
                                    if ux::section_button(
                                        ui,
                                        title,
                                        self.keyboard_page == page,
                                        ux::accent(),
                                    ) && self.keyboard_page != page
                                    {
                                        self.keyboard_page = page;
                                        self.refresh_keyboard_page();
                                    }
                                }
                            });
                        });
                    });
            });
        self.keyboard_menu = Some(response.response.rect);
    }

    fn keyboard_panel(&mut self, ui: &mut egui::Ui) {
        use KeyboardPage::*;
        if device_features::calibration_in_progress() {
            self.keyboard_page = Performance;
            self.performance_page = PerformancePage::Calibration;
        }
        self.keyboard_navigation(ui);
        if self.keyboard_page == Remap {
            let available = ui.available_height();
            let width = ui.available_width();
            let source_height = (available * 0.36).clamp(150.0, 277.0);
            self.keyboard_map(ui, source_height);
            ui.add_space(5.0);
            let target_height = (ui.available_height() - 151.0).max(116.0);
            ux::panel_frame()
                .inner_margin(egui::Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.set_width(width - 26.0);
                    self.parity
                        .remap(ui, target_height, self.keyboard_present != Some(false));
                });
            return;
        }
        if matches!(self.keyboard_page, Lighting | Profiles)
            && !self.status.is_empty()
            && self.status != "Leitura USB concluída."
        {
            ui.colored_label(
                if self.error {
                    Color32::LIGHT_RED
                } else {
                    ux::muted()
                },
                &self.status,
            );
        }
        egui::ScrollArea::vertical()
            .id_salt(("keyboard-editor", self.keyboard_page))
            .show(ui, |ui| {
                ui.add_space(8.0);
                let page = self.keyboard_page;
                if page == Performance {
                    self.performance_map_view(ui);
                    ui.add_space(8.0);
                } else if page == Lighting {
                    self.lighting_map(ui);
                    ui.add_space(10.0);
                } else if page == Advanced {
                    self.keyboard_map(ui, f32::INFINITY);
                    ui.add_space(10.0);
                }
                let width = ui.available_width();
                let present = self.keyboard_present != Some(false);
                if page == Macros {
                    self.parity.show(parity::Page::Macros, ui, present);
                } else {
                    ux::panel_frame().show(ui, |ui| {
                        ui.set_width(width - 38.0);
                        match page {
                            Lighting => self.rgb(ui),
                            Performance => self.performance(ui),
                            Device => {
                                ux::section_title(ui, "AJAZZ AK680 MAX RGB");
                                ui.label("Variante com fio · USB 0C45:80B2");
                                ui.hyperlink_to("Abrir configurador da AJAZZ", "https://ajazz.driveall.cn/");
                                ui.weak("Rapid Trigger, remapeamento, macros e teclas avançadas aguardam validação neste hub.");
                            }
                            Profiles => {
                                ux::section_title(ui, "Perfis rápidos");
                                self.mode_controls(ui);
                            }
                            _ => {
                                if let Some(editor) = page.editor() {
                                    self.parity.show(editor, ui, present);
                                }
                            }
                        }
                    });
                }
                if page == Profiles {
                    ui.add_space(8.0);
                    ux::panel_frame().show(ui, |ui| {
                        ui.set_width(width - 38.0);
                        self.profiles(ui);
                    });
                }
                ui.add_space(10.0);
            });
    }

    fn performance_map_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            let gap = 9.0;
            ui.spacing_mut().item_spacing.x = gap;
            let tools = 163.0;
            let width = ui.available_width() - tools - gap;
            ui.allocate_ui_with_layout(
                Vec2::new(width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(width);
                    self.keyboard_map(ui, 225.0);
                },
            );
            ux::panel_frame()
                .fill(ux::stage_surface())
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(tools - 22.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.spacing_mut().interact_size.y = 24.0;
                        let calibrating = self.performance_page == PerformancePage::Calibration;
                        if calibrating {
                            ui.strong("Leitura ao vivo");
                            ui.colored_label(
                                ux::muted(),
                                "Ative o teste abaixo para ver os valores nas teclas.",
                            );
                            return;
                        }
                        ui.strong("Seleção de teclas");
                        ui.checkbox(&mut self.multi_select, "Várias teclas");
                        if ui.button("Selecionar todas").clicked() {
                            self.multi_select = true;
                            self.selected_keys = settings::slots().into_iter().collect();
                        }
                        if ui.button("Inverter seleção").clicked() {
                            let previous = if self.multi_select {
                                std::mem::take(&mut self.selected_keys)
                            } else {
                                [self.key].into_iter().collect()
                            };
                            self.multi_select = true;
                            self.selected_keys = settings::slots()
                                .into_iter()
                                .filter(|key| !previous.contains(key))
                                .collect();
                            self.choose_selection_reference();
                        }
                        if ui.button("Limpar seleção").clicked() {
                            self.multi_select = true;
                            self.selected_keys.clear();
                        }
                        ui.separator();
                        ui.checkbox(&mut self.show_actuation, "Exibir atuação");
                    });
                });
        });
    }

    fn choose_selection_reference(&mut self) {
        if self.selected_keys.contains(&self.key) {
            return;
        }
        if let Some(&(key, label)) = ROWS
            .iter()
            .flat_map(|row| row.iter())
            .find(|(key, _)| self.selected_keys.contains(key))
        {
            self.key = key;
            self.label = label;
        }
    }

    fn lighting_map(&mut self, ui: &mut egui::Ui) {
        let custom = self.light.effect == 1;
        if self.keyboard_present != Some(false) {
            self.gallery_lighting.update(ui.ctx(), custom);
        }
        let draft = Lighting {
            effect: self.light.effect,
            brightness: self.light.brightness,
            speed: self.light.effect_speed,
            channels: self
                .current_light
                .filter(|_| self.light.channels() == self.light_saved.channels())
                .map_or(self.light.channels(), |light| light.channels),
        };
        let edits = self
            .key_light_drafts
            .map(|color| color.map(|rgb| self.light.channels_for(rgb)));
        let glow = self.gallery_lighting.draft_glow(ui.ctx(), draft, &edits);
        let width = ui.available_width();
        ux::panel_frame()
            .fill(ux::stage_surface())
            .inner_margin(egui::Margin::same(7))
            .show(ui, |ui| {
                ui.set_width(width - 16.0);
                let clicked = keymap::show(ui, &self.photos, 245.0, glow.as_ref(), |key| {
                    keymap::KeyStyle {
                        selected: if self.multi_select {
                            self.selected_keys.contains(&key)
                        } else {
                            self.key == key
                        },
                        ..Default::default()
                    }
                });
                if let Some((key, label)) = clicked {
                    self.key = key;
                    self.label = label;
                    if self.multi_select && !self.selected_keys.insert(key) {
                        self.selected_keys.remove(&key);
                        self.choose_selection_reference();
                    }
                    ui.ctx().request_repaint();
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .checkbox(&mut self.multi_select, "Selecionar várias teclas")
                        .changed()
                        && self.multi_select
                    {
                        self.selected_keys.clear();
                        self.selected_keys.insert(self.key);
                    }
                    if self.multi_select {
                        if ui.button("Selecionar todas").clicked() {
                            self.selected_keys = settings::slots().into_iter().collect();
                        }
                        if ui.button("Inverter seleção").clicked() {
                            self.selected_keys = settings::slots()
                                .into_iter()
                                .filter(|key| !self.selected_keys.contains(key))
                                .collect();
                            self.choose_selection_reference();
                        }
                        if ui.button("Limpar seleção").clicked() {
                            self.selected_keys.clear();
                        }
                        ui.colored_label(
                            ux::accent(),
                            format!("{} selecionadas", self.selected_keys.len()),
                        );
                    } else if custom {
                        ui.colored_label(ux::accent(), self.label);
                    }
                });
            });
    }

    fn keyboard_map(&mut self, ui: &mut egui::Ui, max_height: f32) {
        use KeyboardPage::*;
        let page = self.keyboard_page;
        let multi = page == Performance;
        let width = ui.available_width();
        ux::panel_frame()
            .fill(ux::stage_surface())
            .inner_margin(egui::Margin::same(7))
            .show(ui, |ui| {
                ui.set_width(width - 16.0);
                let calibration =
                    page == Performance && self.performance_page == PerformancePage::Calibration;
                let clicked = keymap::show(ui, &self.photos, max_height, None, |key| {
                    let measurement = if calibration {
                        self.parity.measurement(key)
                    } else {
                        None
                    };
                    let selected = match page.editor() {
                        Some(editor) => self.parity.map_selected(editor, key),
                        None if calibration => {
                            measurement.is_some_and(|(value, raw)| !raw && value > 0)
                        }
                        None if multi && self.multi_select => self.selected_keys.contains(&key),
                        None => key == self.key,
                    };
                    keymap::KeyStyle {
                        selected,
                        performance: (page == Performance && !calibration)
                            .then(|| self.performance_value(key))
                            .flatten(),
                        pending: page == Performance
                            && !calibration
                            && self.performance_drafts[key].is_some(),
                        show_actuation: self.show_actuation,
                        show_rapid: self.show_rapid,
                        measurement,
                    }
                });
                if let Some((key, label)) = clicked {
                    if let Some(editor) = page.editor() {
                        self.parity.select_physical(editor, key);
                    } else if !calibration {
                        let deselected = self.multi_select && !self.selected_keys.insert(key);
                        if deselected {
                            self.selected_keys.remove(&key);
                        }
                        if deselected && page == Performance {
                            self.choose_selection_reference();
                        } else if self.key != key {
                            self.key = key;
                            self.label = label;
                        }
                    }
                }
            });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("--remover-atalho") => desktop_shortcut::set_enabled(false)?,
        Some("--monitor-bateria") => battery::run()?,
        Some("--identificar-delux") => mice::identify_delux()?,
        Some("--baterias") => {
            for reading in battery::scan() {
                println!(
                    "{} · {} · {}",
                    reading.name,
                    reading.connection,
                    reading.status()
                );
            }
        }
        Some("--diagnostico") => {
            let board = Keyboard::connect()?;
            for (name, key) in [
                ("W", 17),
                ("A", 31),
                ("S", 32),
                ("D", 33),
                ("Ctrl esquerdo", 60),
            ] {
                println!("{name}: {:?}", board.read_key(key)?);
            }
            println!("Iluminação: {:?}", board.read_lighting()?);
            println!("RGB armazenado em W: {:?}", board.read_key_light(17)?);
        }
        argument => {
            let background = argument == Some("--bandeja");
            let Some(instance) = desktop::Instance::open(background)? else {
                return Ok(());
            };
            let icon = app_icon::load();
            let viewport = egui::ViewportBuilder::default()
                .with_icon(egui::IconData {
                    width: icon.width(),
                    height: icon.height(),
                    rgba: icon.into_raw(),
                })
                .with_decorations(false);
            if argument.is_none() {
                let theme = Store::open().0.get().zone_theme;
                eframe::run_native(
                    "HUB",
                    eframe::NativeOptions {
                        viewport: viewport
                            .with_inner_size([432.0, 206.0])
                            .with_resizable(false)
                            .with_taskbar(false),
                        centered: true,
                        ..Default::default()
                    },
                    Box::new(move |cc| {
                        presentation::square_window(cc);
                        Ok(Box::new(presentation::Splash::new(theme)))
                    }),
                )?;
                drop(instance);
                std::process::Command::new(std::env::current_exe()?)
                    .arg("--hub")
                    .spawn()?;
                return Ok(());
            }
            let monitor_error = if argument == Some("--sem-monitor") {
                None
            } else {
                desktop::start_battery_monitor()
                    .err()
                    .map(|err| err.to_string())
            };
            let options = eframe::NativeOptions {
                viewport: viewport
                    .with_inner_size(Vec2::new(1080.0, 690.0))
                    .with_min_inner_size(Vec2::new(900.0, 600.0)),
                centered: true,
                ..Default::default()
            };
            eframe::run_native(
                desktop::TITLE,
                options,
                Box::new(move |cc| Ok(Box::new(App::new(cc, background, monitor_error)))),
            )?;
        }
    }
    Ok(())
}
