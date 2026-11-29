use crate::{
    device_features::{ADVANCED_SLOTS, DksAction, EFFECTS, HoldClick, Pair, PerformanceOptions},
    keyboard::{Keyboard, Lighting, Performance, Result},
    settings::{Profile, slots},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::BTreeMap, io};

const COMPONENT: &str = "duck-bread-keyboard";
const MATRIX: usize = 75;
pub const MAX_FILE_SIZE: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct DeviceProfile {
    pub layers: Vec<Vec<u16>>,
    pub macros: Vec<Vec<u8>>,
    pub options: PerformanceOptions,
    pub lighting: Lighting,
    pub colors: Vec<[u8; 3]>,
    pub hold: BTreeMap<u8, HoldClick>,
    pub dks: BTreeMap<u8, [DksAction; 4]>,
    pub pairs: BTreeMap<u8, Pair>,
    #[serde(default)]
    pub switch_types: Vec<u8>,
}

impl DeviceProfile {
    pub fn validate(&self) -> io::Result<()> {
        let used = slots();
        if self.layers.len() != 4
            || self.layers.iter().any(|layer| layer.len() != MATRIX)
            || self.colors.len() != MATRIX
            || (!self.switch_types.is_empty() && self.switch_types.len() != MATRIX)
            || self.macros.len() != 16
            || self.macros.iter().map(|slot| slot.len() + 1).sum::<usize>() > 8192
            || self.options.dead_zone.iter().any(|&value| value > 50)
            || self.options.flags[1..].iter().any(|&value| value > 1)
            || self.options.bottom_optimize > 1
            || self.lighting.brightness > 210
            || !EFFECTS
                .iter()
                .any(|&(id, _, _, _)| id == self.lighting.effect)
            || self.hold.keys().any(|&i| i >= ADVANCED_SLOTS * 2)
            || self.dks.keys().any(|&i| i >= ADVANCED_SLOTS)
            || self.pairs.iter().any(|(&i, pair)| {
                i >= ADVANCED_SLOTS
                    || pair.mode > 6
                    || pair.layer > 3
                    || (pair.mode != 0
                        && (pair.first == pair.second
                            || !used.contains(&pair.first)
                            || !used.contains(&pair.second)))
            })
        {
            return Err(invalid(
                "O perfil não corresponde às dimensões ou aos valores do MAD68 HE RGB.",
            ));
        }
        for bytes in &self.macros {
            crate::macros::validate_encoded_macro(bytes).map_err(|e| invalid(e.to_string()))?;
        }
        Ok(())
    }

