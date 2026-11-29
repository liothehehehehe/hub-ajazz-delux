use crate::keyboard::{Keyboard, Result};

pub const EFFECTS: &[(u8, &str, bool, bool)] = &[
    (0, "Desligado", false, false),
    (1, "Personalizado por tecla", true, false),
    (2, "Cor sólida", false, false),
    (31, "Acender ao tocar", false, true),
    (6, "Respiração", false, true),
    (19, "Estrelas", false, true),
    (30, "Chuva", false, true),
    (4, "Arco-íris cintilante", false, false),
    (26, "Pulsação", false, true),
    (5, "Onda arco-íris", false, false),
    (9, "Ondas do centro", false, true),
    (8, "Onda vertical", false, true),
    (7, "Pulso em onda", false, false),
    (13, "Rotação arco-íris", false, true),
    (39, "Linha ao toque", false, true),
    (11, "Onda horizontal ao toque", false, true),
    (23, "Onda radial ao toque", false, true),
    (28, "Varredura", false, true),
    (36, "Pulso central", false, true),
    (3, "Ondas costeiras", false, true),
    (41, "Linhas divergentes", false, true),
];
pub const SYSTEM_KEYS: &[(u16, &str)] = &[
    (0xa5, "Desligar PC"),
    (0xa6, "Suspender PC"),
    (0xa7, "Acordar PC"),
    (0xa8, "Silenciar"),
    (0xa9, "Aumentar volume"),
    (0xaa, "Diminuir volume"),
    (0xab, "Próxima faixa"),
    (0xac, "Faixa anterior"),
    (0xad, "Parar mídia"),
    (0xae, "Reproduzir / pausar"),
    (0xaf, "Reprodutor de mídia"),
    (0xb0, "Ejetar"),
    (0xb1, "E-mail"),
    (0xb2, "Calculadora"),
    (0xb3, "Meu computador"),
    (0xb4, "Pesquisar"),
    (0xb5, "Início do navegador"),
    (0xb6, "Voltar no navegador"),
    (0xb7, "Avançar no navegador"),
    (0xb8, "Parar navegador"),
    (0xb9, "Atualizar navegador"),
    (0xba, "Favoritos"),
    (0xbb, "Avançar mídia"),
    (0xbc, "Retroceder mídia"),
    (0xbd, "Aumentar brilho da tela"),
    (0xbe, "Diminuir brilho da tela"),
    (0x7800, "Ligar / desligar RGB"),
    (0x7801, "Próximo efeito RGB"),
    (0x7802, "Efeito RGB anterior"),
    (0x7803, "Aumentar matiz"),
    (0x7804, "Diminuir matiz"),
    (0x7807, "Aumentar brilho RGB"),
    (0x7808, "Diminuir brilho RGB"),
    (0x7809, "Acelerar efeito RGB"),
    (0x780a, "Desacelerar efeito RGB"),
];

