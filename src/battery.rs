use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::mpsc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
const MOUSE_IDS: [&str; 2] = ["kysona-m600", "delux-m800"];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum Charge {
    Level { level: u8, charging: bool },
    Usb,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct MouseCharge {
    pub wired: bool,
    pub charge: Charge,
    pub stale: bool,
    #[serde(default)]
    pub measured_at: Option<u64>,
}

impl MouseCharge {
    pub fn detail(self) -> String {
        match self.charge {
            Charge::Level { charging, .. } if !self.stale && self.age() < 60 => if charging {
                "Leitura atual · carregando"
            } else {
                "Leitura atual"
            }
            .into(),
            Charge::Level { .. } if self.measured_at.is_none() => {
                "Última leitura disponível".into()
            }
            Charge::Level { .. } => {
                let minutes = self.age() / 60;
                if minutes == 0 {
                    "Última leitura há menos de 1 min".into()
                } else if minutes < 60 {
                    format!("Última leitura há {minutes} min")
                } else {
                    let hours = minutes / 60;
                    format!("Última leitura há {hours} h")
                }
            }
            Charge::Usb => "USB · porcentagem indisponível".into(),
            Charge::Unavailable => "Aguardando leitura da bateria".into(),
        }
    }

    fn age(self) -> u64 {
        self.measured_at
            .map_or(u64::MAX, |then| now().saturating_sub(then))
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
#[test]
fn old_mouse_reading_keeps_the_age_of_the_last_measurement() {
    let reading = MouseCharge {
        wired: false,
        charge: Charge::Level {
            level: 80,
            charging: false,
        },
        stale: true,
        measured_at: Some(now() - 185),
    };
    assert_eq!(reading.detail(), "Última leitura há 3 min");
    assert_eq!(
        MouseCharge {
            stale: false,
            measured_at: Some(now()),
            ..reading
        }
        .detail(),
        "Leitura atual"
    );
}

pub type MouseCharges = [Option<MouseCharge>; 2];

fn snapshot_path() -> std::path::PathBuf {
    std::env::temp_dir().join("Hub-AJAZZ-Delux-battery.json")
}

pub fn mouse_charges() -> MouseCharges {
    let path = if crate::desktop::original_battery_monitor_running() {
        std::env::temp_dir().join("MAD68-Rust-battery.json")
    } else {
        snapshot_path()
    };
    // Ignore a file left behind by a monitor that stopped publishing.
    let fresh = std::fs::metadata(&path)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| modified.elapsed().unwrap_or_default() < Duration::from_secs(45));
    if !fresh {
        return [None; 2];
    }
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn publish_mouse_charges(readings: &[Reading]) -> std::io::Result<()> {
    let snapshot: MouseCharges = MOUSE_IDS.map(|id| {
        readings
            .iter()
            .find(|reading| reading.id == id)
            .map(|reading| MouseCharge {
                wired: reading.connection == "Cabo USB",
                charge: reading.charge,
                stale: reading.stale,
                measured_at: reading.measured_at,
            })
    });
    let path = snapshot_path();
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, serde_json::to_vec(&snapshot)?)?;
    std::fs::rename(temporary, path)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub id: String,
    pub name: String,
    pub connection: &'static str,
    pub charge: Charge,
    pub stale: bool,
    pub measured_at: Option<u64>,
}

impl Reading {
    pub fn taskbar_stale(&self) -> bool {
        self.stale
            && self
                .measured_at
                .is_none_or(|timestamp| now().saturating_sub(timestamp) >= 45)
    }

    pub fn mouse(id: &str, name: &str, wired: bool, charge: Charge) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            connection: if wired {
                "Cabo USB"
            } else {
                "Receptor 2,4 GHz"
            },
            charge,
            stale: false,
            measured_at: matches!(charge, Charge::Level { .. }).then(now),
        }
    }

    pub fn status(&self) -> String {
        if self.stale
            && let Charge::Level { level, .. } = self.charge
        {
            return format!("{level}% · última leitura");
        }
        match self.charge {
            Charge::Level {
                level,
                charging: true,
            } => format!("{level}% · carregando"),
            Charge::Level {
                level,
                charging: false,
            } => format!("{level}%"),
            Charge::Usb => "Conectado por cabo · sem porcentagem".into(),
            Charge::Unavailable => "Sem leitura de bateria".into(),
        }
    }
}

pub fn scan() -> Vec<Reading> {
    crate::mice::batteries().unwrap_or_default()
}

pub struct Monitor {
    _stop: mpsc::Sender<()>,
    updates: mpsc::Receiver<Vec<Reading>>,
}

impl Monitor {
    pub fn start() -> std::io::Result<Self> {
        let (command, request) = mpsc::channel();
        let (publish, updates) = mpsc::channel();
        thread::Builder::new()
            .name("bateria-perifericos".into())
            .spawn(move || {
                let mut mice = Vec::new();
                let mut cache = HashMap::new();
                loop {
                    let retry = match crate::mice::batteries() {
                        Some(mut sample) => {
                            use Charge::{Level, Unavailable};
                            cache.retain(|id, _| sample.iter().any(|reading| &reading.id == id));
                            for reading in &mut sample {
                                if matches!(reading.charge, Level { .. }) {
                                    cache.insert(
                                        reading.id.clone(),
                                        (reading.connection, reading.charge, reading.measured_at),
                                    );
                                } else if reading.charge == Unavailable
                                    && let Some(&(connection, charge, measured_at)) =
                                        cache.get(&reading.id)
                                    && connection == reading.connection
                                {
                                    reading.charge = charge;
                                    reading.stale = true;
                                    reading.measured_at = measured_at;
                                } else {
                                    cache.remove(&reading.id);
                                }
                            }
                            mice = sample;
                            false
                        }
                        None => true,
                    };
                    let readings = mice.clone();
                    if publish.send(readings).is_err() {
                        break;
                    }
                    let seconds = if retry { 2 } else { 20 };
                    if matches!(
                        request.recv_timeout(Duration::from_secs(seconds)),
                        Err(mpsc::RecvTimeoutError::Disconnected)
                    ) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            _stop: command,
            updates,
        })
    }
}

pub fn run() -> std::io::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, WM_QUIT,
    };
    let Some(_instance) = crate::desktop::Instance::exclusive(crate::desktop::BATTERY_INSTANCE)?
    else {
        return Ok(());
    };
    unsafe {
        use windows_sys::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
        };
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let monitor = Monitor::start()?;
    let mut strip = crate::taskbar_battery::Strip::default();
    let mut readings = complete(Vec::new());
    let mut message = MSG::default();
    loop {
        while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if message.message == WM_QUIT {
                return Ok(());
            }
            unsafe {
                DispatchMessageW(&message);
            }
        }
        if crate::desktop::original_battery_monitor_running() {
            strip = crate::taskbar_battery::Strip::default();
        } else {
            strip.update(&readings);
        }
        match monitor.updates.recv_timeout(Duration::from_millis(200)) {
            Ok(update) => {
                let _ = publish_mouse_charges(&update);
                readings = complete(update);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => (),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(std::io::Error::other("O leitor de bateria foi encerrado."));
            }
        }
    }
}

fn complete(mut readings: Vec<Reading>) -> Vec<Reading> {
    for (position, (id, name)) in [("delux-m800", "Delux M800DB")].into_iter().enumerate() {
        if !readings.iter().any(|reading| reading.id == id) {
            readings.insert(
                position,
                Reading {
                    id: id.into(),
                    name: name.into(),
                    connection: "Desconectado",
                    charge: Charge::Unavailable,
                    stale: false,
                    measured_at: None,
                },
            );
        }
    }
    readings
}