    pub fn apply(&self, board: &Keyboard, keys: &[Performance]) -> Result<()> {
        self.validate()?;
        let used = slots();
        if keys.len() != MATRIX || used.iter().any(|&key| !keys[key].valid()) {
            return Err("O perfil não contém um ajuste válido para as 68 teclas.".into());
        }
        if crate::device_features::calibration_in_progress() {
            return Err("Conclua a calibração antes de aplicar um perfil completo.".into());
        }

        // Preflight the bank before changing any other persistent settings.
        let macros = board.prepare_macros(&self.macros)?;
        board.commit_macros(macros)?;

        // The device may change actuation when a pair is assigned. Apply travel last.
        for (&index, &setting) in &self.hold {
            if board.read_hold_click(index)? != setting {
                board.write_hold_click(index, setting)?;
            }
        }
        for (&index, &setting) in &self.dks {
            if board.read_dks(index)? != setting {
                board.write_dks(index, setting)?;
            }
        }
        for (&index, &setting) in &self.pairs {
            if board.read_pair(index)? != setting {
                board.write_pair(index, setting)?;
            }
        }
        for (layer, mapping) in self.layers.iter().enumerate() {
            for &key in &used {
                board.remap(layer as u8, key, mapping[key])?;
            }
        }
        if board.read_options()?.dead_zone != self.options.dead_zone {
            board.set_dead_zones(self.options.dead_zone)?;
        }
        board.set_performance_flags(self.options)?;
        board.apply_mode(&used, |key, _| keys[key])?;

        // The export contains the site's RGB values, which the hardware can
        // transform again when a different profile is applied.
        let mut lights_changed = false;
        for &key in &used {
            if board.read_key_light(key)? != self.colors[key] {
                board.write_key_light(key, self.colors[key])?;
                lights_changed = true;
            }
        }
        if board.read_lighting()? != self.lighting {
            board.light_effect(self.lighting)?;
            lights_changed = true;
        }
        if lights_changed {
            board.save_lighting()?;
        }
        Ok(())
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn json<T: DeserializeOwned>(data: &[u8]) -> io::Result<T> {
    serde_json::from_slice(data)
        .map_err(|error| invalid(format!("Formato de perfil inválido. {error}")))
}

fn unpack<T: DeserializeOwned>(encoded: &str) -> io::Result<T> {
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| invalid("O perfil contém Base64 inválido."))?;
    json(&bytes)
}

#[derive(Deserialize)]
struct Envelope {
    name: String,
    component: String,
    data: String,
}

#[derive(Deserialize)]
struct Export {
    data: BrowserProfile,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserProfile {
    protocol_version: Version,
    bottom_optimize_switch: u8,
    light_info: BrowserLight,
    feature: BrowserFlags,
    game_mode_switch: Option<GameMode>,
    dead_band: Zone,
    custom_lamplight: Vec<Vec<[u8; 3]>>,
    mix_axles: Vec<Vec<SwitchType>>,
    tog_ths: Vec<Vec<Point>>,
    rt_keys: Vec<Vec<Trigger>>,
    macro_list: Vec<Vec<MacroPacket>>,
    keyboard_action: Vec<Vec<Vec<KeyCode>>>,
    advanced_action: Actions,
}

#[derive(Deserialize)]
struct Version {
    version: String,
}

#[derive(Deserialize)]
struct Zone {
    top: f64,
    bottom: f64,
}

#[derive(Deserialize)]
struct GameMode {
    mode: u8,
}

#[derive(Deserialize)]
struct BrowserLight {
    effect: u8,
    speed: u8,
    brightness: u8,
    color: Color,
}

#[derive(Deserialize)]
struct Color {
    r: u8,
    g: u8,
    b: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserFlags {
    rgb_area: u8,
    wasd_switch: u8,
    mac_switch: u8,
    win_lock: u8,
    #[serde(rename = "nKroSwitch")]
    nkro: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SwitchType {
    key_type: u8,
}

#[derive(Deserialize)]
struct Point {
    row: usize,
    col: usize,
    apc: f64,
}

#[derive(Deserialize)]
struct Trigger {
    row: usize,
    col: usize,
    on: u8,
    press: f64,
    release: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyCode {
    key_class: u8,
    key_id: u8,
}

#[derive(Deserialize)]
struct MacroPacket {
    length: usize,
    data: Vec<u8>,
}

#[derive(Deserialize)]
struct Raw {
    raw: Vec<u8>,
    #[serde(default)]
    offset: usize,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Actions {
    tap_dance_actions: BTreeMap<u8, Raw>,
    dks_actions: BTreeMap<u8, [Raw; 4]>,
    rs_actions: BTreeMap<u8, Raw>,
}

fn mm(value: f64) -> io::Result<u16> {
    let scaled = (value * 100.0).round();
    if !scaled.is_finite() || !(0.0..=f64::from(u16::MAX)).contains(&scaled) {
        return Err(invalid("O perfil possui uma medida de percurso inválida."));
    }
    Ok(scaled as u16)
}

fn matrix<T>(rows: &[Vec<T>]) -> io::Result<impl Iterator<Item = (usize, &T)>> {
    // The site's block reads round up to whole USB reports. The export can
    // contain additional rows from the final report outside the 5 × 15 matrix.
    if !(5..=7).contains(&rows.len())
        || rows[..5].iter().any(|row| !matches!(row.len(), 15 | 16))
        || rows[5..].iter().any(|row| row.is_empty() || row.len() > 15)
    {
        return Err(invalid("Era esperada uma matriz de 5 × 15 do MAD68."));
    }
    Ok(rows[..5]
        .iter()
        .flat_map(|row| row.iter().take(15))
        .enumerate())
}

fn be(data: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([data[offset], data[offset + 1]])
}

impl BrowserProfile {
    fn into_profile(self, name: String) -> io::Result<Profile> {
        if self.protocol_version.version != "1.06" || name.trim().is_empty() {
            return Err(invalid(
                "Este importador foi verificado para perfis do MAD68 HE RGB com firmware 1.06.",
            ));
        }
        let used = slots();
        let mut keys = vec![
            Performance {
                actuation: 200,
                rapid: false,
                press: 100,
                release: 100
            };
            MATRIX
        ];
        for ((index, point), (_, trigger)) in matrix(&self.tog_ths)?.zip(matrix(&self.rt_keys)?) {
            if !used.contains(&index) {
                continue;
            }
            let position = (index / 15, index % 15);
            // The website's buffer reader can omit coordinates for bulk entries.
            // When coordinates are present, they must match this matrix.
            let point_position = (point.row, point.col);
            let trigger_position = (trigger.row, trigger.col);
            if (point_position != (0, 0) && point_position != position)
                || (trigger_position != (0, 0) && trigger_position != position)
                || trigger.on > 1
            {
                return Err(invalid(
                    "As posições de atuação e disparo rápido não coincidem.",
                ));
            }
            let value = Performance {
                actuation: mm(point.apc)?,
                rapid: trigger.on != 0,
                press: mm(trigger.press)?,
                release: mm(trigger.release)?,
            };
            if !value.valid() {
                return Err(invalid(
                    "O perfil possui um ajuste fora do intervalo do MAD68.",
                ));
            }
            keys[index] = value;
        }

        let mut layers = Vec::new();
        if self.keyboard_action.len() != 4
            && !(self.keyboard_action.len() == 5 && self.keyboard_action[4].len() < 5)
        {
            return Err(invalid("O arquivo não contém as quatro camadas do MAD68."));
        }
        for layer in self.keyboard_action.into_iter().take(4) {
            layers.push(
                matrix(&layer)?
                    .map(|(_, action)| u16::from_be_bytes([action.key_class, action.key_id]))
                    .collect(),
            );
        }
        let mut macros = Vec::new();
        for slot in self.macro_list {
            let mut bytes = Vec::new();
            for entry in slot {
                if entry.length != entry.data.len() || !(1..=4).contains(&entry.length) {
                    return Err(invalid("O arquivo contém uma ação de macro inválida."));
                }
                bytes.extend(entry.data);
            }
            macros.push(bytes);
        }

        let mut hold = BTreeMap::new();
        for (index, record) in self.advanced_action.tap_dance_actions {
            let bytes = &record.raw;
            if bytes.len() < 10 || bytes[3] != index {
                return Err(invalid(
                    "Uma associação de toque ou alternância está inválida.",
                ));
            }
            hold.insert(
                index,
                HoldClick {
                    tap: be(bytes, 4),
                    hold: be(bytes, 6),
                    delay: be(bytes, 8),
                },
            );
        }
        let mut dks = BTreeMap::new();
        for (index, entries) in self.advanced_action.dks_actions {
            let index = index
                .checked_sub(5)
                .ok_or_else(|| invalid("Slot de DKS inválido."))?;
            let mut actions = [DksAction::default(); 4];
            for (action, entry) in actions.iter_mut().zip(entries) {
                let bytes = entry
                    .raw
                    .get(entry.offset..entry.offset.saturating_add(4))
                    .ok_or_else(|| invalid("Uma ação DKS está incompleta."))?;
                *action = DksAction {
                    events: be(bytes, 0),
                    key: be(bytes, 2),
                };
            }
            dks.insert(index, actions);
        }
        let mut pairs = BTreeMap::new();
        for record in self.advanced_action.rs_actions.into_values() {
            let bytes = &record.raw;
            if bytes.len() < 18 {
                return Err(invalid("Uma associação RS/SOCD está incompleta."));
            }
            let index = if bytes[6] >= 26 {
                bytes[6] - 26
            } else {
                bytes[6]
            };
            let position = |row: u8, col: u8| usize::from(row) * 15 + usize::from(col);
            let pair = Pair {
                mode: bytes[7],
                id: bytes[8],
                threshold: be(bytes, 9),
                global_actuation: bytes[11],
                rapid: bytes[12],
                first: position(bytes[13], bytes[14]),
                second: position(bytes[15], bytes[16]),
                layer: bytes[17],
            };
            if pairs.insert(index, pair).is_some() {
                return Err(invalid("O perfil repete um slot de RS/SOCD."));
            }
        }

        let color = self.light_info.color;
        let feature = self.feature;
        let device = DeviceProfile {
            layers,
            macros,
            hold,
            dks,
            pairs,
            options: PerformanceOptions {
                dead_zone: [mm(self.dead_band.top)?, mm(self.dead_band.bottom)?],
                flags: [
                    feature.rgb_area,
                    feature.wasd_switch,
                    feature.mac_switch,
                    feature.win_lock,
                    feature.nkro,
                ],
                game_mode: self.game_mode_switch.map_or(0, |value| value.mode),
                bottom_optimize: self.bottom_optimize_switch,
            },
            lighting: Lighting {
                effect: self.light_info.effect,
                speed: self.light_info.speed,
                brightness: self.light_info.brightness,
                channels: [color.r, color.g, color.b],
            },
            switch_types: matrix(&self.mix_axles)?
                .map(|(_, item)| item.key_type)
                .collect(),
            colors: matrix(&self.custom_lamplight)?
                .map(|(_, color)| *color)
                .collect(),
        };
        device.validate()?;
        Ok(Profile {
            id: 0,
            name,
            bind: String::new(),
            keys,
            device: Some(std::sync::Arc::new(device)),
        })
    }
}

pub fn parse(data: &[u8]) -> io::Result<Profile> {
    let text = std::str::from_utf8(data)
        .map_err(|_| invalid("O perfil não é um arquivo de texto válido."))?;
    let encoded: Vec<u8> = text
        .trim_start_matches('\u{feff}')
        .trim()
        .split(',')
        .map(|part| {
            part.trim()
                .parse::<u8>()
                .map_err(|_| invalid("O formato .atk-keyboard-config está inválido."))
        })
        .collect::<io::Result<_>>()?;
    let encoded =
        std::str::from_utf8(&encoded).map_err(|_| invalid("O cabeçalho do perfil é inválido."))?;
    let file: Envelope = unpack(encoded)?;
    let component: String = unpack(&file.component)?;
    if component != COMPONENT {
        return Err(invalid("O arquivo pertence a outra família de teclados."));
    }
    let name: String = unpack(&file.name)?;
    let profile: Export = unpack(&file.data)?;
    profile.data.into_profile(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn encode(name: &str, component: &str, payload: Value) -> Vec<u8> {
        let pack = |value: Value| STANDARD.encode(serde_json::to_vec(&value).unwrap());
        pack(json!({
            "name": pack(json!(name)),
            "component": pack(json!(component)),
            "data": pack(json!({"data": payload})),
        }))
        .bytes()
        .map(|byte| byte.to_string())
        .collect::<Vec<_>>()
        .join(",")
        .into_bytes()
    }

    fn example() -> Value {
        let mut points = Vec::new();
        let mut triggers = Vec::new();
        for row in 0..5 {
            points.push(
                (0..15)
                    .map(|col| json!({"row": row, "col": col, "apc": 1.2}))
                    .collect::<Vec<_>>(),
            );
            triggers.push(
                (0..15)
                    .map(|col| json!({"row": row, "col": col, "on": 0, "press": 1, "release": 1}))
                    .collect::<Vec<_>>(),
            );
        }
        points.push(vec![json!({"row": 5, "col": 0, "apc": 0}); 9]);
        triggers.push(vec![
            json!({"row": 5, "col": 0, "on": 0, "press": 0, "release": 0}),
        ]);
        let row = vec![json!({"keyClass": 0, "keyId": 4}); 15];
        let mut layers = vec![vec![row.clone(); 5]; 4];
        layers.push(vec![row]);
        let mut macros = vec![Vec::<Value>::new(); 16];
        macros[0] = vec![json!({"length": 3, "data": [1, 1, 4]})];
        let mut tap = vec![0; 32];
        tap[3..10].copy_from_slice(&[19, 0, 4, 0, 5, 0, 200]);
        let mut pair = vec![0; 32];
        pair[6..18].copy_from_slice(&[26, 2, 0, 0, 30, 0, 1, 2, 1, 2, 3, 0]);
        json!({
            "protocolVersion": {"version": "1.06"},
            "bottomOptimizeSwitch": 1,
            "lightInfo": {"effect": 2, "speed": 128, "brightness": 176, "color": {"r": 101, "g": 43, "b": 43}},
            "feature": {"rgbArea": 0, "wasdSwitch": 0, "macSwitch": 0, "winLock": 0, "nKroSwitch": 1},
            "gameModeSwitch": {"mode": 0},
            "deadBand": {"top": 0.02, "bottom": 0.02},
            "customLamplight": vec![vec![[255, 255, 255]; 16]; 5],
            "mixAxles": vec![vec![json!({"keyType": 6}); 15]; 5],
            "togThs": points, "rtKeys": triggers, "macroList": macros, "keyboardAction": layers,
            "advancedAction": {
                "tapDanceActions": {"19": {"raw": tap}},
                "dksActions": {"5": vec![json!({"raw":[255, 0, 1, 0, 4], "offset":1}); 4]},
                "rsActions": {"26": {"raw": pair}},
            }
        })
    }

    #[test]
    fn import_preserves_full_profile_and_ignores_report_padding() {
        let profile = parse(&encode("Digitação", COMPONENT, example())).unwrap();
        assert_eq!(profile.name, "Digitação");
        assert_eq!(profile.keys[17].actuation, 120);
        let device = profile.device.unwrap();
        assert_eq!(device.layers.len(), 4);
        assert_eq!(device.macros[0], [1, 1, 4]);
        assert_eq!(device.hold[&19].hold, 5);
        assert_eq!(device.dks[&0][0], DksAction { events: 1, key: 4 });
        assert_eq!(device.pairs[&0].second, 33);
        assert_eq!(device.switch_types[17], 6);
        assert!(parse(&encode("Outro", "outro-teclado", example())).is_err());
    }

    #[test]
    #[ignore = "Verifica uma exportação real do mesmo estado antes de aplicar ao MAD68."]
    fn verified_profile_matches_connected_keyboard() {
        let path = std::env::var_os("MAD68_TEST_PROFILE").unwrap();
        let profile = crate::settings::import_profile(std::path::Path::new(&path)).unwrap();
        let imported = profile.device.unwrap();
        let board = Keyboard::connect().unwrap();

        // Refuse to change physical settings in this test. This export was
        // captured from the same keyboard immediately before verification.
        for key in slots() {
            assert_eq!(
                board.read_key(key).unwrap(),
                profile.keys[key],
                "tecla {key}"
            );
            assert_eq!(
                board.read_key_light(key).unwrap(),
                imported.colors[key],
                "RGB {key}"
            );
            for layer in 0..4 {
                assert_eq!(
                    board.read_keycode(layer as u8, key).unwrap(),
                    imported.layers[layer][key]
                );
            }
        }
        assert_eq!(board.read_options().unwrap(), imported.options);
        assert_eq!(board.read_lighting().unwrap(), imported.lighting);
        for (&index, &pair) in &imported.pairs {
            assert_eq!(board.read_pair(index).unwrap(), pair);
        }
        for (&index, &dks) in &imported.dks {
            assert_eq!(board.read_dks(index).unwrap(), dks);
        }
        for (&index, &hold) in &imported.hold {
            assert_eq!(board.read_hold_click(index).unwrap(), hold);
        }
        assert!(
            !board
                .prepare_macros(&imported.macros)
                .unwrap()
                .has_changes()
        );
        imported.apply(&board, &profile.keys).unwrap();

        // Try a minimal change through the full-profile entry point. The key
        // association is on the Mac Fn layer and the adjustment is on PgDn.
        let key = 59;
        let mut edited = (*imported).clone();
        let mut keys = profile.keys.clone();
        keys[key].actuation = if keys[key].actuation < 353 {
            keys[key].actuation + 2
        } else {
            keys[key].actuation - 2
        };
        edited.layers[3][key] = if edited.layers[3][key] == 0x45 {
            0x44
        } else {
            0x45
        };
        let edited_result = edited.apply(&board, &keys);
        let actual_key = board.read_key(key);
        let actual_code = board.read_keycode(3, key);
        let restored = imported.apply(&board, &profile.keys);
        assert!(
            restored.is_ok(),
            "Falha ao restaurar o estado anterior: {restored:?}"
        );
        assert!(
            edited_result.is_ok(),
            "Falha ao aplicar a cópia alterada: {edited_result:?}"
        );
        assert_eq!(actual_key.unwrap(), keys[key]);
        assert_eq!(actual_code.unwrap(), edited.layers[3][key]);
        assert_eq!(board.read_key(key).unwrap(), profile.keys[key]);
        assert_eq!(board.read_keycode(3, key).unwrap(), imported.layers[3][key]);
    }
}
