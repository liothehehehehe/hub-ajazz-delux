use crate::{
    keyboard::{Keyboard, Lighting, Performance},
    settings::{self, Profile, Store},
    tray_menu::{self, Action},
};
use eframe::egui;
use std::{
    collections::HashSet,
    io,
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE, POINT,
    },
    System::{
        Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
            RegSetKeyValueW,
        },
        Threading::CreateMutexW,
    },
    UI::{
        Input::KeyboardAndMouse::{
            MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
        },
        WindowsAndMessaging::{
            DispatchMessageW, FindWindowW, MSG, PM_REMOVE, PeekMessageW, SW_RESTORE,
            SetForegroundWindow, ShowWindow, WM_HOTKEY,
        },
    },
};

pub const TITLE: &str = "Hub AJAZZ + Delux";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "Hub-AJAZZ-Delux";
const STARTUP_ARGUMENT: &str = "--hub";
pub const BATTERY_INSTANCE: &str = "Local\\Hub-AJAZZ-Delux-Battery";

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

fn restore_window() {
    let window = unsafe { FindWindowW(std::ptr::null(), wide(TITLE).as_ptr()) };
    if !window.is_null() {
        unsafe {
            ShowWindow(window, SW_RESTORE);
            SetForegroundWindow(window);
        }
    }
}

pub struct Instance(HANDLE);

impl Instance {
    pub fn open(background: bool) -> io::Result<Option<Self>> {
        let instance = Self::exclusive("Local\\Hub-AJAZZ-Delux-Configurator")?;
        if !background && instance.is_none() {
            restore_window();
        }
        Ok(instance)
    }

    pub fn exclusive(name: &str) -> io::Result<Option<Self>> {
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide(name).as_ptr()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                CloseHandle(handle);
            }
            return Ok(None);
        }
        Ok(Some(Self(handle)))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn startup_command(argument: &str) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let path = std::env::current_exe()?;
    Ok([u16::from(b'"')]
        .into_iter()
        .chain(path.as_os_str().encode_wide())
        .chain(wide(&format!("\" {argument}")))
        .collect())
}

pub fn startup_enabled() -> bool {
    startup_argument_matches(STARTUP_ARGUMENT) || startup_argument_matches("--bandeja")
}

fn startup_argument_matches(argument: &str) -> bool {
    let Ok(command) = startup_command(argument) else {
        return false;
    };
    let mut actual = vec![0u16; command.len()];
    let mut size = (actual.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide(RUN_NAME).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            actual.as_mut_ptr().cast(),
            &mut size,
        )
    };
    status == 0 && actual == command
}

pub fn set_startup(enabled: bool) -> io::Result<()> {
    set_run_entry(RUN_NAME, STARTUP_ARGUMENT, enabled)
}

pub fn original_battery_monitor_running() -> bool {
    use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let name = wide(r"Local\MAD68-Rust-Battery");
    let handle = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr()) };
    if handle.is_null() {
        return false;
    }
    unsafe { CloseHandle(handle) };
    true
}

pub fn start_battery_monitor() -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE,
    };
    let handle = unsafe {
        OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE,
            0,
            wide(BATTERY_INSTANCE).as_ptr(),
        )
    };
    if handle.is_null() {
        std::process::Command::new(std::env::current_exe()?)
            .arg("--monitor-bateria")
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
    } else {
        unsafe {
            CloseHandle(handle);
        }
    }
    set_run_entry("Hub-AJAZZ-Delux-Bateria", "--monitor-bateria", true)
}