pub const MATRIX_SIZE: usize = 75;
pub const ADVANCED_SLOTS: u8 = 20;
static CALIBRATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn calibration_in_progress() -> bool {
    CALIBRATING.load(std::sync::atomic::Ordering::Acquire)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Pair {
    pub mode: u8,
    pub id: u8,
    pub threshold: u16,
    pub global_actuation: u8,
    pub rapid: u8,
    pub first: usize,
    pub second: usize,
    pub layer: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct DksAction {
    pub events: u16,
    pub key: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct HoldClick {
    pub tap: u16,
    pub hold: u16,
    pub delay: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct PerformanceOptions {
    pub dead_zone: [u16; 2],
    pub flags: [u8; 5],
    pub game_mode: u8,
    pub bottom_optimize: u8,
}

fn word(data: &[u8]) -> u16 {
    u16::from_be_bytes([data[0], data[1]])
}

fn position(key: usize) -> (u8, u8) {
    ((key / 15) as u8, (key % 15) as u8)
}

fn matrix_key(row: u8, column: u8) -> usize {
    usize::from(row) * 15 + usize::from(column)
}

impl Keyboard {
    fn vendor_read(&self, sub: u8, args: &[u8]) -> Result<[u8; 32]> {
        let mut prefix = vec![0x02, 0x96, sub];
        prefix.extend_from_slice(args);
        self.exchange(&prefix, 3)
    }

    fn vendor_write(&self, sub: u8, args: &[u8]) -> Result<()> {
        let mut prefix = vec![0x03, 0x96, sub];
        prefix.extend_from_slice(args);
        self.exchange(&prefix, 3)?;
        Ok(())
    }

    pub fn read_keycode(&self, layer: u8, key: usize) -> Result<u16> {
        let (row, col) = position(key);
        let reply = self.exchange(&[0x04, layer, row, col], 4)?;
        Ok(word(&reply[4..6]))
    }

    pub fn remap(&self, layer: u8, key: usize, code: u16) -> Result<()> {
        let (row, col) = position(key);
        let previous = self.read_keycode(layer, key)?;
        if previous == code {
            return Ok(());
        }
        let write = |code: u16| {
            let [first, second] = code.to_be_bytes();
            self.exchange(&[0x05, layer, row, col, first, second], 4)?;
            Ok::<_, Box<dyn std::error::Error>>(self.read_keycode(layer, key)? == code)
        };
        match write(code) {
            Ok(true) => Ok(()),
            _ => {
                let restored = matches!(write(previous), Ok(true));
                Err(if restored {
                    "O remapeamento não foi confirmado. Tecla anterior restaurada."
                } else {
                    "O remapeamento não foi confirmado. Leia a tecla antes de tentar novamente."
                }
                .into())
            }
        }
    }

    pub fn read_options(&self) -> Result<PerformanceOptions> {
        let zones = self.vendor_read(0x0b, &[])?;
        let flags = self.vendor_read(0x11, &[])?;
        Ok(PerformanceOptions {
            dead_zone: [word(&zones[3..5]), word(&zones[5..7])],
            flags: flags[3..8].try_into()?,
            game_mode: self.vendor_read(0x1e, &[])?[3],
            bottom_optimize: self.vendor_read(0x1d, &[])?[3],
        })
    }

    pub fn set_dead_zones(&self, values: [u16; 2]) -> Result<()> {
        if values.iter().any(|&value| value > 50) {
            return Err("As zonas mortas devem estar entre 0 e 0,50 mm.".into());
        }
        self.vendor_write(
            0x0b,
            &values
                .into_iter()
                .flat_map(u16::to_be_bytes)
                .collect::<Vec<_>>(),
        )?;
        let reply = self.vendor_read(0x0b, &[])?;
        if [word(&reply[3..5]), word(&reply[5..7])] != values {
            return Err("O teclado devolveu zonas mortas diferentes das enviadas.".into());
        }
        Ok(())
    }

    pub fn set_performance_flags(&self, values: PerformanceOptions) -> Result<()> {
        let old = self.read_options()?;
        let changes: [(u8, &[u8], &[u8]); 3] = [
            (0x11, &values.flags, &old.flags),
            (
                0x1e,
                std::slice::from_ref(&values.game_mode),
                std::slice::from_ref(&old.game_mode),
            ),
            (
                0x1d,
                std::slice::from_ref(&values.bottom_optimize),
                std::slice::from_ref(&old.bottom_optimize),
            ),
        ];
        for (index, &(sub, now, before)) in changes.iter().enumerate() {
            if now == before {
                continue;
            }
            let result = self.vendor_write(sub, now).and_then(|()| {
                let reply = self.vendor_read(sub, &[])?;
                if &reply[3..3 + now.len()] == now {
                    Ok(())
                } else {
                    Err("O teclado devolveu opções diferentes das enviadas.".into())
                }
            });
            if let Err(error) = result {
                for &(restore_sub, after, original) in changes[..=index].iter().rev() {
                    if after != original {
                        let _ = self.vendor_write(restore_sub, original);
                    }
                }
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn analog_travel(&self) -> Result<[u16; MATRIX_SIZE]> {
        self.read_matrix(0x17)
    }

    pub fn analog_adc(&self) -> Result<[u16; MATRIX_SIZE]> {
        self.read_matrix(0x16)
    }

    fn read_matrix(&self, command: u8) -> Result<[u16; MATRIX_SIZE]> {
        let mut values = [0; MATRIX_SIZE];
        for (page, chunk) in values.chunks_mut(12).enumerate() {
            let [high, low] = ((page * 12) as u16).to_be_bytes();
            let reply = self.vendor_read(command, &[0, 0, high, low, chunk.len() as u8])?;
            if reply[5..8] != [high, low, chunk.len() as u8] {
                return Err("O teclado devolveu uma faixa inesperada de sensores.".into());
            }
            for (index, value) in chunk.iter_mut().enumerate() {
                *value = word(&reply[8 + index * 2..]);
            }
        }
        Ok(values)
    }

    pub fn calibrating(&self, start: bool) -> Result<()> {
        self.vendor_write(if start { 0x18 } else { 0x19 }, &[])?;
        CALIBRATING.store(start, std::sync::atomic::Ordering::Release);
        Ok(())
    }

    pub fn restore_keymap(&self) -> Result<()> {
        self.exchange(&[0x06], 1)?;
        Ok(())
    }

    pub fn factory_reset(&self) -> Result<()> {
        self.vendor_write(0x15, &[])
    }

    pub fn firmware_version(&self) -> Result<String> {
        let reply = self.exchange(&[0x02, 0x96], 2)?;
        Ok(format!("{:X}.{:02X}", reply[5], reply[6]))
    }

    pub fn protocol_version(&self) -> Result<u16> {
        Ok(word(&self.exchange(&[0x01], 1)?[1..3]))
    }

    pub fn read_pair(&self, slot: u8) -> Result<Pair> {
        let raw = self.vendor_read(0x20, &[0, 0, 1, slot, slot])?;
        if raw[6] != slot || raw[7] > 6 {
            return Err("O teclado devolveu um slot ou modo avançado desconhecido.".into());
        }
        Ok(Pair {
            mode: raw[7],
            id: raw[8],
            threshold: word(&raw[9..11]),
            global_actuation: raw[11],
            rapid: raw[12],
            first: matrix_key(raw[13], raw[14]),
            second: matrix_key(raw[15], raw[16]),
            layer: raw[17],
        })
    }

    pub fn write_pair(&self, slot: u8, value: Pair) -> Result<Pair> {
        if value.mode > 6
            || value.layer > 3
            || slot >= ADVANCED_SLOTS
            || (value.mode != 0
                && (value.first == value.second
                    || !crate::settings::slots().contains(&value.first)
                    || !crate::settings::slots().contains(&value.second)))
        {
            return Err("Escolha duas teclas diferentes e uma camada válida.".into());
        }
        let (r1, c1) = position(value.first);
        let (r2, c2) = position(value.second);
        let [hi, lo] = value.threshold.to_be_bytes();
        let id = if value.id >= 26 {
            value.id - 26
        } else {
            value.id
        };
        self.vendor_write(
            0x20,
            &[
                0,
                0,
                3,
                slot,
                value.mode,
                id,
                hi,
                lo,
                value.global_actuation,
                value.rapid,
                r1,
                c1,
                r2,
                c2,
                value.layer,
            ],
        )?;
        let actual = self.read_pair(slot)?;
        if actual.mode != value.mode
            || (value.mode != 0
                && (actual.first, actual.second, actual.layer)
                    != (value.first, value.second, value.layer))
        {
            return Err("O teclado não confirmou a associação avançada.".into());
        }
        Ok(actual)
    }

    pub fn read_dks(&self, slot: u8) -> Result<[DksAction; 4]> {
        let reply = self.vendor_read(0x0f, &[0, 0, 1, slot])?;
        Ok(std::array::from_fn(|i| {
            let offset = 7 + i * 4;
            DksAction {
                events: word(&reply[offset..]),
                key: word(&reply[offset + 2..]),
            }
        }))
    }

    pub fn write_dks(&self, slot: u8, actions: [DksAction; 4]) -> Result<()> {
        let mut payload = vec![0, 0, 3, slot];
        for action in actions {
            payload.extend(action.events.to_be_bytes());
            payload.extend(action.key.to_be_bytes());
        }
        self.vendor_write(0x0f, &payload)?;
        let actual = self.read_dks(slot)?;
        if actual
            .into_iter()
            .zip(actions)
            .any(|(a, b)| (a.key, a.events) != (b.key, b.events))
        {
            return Err("O teclado não confirmou as ações DKS.".into());
        }
        Ok(())
    }

    pub fn bind_dks(&self, slot: u8, key: usize, layer: u8, actions: [DksAction; 4]) -> Result<()> {
        let old = self.read_dks(slot)?;
        let result = self
            .write_dks(slot, actions)
            .and_then(|()| self.remap(layer, key, 0x7e05 + u16::from(slot)));
        if result.is_err() && self.write_dks(slot, old).is_err() {
            return Err("Não foi possível confirmar a associação nem restaurar o slot DKS.".into());
        }
        result
    }

    pub fn bind_hold_click(
        &self,
        slot: u8,
        key: usize,
        layer: u8,
        action: HoldClick,
    ) -> Result<()> {
        let old = self.read_hold_click(slot)?;
        let result = self
            .write_hold_click(slot, action)
            .and_then(|()| self.remap(layer, key, 0x5700 + u16::from(slot)));
        if result.is_err() && self.write_hold_click(slot, old).is_err() {
            return Err(
                "Não foi possível confirmar a associação nem restaurar o slot de toque / segurar."
                    .into(),
            );
        }
        result
    }

    pub fn read_hold_click(&self, slot: u8) -> Result<HoldClick> {
        let raw = self.exchange(&[0xfe, 0x0d, 1, slot], 3)?;
        if raw[3] != slot {
            return Err("O teclado devolveu outro slot de toque / segurar.".into());
        }
        Ok(HoldClick {
            tap: word(&raw[4..]),
            hold: word(&raw[6..]),
            delay: word(&raw[8..]),
        })
    }

    pub fn write_hold_click(&self, slot: u8, value: HoldClick) -> Result<()> {
        let mut payload = vec![0xfe, 0x0d, 2, slot];
        for field in [value.tap, value.hold, value.delay] {
            payload.extend(field.to_be_bytes());
        }
        self.exchange(&payload, 3)?;
        let actual = self.read_hold_click(slot)?;
        if (actual.tap, actual.hold, actual.delay) != (value.tap, value.hold, value.delay) {
            return Err("O teclado não confirmou a configuração de toque / segurar.".into());
        }
        Ok(())
    }
}
