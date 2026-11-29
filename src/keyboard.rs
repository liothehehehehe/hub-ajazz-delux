use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const DEVICE_IDS: (u16, u16) = (0x0c45, 0x80b2);
const MAX_CHUNK: usize = 56;
const RGB_SIZE: usize = 512;
const PRESS_SIZE: usize = 1024;

// Physical slots in the hub mapped to the RGB model's sparse key indices.
const SLOTS: [[u8; 15]; 5] = [
    [0, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 92, 104],
    [32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 60, 106],
    [48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 255, 76, 105],
    [64, 255, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 90, 108],
    [
        80, 81, 82, 255, 255, 255, 83, 255, 255, 84, 85, 87, 88, 89, 91,
    ],
];

pub const EFFECT_IDS: [u8; 21] = [
    0, 2, 31, 6, 19, 30, 4, 26, 5, 9, 8, 7, 13, 39, 11, 23, 28, 36, 3, 41, 1,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Performance {
    pub actuation: u16,
    pub rapid: bool,
    pub press: u16,
    pub release: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Lighting {
    pub effect: u8,
    pub speed: u8,
    pub brightness: u8,
    pub channels: [u8; 3],
}

impl Performance {
    pub fn valid(self) -> bool {
        (10..=340).contains(&self.actuation)
            && (2..=350).contains(&self.press)
            && (2..=350).contains(&self.release)
    }
}

static DEVICE_LOCK: Mutex<()> = Mutex::new(());
pub struct Keyboard(HidDevice, #[allow(dead_code)] MutexGuard<'static, ()>);

fn config_interface(device: &&DeviceInfo) -> bool {
    (device.vendor_id(), device.product_id()) == DEVICE_IDS
        && device.usage_page() == 0xff68
        && device.usage() == 0x61
}

fn slot(key: usize) -> Result<usize> {
    SLOTS
        .as_flattened()
        .get(key)
        .copied()
        .filter(|&slot| slot < 128)
        .map(usize::from)
        .ok_or_else(|| "Tecla física inválida para o AK680 MAX.".into())
}

impl Keyboard {
    pub fn connect() -> Result<Self> {
        let guard = DEVICE_LOCK.lock().unwrap();
        let api = HidApi::new()?;
        let mut interfaces = api.device_list().filter(config_interface);
        let info = interfaces
            .next()
            .ok_or("Conecte o AK680 MAX RGB por USB. A edição reconhece 0C45:80B2.")?;
        if interfaces.next().is_some() {
            return Err("Conecte apenas um AK680 MAX RGB de cada vez.".into());
        }
        Ok(Self(info.open_device(&api)?, guard))
    }

    pub fn is_present() -> Option<bool> {
        HidApi::new()
            .ok()
            .map(|api| api.device_list().filter(config_interface).count() == 1)
    }

    // Legacy MAD68-only editors are unavailable in this edition.
    pub(crate) fn exchange(&self, _: &[u8], _: usize) -> Result<[u8; 32]> {
        Err("Esta função do AK680 MAX ainda precisa de validação.".into())
    }

    fn packet(&self, command: u8, offset: usize, data: &mut [u8], last: bool) -> Result<()> {
        let mut report = [0u8; 65];
        report[1] = 0xaa;
        report[2] = command;
        report[3] = data.len() as u8;
        report[4..6].copy_from_slice(&(offset as u16).to_le_bytes());
        report[7] = u8::from(last);
        let writing = command >= 0x20;
        if writing {
            report[9..9 + data.len()].copy_from_slice(data);
        }
        if self.0.write(&report)? != report.len() {
            return Err("O AK680 MAX recebeu um pacote USB incompleto.".into());
        }

        let mut reply = [0u8; 65];
        let count = self.0.read_timeout(&mut reply, 650)?;
        let payload = match count {
            64 => &reply[..64],
            65 if reply[0] == 0 => &reply[1..65],
            _ => return Err("Sem resposta válida do AK680 MAX.".into()),
        };
        if payload[0] != 0x55 || payload[1..5] != report[2..6] {
            return Err("A resposta USB do AK680 MAX divergiu do pedido.".into());
        }
        let received = &payload[8..8 + data.len()];
        if writing && received != data {
            return Err("O AK680 MAX não confirmou os dados enviados.".into());
        }
        data.copy_from_slice(received);
        Ok(())
    }

    fn read_table<const SIZE: usize>(&self, command: u8) -> Result<[u8; SIZE]> {
        let mut bytes = [0; SIZE];
        for (block, data) in bytes.chunks_mut(MAX_CHUNK).enumerate() {
            self.packet(command, block * MAX_CHUNK, data, false)?;
        }
        Ok(bytes)
    }

    fn write_table<const SIZE: usize>(&self, command: u8, mut bytes: [u8; SIZE]) -> Result<()> {
        for (block, data) in bytes.chunks_mut(MAX_CHUNK).enumerate() {
            let at = block * MAX_CHUNK;
            self.packet(command, at, data, at + data.len() == SIZE)?;
        }
        Ok(())
    }

    fn replace_table<const SIZE: usize>(
        &self,
        read: u8,
        write: u8,
        before: [u8; SIZE],
        after: [u8; SIZE],
    ) -> Result<()> {
        if before == after {
            return Ok(());
        }
        let result = self.write_table(write, after).and_then(|()| {
            if self.read_table::<SIZE>(read)? == after {
                Ok(())
            } else {
                Err("A configuração lida divergiu dos dados enviados.".into())
            }
        });
        if let Err(error) = result {
            let restored = self
                .write_table(write, before)
                .and_then(|()| Ok(self.read_table::<SIZE>(read)? == before));
            let status = if matches!(restored, Ok(true)) {
                "A configuração anterior foi restaurada."
            } else {
                "A restauração não pôde ser confirmada."
            };
            return Err(format!("{error} {status}").into());
        }
        Ok(())
    }

    pub fn read_keys(&self, keys: &[usize]) -> Result<Vec<Performance>> {
        let bytes = self.read_table::<PRESS_SIZE>(0x17)?;
        keys.iter().map(|&key| performance(&bytes, key)).collect()
    }

    pub fn read_key(&self, key: usize) -> Result<Performance> {
        Ok(self.read_keys(&[key])?[0])
    }

    pub fn apply_key(&self, key: usize, value: Performance) -> Result<()> {
        self.apply_mode(&[key], |_, _| value)?;
        Ok(())
    }

    pub fn apply_mode(
        &self,
        keys: &[usize],
        adjust: impl Fn(usize, Performance) -> Performance,
    ) -> Result<Vec<Performance>> {
        let original = self.read_table::<PRESS_SIZE>(0x17)?;
        let mut updated = original;
        let mut values = Vec::with_capacity(keys.len());
        for &key in keys {
            let before = performance(&original, key)?;
            let next = adjust(key, before);
            if !next.valid()
                || (next.rapid, next.press, next.release)
                    != (before.rapid, before.press, before.release)
            {
                return Err(
                    "Esta edição permite ajustar apenas o ponto de atuação do AK680 MAX.".into(),
                );
            }
            if next.actuation != before.actuation {
                let at = slot(key)? * 8 + 2;
                updated[at..at + 2].copy_from_slice(&next.actuation.to_le_bytes());
            }
            values.push(next);
        }
        self.replace_table(0x17, 0x27, original, updated)?;
        Ok(values)
    }

    pub fn read_lighting(&self) -> Result<Lighting> {
        let mut state = [0; 24];
        self.packet(0x13, 0, &mut state, false)?;
        decode_lighting(state)
    }

    pub fn light_effect(&self, light: Lighting) -> Result<Lighting> {
        let Some(effect) = EFFECT_IDS.iter().position(|&id| id == light.effect) else {
            return Err("Efeito desconhecido para o AK680 MAX.".into());
        };
        let mut state = [0; 24];
        self.packet(0x13, 0, &mut state, false)?;
        decode_lighting(state)?;
        let animate = !matches!(effect, 0 | 1 | 6 | 8 | 11);
        state[0] = effect as u8;
        state[2..4].fill(if animate { 255 } else { 0 });
        state[8] = u8::from(animate);
        state[9] = ((u16::from(light.brightness) + 21) / 42).clamp(1, 5) as u8;
        state[10] = ((u16::from(light.speed) + 25) / 51).clamp(1, 5) as u8;
        self.packet(0x23, 0, &mut state, false)?;
        let actual = self.read_lighting()?;
        if actual.effect != light.effect {
            return Err("O AK680 MAX não confirmou o efeito solicitado.".into());
        }
        Ok(actual)
    }

    pub fn read_key_colors(&self) -> Result<[[u8; 3]; crate::device_features::MATRIX_SIZE]> {
        decode_colors(&self.read_table::<RGB_SIZE>(0x14)?)
    }

    pub fn read_key_light(&self, key: usize) -> Result<[u8; 3]> {
        slot(key)?;
        Ok(self.read_key_colors()?[key])
    }

    pub fn edit_key_colors(
        &self,
        edits: &[(usize, [u8; 3])],
    ) -> Result<[[u8; 3]; crate::device_features::MATRIX_SIZE]> {
        let original = self.read_table::<RGB_SIZE>(0x14)?;
        let mut updated = original;
        for &(key, rgb) in edits {
            let index = slot(key)?;
            let at = index * 4;
            if usize::from(original[at]) != index {
                return Err(
                    "A tabela RGB não corresponde à variante documentada do AK680 MAX.".into(),
                );
            }
            updated[at + 1..at + 4].copy_from_slice(&rgb);
        }
        self.replace_table(0x14, 0x24, original, updated)?;
        decode_colors(&updated)
    }

    pub fn write_key_light(&self, key: usize, rgb: [u8; 3]) -> Result<[u8; 3]> {
        Ok(self.edit_key_colors(&[(key, rgb)])?[key])
    }

    pub fn paint_keys(&self, keys: &[usize], rgb: [u8; 3]) -> Result<()> {
        let edits: Vec<_> = keys.iter().map(|&key| (key, rgb)).collect();
        self.edit_key_colors(&edits)?;
        Ok(())
    }

    pub fn save_lighting(&self) -> Result<()> {
        self.read_lighting()?;
        Ok(())
    }

    pub fn apply_calibrated_white(&self) -> Result<Lighting> {
        Err("A calibração de branco antiga pertence ao MAD68.".into())
    }
}

fn performance(table: &[u8; PRESS_SIZE], key: usize) -> Result<Performance> {
    let at = slot(key)? * 8 + 2;
    let value = u16::from_le_bytes([table[at], table[at + 1]]);
    if value != 0 && !(10..=340).contains(&value) {
        return Err("O ponto de atuação lido não pertence à faixa do AK680 MAX.".into());
    }
    Ok(Performance {
        actuation: if value == 0 { 120 } else { value },
        rapid: false,
        press: 20,
        release: 20,
    })
}

fn decode_colors(table: &[u8; RGB_SIZE]) -> Result<[[u8; 3]; crate::device_features::MATRIX_SIZE]> {
    let mut colors = [[0; 3]; crate::device_features::MATRIX_SIZE];
    for key in crate::settings::slots() {
        let at = slot(key)? * 4 + 1;
        colors[key].copy_from_slice(&table[at..at + 3]);
    }
    Ok(colors)
}

fn decode_lighting(state: [u8; 24]) -> Result<Lighting> {
    let effect = *EFFECT_IDS
        .get(usize::from(state[0]))
        .ok_or("O AK680 MAX informou um efeito desconhecido.")?;
    if state[1] != 0xff || state[9] > 5 || state[10] > 5 {
        return Err("O estado de iluminação não corresponde ao AK680 MAX RGB documentado.".into());
    }
    Ok(Lighting {
        effect,
        speed: state[10] * 51,
        brightness: if effect == 0 { 0 } else { state[9].max(1) * 42 },
        channels: if effect == 2 { [255, 0, 0] } else { [255; 3] },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_physical_keys_have_distinct_ajazz_slots() {
        let mut slots = crate::settings::slots()
            .into_iter()
            .map(|key| slot(key).unwrap())
            .collect::<Vec<_>>();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(slots.len(), 68);
        assert_eq!(slot(17).unwrap(), 34);
        assert_eq!(slot(66).unwrap(), 83);
    }

    #[test]
    fn decodes_rgb_custom_and_led_level() {
        let mut state = [0; 24];
        state[0] = 0x14;
        state[1] = 0xff;
        state[9] = 4;
        assert_eq!(decode_lighting(state).unwrap().effect, 1);
        assert_eq!(decode_lighting(state).unwrap().brightness, 168);
    }
}