fn set_run_entry(entry: &str, argument: &str, enabled: bool) -> io::Result<()> {
    let key = wide(RUN_KEY);
    let name = wide(entry);
    let status = if enabled {
        let command = startup_command(argument)?;
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
    };
    if status == 0 || (!enabled && status == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Shortcut {
    modifiers: u32,
    key: u32,
}

impl Shortcut {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('+').map(|part| part.trim().to_ascii_uppercase());
        let key = parts.next_back()?;
        let mut modifiers = 0;
        for part in parts {
            let bit = match part.as_str() {
                "CTRL" => MOD_CONTROL,
                "ALT" => MOD_ALT,
                "SHIFT" => MOD_SHIFT,
                _ => return None,
            };
            if modifiers & bit != 0 {
                return None;
            }
            modifiers |= bit;
        }
        if modifiers == 0 {
            return None;
        }
        let key = match key.as_bytes() {
            [c @ (b'A'..=b'Z' | b'0'..=b'9')] => u32::from(*c),
            [b'F', ..] => {
                0x6f + key[1..]
                    .parse::<u32>()
                    .ok()
                    .filter(|key| (1..=24).contains(key))?
            }
            _ => match key.as_str() {
                "SPACE" | "ESPAÇO" => 0x20,
                "LEFT" | "ESQ" => 0x25,
                "UP" | "CIMA" => 0x26,
                "RIGHT" | "DIR" => 0x27,
                "DOWN" | "BAIXO" => 0x28,
                "HOME" => 0x24,
                "END" => 0x23,
                "PGUP" => 0x21,
                "PGDN" => 0x22,
                _ => return None,
            },
        };
        Some(Self { modifiers, key })
    }
}

#[derive(Clone)]
struct Binding {
    profile: u64,
    label: String,
    shortcut: Shortcut,
}

fn bindings(profiles: &[Profile]) -> io::Result<Vec<Binding>> {
    let mut used = HashSet::new();
    profiles
        .iter()
        .filter(|p| !p.bind.trim().is_empty())
        .map(|profile| {
            let shortcut = Shortcut::parse(&profile.bind)
                .ok_or_else(|| io::Error::other(format!("Atalho inválido: {}.", profile.bind)))?;
            if !used.insert(shortcut) {
                return Err(io::Error::other(format!(
                    "Atalho repetido: {}.",
                    profile.bind
                )));
            }
            Ok(Binding {
                profile: profile.id,
                label: profile.bind.clone(),
                shortcut,
            })
        })
        .collect()
}

fn register(bindings: &[Binding]) -> io::Result<()> {
    for (index, binding) in bindings.iter().enumerate() {
        let key = binding.shortcut;
        if unsafe {
            RegisterHotKey(
                std::ptr::null_mut(),
                index as i32 + 1,
                key.modifiers | MOD_NOREPEAT,
                key.key,
            )
        } == 0
        {
            unregister(index);
            return Err(io::Error::other(format!(
                "O Windows não liberou {}.",
                binding.label
            )));
        }
    }
    Ok(())
}

fn unregister(count: usize) {
    for id in 1..=count {
        unsafe {
            UnregisterHotKey(std::ptr::null_mut(), id as i32);
        }
    }
}

enum Command {
    Apply(u64),
    NotifyProfile(u64),
    ReadPerformance,
    Configure(Vec<Binding>, Sender<io::Result<()>>),
    Stop,
}

pub enum Event {
    Applied(u64, Vec<Performance>, String),
    PerformanceRead(Result<Vec<Performance>, String>),
    WhiteRestored(Lighting),
    KeyboardPresence(bool),
    MouseStatus([Option<bool>; 2], crate::battery::MouseCharges),
    Show(Option<crate::mice::Tab>),
    Exit,
    Status(String, bool),
}

pub struct Desktop {
    commands: Sender<Command>,
    events: Receiver<Event>,
    worker: Option<JoinHandle<()>>,
    pub tray: bool,
    pub warning: Option<String>,
}

impl Desktop {
    pub fn start(context: egui::Context, store: Store) -> io::Result<Self> {
        let (commands, requests) = mpsc::channel();
        let (messages, events) = mpsc::channel();
        let (ready, initialized) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("mad68-desktop".into())
            .spawn(move || {
                let publish = |event| {
                    if messages.send(event).is_ok() {
                        context.request_repaint();
                    }
                };
                let tray = make_tray();
                let menu = tray_menu::Menu::new();
                let mut notice = tray_menu::Notice::new();
                let mut registered = Vec::new();
                let warning = bindings(&store.get().profiles)
                    .and_then(|next| {
                        register(&next)?;
                        registered = next;
                        Ok(())
                    })
                    .err()
                    .map(|e| e.to_string());
                if ready
                    .send((
                        tray.is_ok(),
                        warning.or_else(|| tray.as_ref().err().map(ToString::to_string)),
                    ))
                    .is_err()
                {
                    unregister(registered.len());
                    return;
                }
                let current = store.get();
                let mut restore = RestoreMonitor {
                    monitoring: current.restore_profile || current.restore_white,
                    ..Default::default()
                };
                let mut next_poll = Instant::now();
                let mut next_mouse_poll = next_poll;
                let mut mouse_status = None;
                let mut message = MSG::default();
                loop {
                    if let Some(notice) = &mut notice {
                        notice.tick();
                    }
                    let mut mode = None;
                    while unsafe {
                        PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE)
                    } != 0
                    {
                        if message.message == WM_HOTKEY {
                            mode = registered
                                .get(message.wParam.saturating_sub(1))
                                .map(|b| b.profile);
                        } else {
                            unsafe {
                                DispatchMessageW(&message);
                            }
                        }
                    }
                    if let Some(action) = menu.as_ref().and_then(tray_menu::Menu::take_action) {
                        match action {
                            Action::Open(tab) => {
                                restore_window();
                                publish(Event::Show(Some(tab)));
                            }
                            Action::Profile(id) => mode = Some(id),
                            Action::Exit => {
                                restore_window();
                                publish(Event::Exit);
                            }
                        }
                    }
                    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                        if let TrayIconEvent::Click {
                            button,
                            button_state: MouseButtonState::Up,
                            position,
                            ..
                        } = event
                        {
                            match button {
                                MouseButton::Left => {
                                    restore_window();
                                    publish(Event::Show(None));
                                }
                                MouseButton::Right => {
                                    if let Some(menu) = &menu {
                                        menu.show(
                                            POINT {
                                                x: position.x as i32,
                                                y: position.y as i32,
                                            },
                                            &store.get().profiles,
                                        );
                                    }
                                }
                                _ => (),
                            }
                        }
                    }
                    if let Some(id) = mode
                        && apply(&store, id, &publish)
                    {
                        show_profile_notice(&store, &mut notice, id);
                    }
                    if Instant::now() >= next_poll {
                        next_poll = Instant::now() + Duration::from_millis(300);
                        restore.poll(&store, &publish);
                    }
                    if Instant::now() >= next_mouse_poll {
                        next_mouse_poll = Instant::now() + Duration::from_secs(2);
                        if let Some(connections) = crate::mice::connections() {
                            let charges = crate::battery::mouse_charges();
                            let update = (connections, charges);
                            if mouse_status != Some(update) {
                                mouse_status = Some(update);
                                publish(Event::MouseStatus(connections, charges));
                            }
                        }
                    }
                    match requests.recv_timeout(Duration::from_millis(30)) {
                        Ok(Command::Apply(id)) => {
                            if apply(&store, id, &publish) {
                                show_profile_notice(&store, &mut notice, id);
                            }
                        }
                        Ok(Command::NotifyProfile(id)) => {
                            show_profile_notice(&store, &mut notice, id)
                        }
                        Ok(Command::ReadPerformance) => {
                            let values = Keyboard::connect()
                                .and_then(|board| board.read_keys(&settings::slots()))
                                .map_err(|error| error.to_string());
                            publish(Event::PerformanceRead(values));
                        }
                        Ok(Command::Configure(next, reply)) => {
                            unregister(registered.len());
                            let result = register(&next);
                            if result.is_ok() {
                                registered = next;
                            } else if register(&registered).is_err() {
                                registered.clear();
                            }
                            let _ = reply.send(result);
                        }
                        Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
                unregister(registered.len());
            })?;
        let (tray, warning) = initialized.recv().map_err(io::Error::other)?;
        Ok(Self {
            commands,
            events,
            worker: Some(worker),
            tray,
            warning,
        })
    }

    pub fn apply(&self, id: u64) {
        let _ = self.commands.send(Command::Apply(id));
    }

    pub fn notify_profile(&self, id: u64) {
        let _ = self.commands.send(Command::NotifyProfile(id));
    }

    pub fn read_performance(&self) -> bool {
        self.commands.send(Command::ReadPerformance).is_ok()
    }

    pub fn configure(&self, profiles: &[Profile]) -> io::Result<()> {
        let (send, receive) = mpsc::channel();
        self.commands
            .send(Command::Configure(bindings(profiles)?, send))
            .map_err(io::Error::other)?;
        receive.recv().map_err(io::Error::other)?
    }

    pub fn next(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
struct RestoreMonitor {
    monitoring: bool,
    connected: bool,
    observed: Option<bool>,
    attempts: u8,
    pending_profile: bool,
    pending_white: bool,
}

impl RestoreMonitor {
    fn poll(&mut self, store: &Store, publish: &impl Fn(Event)) {
        let settings = store.get();
        let present = Keyboard::is_present();
        let reconnecting = self.observed == Some(false) && present == Some(true);
        if let Some(present) = present
            && self.observed != Some(present)
        {
            self.observed = Some(present);
            publish(Event::KeyboardPresence(present));
        }
        if !settings.restore_profile && !settings.restore_white {
            self.monitoring = false;
            self.attempts = 0;
            return;
        }
        let Some(present) = present else {
            return;
        };
        if self.monitoring && present && !self.connected {
            self.attempts = 6;
            self.pending_profile = settings.restore_profile;
            self.pending_white = settings.restore_white && reconnecting;
        }
        self.monitoring = true;
        self.connected = present;

        if !present || self.attempts == 0 {
            return;
        }
        self.pending_profile &= settings.restore_profile;
        self.pending_white &= settings.restore_white;
        if self.pending_profile {
            self.pending_profile = settings
                .last_profile
                .is_some_and(|id| !apply(store, id, publish));
        }
        if self.pending_white {
            match Keyboard::connect().and_then(|board| board.apply_calibrated_white()) {
                Ok(light) => {
                    self.pending_white = false;
                    publish(Event::WhiteRestored(light));
                }
                Err(error) => publish(Event::Status(error.to_string(), true)),
            }
        }
        if self.pending_profile || self.pending_white {
            self.attempts -= 1;
        } else {
            self.attempts = 0;
        }
    }
}

fn show_profile_notice(store: &Store, notice: &mut Option<tray_menu::Notice>, id: u64) {
    if let Some(notice) = notice
        && let Some(profile) = store.get().profile(id)
    {
        notice.profile(&profile.name);
    }
}

fn apply(store: &Store, id: u64, publish: &impl Fn(Event)) -> bool {
    let snapshot = store.get();
    let Some(profile) = snapshot.profile(id) else {
        return true;
    };
    let result = Keyboard::connect()
        .and_then(|board| board.apply_mode(&settings::slots(), |key, _| profile.keys[key]));
    match result {
        Ok(values) => {
            publish(Event::Applied(
                id,
                values,
                format!("{} · confirmado nas 68 teclas.", profile.name),
            ));
            if snapshot.last_profile != Some(id)
                && let Err(error) = store.update(|config| config.last_profile = Some(id))
            {
                publish(Event::Status(
                    format!("Modo aplicado. Falha ao salvar o último modo. {error}"),
                    true,
                ));
            }
            true
        }
        Err(error) => {
            publish(Event::Status(error.to_string(), true));
            false
        }
    }
}

fn make_tray() -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let icon = image::imageops::resize(
        &crate::app_icon::load(),
        32,
        32,
        image::imageops::FilterType::Lanczos3,
    );
    Ok(TrayIconBuilder::new()
        .with_icon(Icon::from_rgba(icon.into_raw(), 32, 32)?)
        .with_tooltip("Hub AJAZZ + Delux")
        .with_menu_on_left_click(false)
        .with_menu_on_right_click(false)
        .build()?)
}
