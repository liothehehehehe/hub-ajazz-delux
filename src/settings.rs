use crate::{ROWS, keyboard::Performance};
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone, Deserialize, Serialize)]
pub struct Profile {
    pub id: u64,
    pub name: String,
    pub bind: String,
    pub keys: Vec<Performance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<Arc<crate::official_profile::DeviceProfile>>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub profiles: Vec<Profile>,
    pub last_profile: Option<u64>,
    pub restore_profile: bool,
    pub restore_white: bool,
    pub zone_theme: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let standard = Performance {
            actuation: 200,
            rapid: false,
            press: 100,
            release: 100,
        };
        let mut valorant = vec![standard; 75];
        for key in [17, 31, 32, 33] {
            valorant[key] = Performance {
                actuation: 50,
                rapid: false,
                press: 20,
                release: 20,
            };
        }
        valorant[60].actuation = 100;
        Self {
            profiles: vec![
                Profile {
                    id: 1,
                    name: "Digitação".into(),
                    bind: "Ctrl+Alt+F6".into(),
                    device: None,
                    keys: vec![standard; 75],
                },
                Profile {
                    id: 2,
                    name: "1,00 mm".into(),
                    bind: "Ctrl+Alt+F7".into(),
                    device: None,
                    keys: vec![
                        Performance {
                            actuation: 100,
                            ..standard
                        };
                        75
                    ],
                },
                Profile {
                    id: 3,
                    name: "Valorant".into(),
                    bind: "Ctrl+Alt+F8".into(),
                    device: None,
                    keys: valorant,
                },
            ],
            last_profile: Some(3),
            restore_profile: false,
            restore_white: false,
            zone_theme: false,
        }
    }
}

#[derive(Deserialize, Serialize)]
struct ProfileFile {
    format: String,
    profile: Profile,
}

pub fn export_profile(profile: &Profile, path: &std::path::Path) -> io::Result<()> {
    use std::io::Write;
    let document = ProfileFile {
        format: "AK680-MAX-Perfil-1".into(),
        profile: profile.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&document)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(&bytes)
}

pub fn import_profile(path: &std::path::Path) -> io::Result<Profile> {
    use std::io::Read;
    let mut bytes = Vec::new();
    let limit = crate::official_profile::MAX_FILE_SIZE;
    fs::File::open(path)?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other(
            "O arquivo de perfil ultrapassa o tamanho suportado.",
        ));
    }
    let document: ProfileFile = serde_json::from_slice(&bytes).map_err(|error| {
        io::Error::other(format!("O arquivo não é um perfil válido do app. {error}"))
    })?;
    if document.format != "AK680-MAX-Perfil-1"
        || document.profile.keys.len() != 75
        || document.profile.name.trim().is_empty()
        || document.profile.device.is_some()
        || document
            .profile
            .keys
            .iter()
            .any(|key| !key.valid() || key.rapid)
    {
        return Err(io::Error::other(
            "O formato ou os valores do perfil não são compatíveis.",
        ));
    }
    if let Some(device) = &document.profile.device {
        device.validate()?;
    }
    Ok(document.profile)
}

pub fn slots() -> Vec<usize> {
    ROWS.into_iter().flatten().map(|&(key, _)| key).collect()
}

impl Settings {
    pub fn profile(&self, id: u64) -> Option<&Profile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }

    fn validate(&self) -> io::Result<()> {
        let mut ids = std::collections::HashSet::new();
        if self.profiles.is_empty()
            || self.profiles.iter().any(|p| {
                !ids.insert(p.id)
                    || p.name.trim().is_empty()
                    || p.keys.len() != 75
                    || p.keys.iter().any(|k| !k.valid())
            })
        {
            return Err(io::Error::other(
                "Confira os nomes, as teclas e os valores dos perfis.",
            ));
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Store {
    path: PathBuf,
    state: Arc<Mutex<Settings>>,
}

impl Store {
    pub fn open() -> (Self, Option<String>) {
        let path = config_path().expect("caminho do executável");
        let loaded = (|| {
            let settings: Settings = serde_json::from_slice(&fs::read(&path)?)?;
            settings.validate()?;
            for device in settings
                .profiles
                .iter()
                .filter_map(|profile| profile.device.as_ref())
            {
                device.validate()?;
            }
            Ok::<_, io::Error>(settings)
        })();
        let (settings, error) = match loaded {
            Ok(settings) => (settings, None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Settings::default(), None),
            Err(error) => (
                Settings::default(),
                Some(format!("Falha ao ler AK680-MAX-config.json. {error}")),
            ),
        };
        (
            Self {
                path,
                state: Arc::new(Mutex::new(settings)),
            },
            error,
        )
    }

    pub fn get(&self) -> Settings {
        self.state.lock().unwrap().clone()
    }

    pub fn update(&self, edit: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut state = self.state.lock().unwrap();
        let mut next = state.clone();
        edit(&mut next);
        next.validate()?;
        for device in next
            .profiles
            .iter()
            .filter_map(|profile| profile.device.as_ref())
        {
            device.validate()?;
        }
        let temporary = self.path.with_extension("json.tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(&next)?)?;
        fs::rename(temporary, &self.path)?;
        *state = next;
        Ok(())
    }
}

fn config_path() -> io::Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name("AK680-MAX-config.json"))
}
