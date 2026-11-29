use crate::keyboard::{Keyboard, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Text(String),
    Tap(u16),
    Down(u16),
    Up(u16),
    Wait(u16),
    Raw(Vec<u8>),
}

impl Step {
    pub fn label(&self) -> String {
        match self {
            Self::Text(text) => format!("Texto: {text}"),
            Self::Tap(key) => format!("Toque · {}", crate::parity::key_name(*key)),
            Self::Down(key) => format!("Pressionar · {}", crate::parity::key_name(*key)),
            Self::Up(key) => format!("Soltar · {}", crate::parity::key_name(*key)),
            Self::Wait(ms) => format!("Pausa · {ms} ms"),
            Self::Raw(bytes) => format!("Dados do teclado · {bytes:02X?}"),
        }
    }

    fn encode(&self, output: &mut Vec<u8>) -> Result<()> {
        match self {
            Self::Text(text) => {
                if !text.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
                    return Err("Use texto simples sem acentos nas macros, ou adicione as teclas separadamente.".into());
                }
                output.extend_from_slice(text.as_bytes());
            }
            Self::Wait(ms) => {
                let ms = (*ms).min(65024);
                output.extend([1, 4, (ms % 255 + 1) as u8, (ms / 255 + 1) as u8]);
            }
            Self::Tap(code) | Self::Down(code) | Self::Up(code) => {
                let op = match self {
                    Self::Tap(_) => 1,
                    Self::Down(_) => 2,
                    _ => 3,
                };
                let [lo, hi] = code.to_le_bytes();
                if hi == 0 {
                    output.extend([1, op, lo]);
                } else {
                    output.extend([1, op + 4, lo, hi]);
                }
            }
            Self::Raw(bytes) => output.extend(bytes),
        }
        Ok(())
    }
}

fn packed_macros(data: &[u8], count: usize) -> Result<(Vec<&[u8]>, usize)> {
    let mut macros = Vec::with_capacity(count);
    let mut cursor = 0;
    for _ in 0..count {
        let start = cursor;
        loop {
            let Some(&byte) = data.get(cursor) else {
                return Err("O teclado devolveu um banco de macros incompleto.".into());
            };
            if byte == 0 {
                macros.push(&data[start..cursor]);
                cursor += 1;
                break;
            }
            cursor += if byte == 1 {
                match data.get(cursor + 1) {
                    Some(1..=3) => 3,
                    Some(4..=7) => 4,
                    _ => return Err("O banco de macros contém um comando desconhecido.".into()),
                }
            } else {
                1
            };
        }
    }
    Ok((macros, cursor))
}

fn unpack_steps(data: &[u8]) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut cursor = 0;
    while cursor < data.len() {
        if data[cursor] != 1 {
            let size = data[cursor..]
                .iter()
                .position(|&byte| byte == 1)
                .unwrap_or(data.len() - cursor);
            let bytes = &data[cursor..cursor + size];
            if bytes.iter().all(|b| (0x20..=0x7e).contains(b)) {
                steps.push(Step::Text(String::from_utf8_lossy(bytes).into_owned()));
            } else {
                steps.push(Step::Raw(bytes.to_vec()));
            }
            cursor += size;
            continue;
        }
        let start = cursor;
        let op = data[cursor + 1];
        let lo = data[cursor + 2];
        let hi = if op >= 4 { data[cursor + 3] } else { 0 };
        cursor += if op >= 4 { 4 } else { 3 };
        let key = u16::from_le_bytes([lo, hi]);
        steps.push(match op {
            1 | 5 => Step::Tap(key),
            2 | 6 => Step::Down(key),
            3 | 7 => Step::Up(key),
            4 if lo > 0 && hi > 0 => Step::Wait(u16::from(lo - 1) + u16::from(hi - 1) * 255),
            _ => Step::Raw(data[start..cursor].to_vec()),
        });
    }
    steps
}

pub(crate) fn validate_encoded_macro(bytes: &[u8]) -> Result<()> {
    let mut terminated = bytes.to_vec();
    terminated.push(0);
    let (_, end) = packed_macros(&terminated, 1)?;
    if end != terminated.len() {
        return Err("Uma macro contém um terminador no meio da sequência.".into());
    }
    Ok(())
}

pub(crate) struct PreparedMacros {
    old: Vec<u8>,
    next: Vec<u8>,
}

#[cfg(test)]
impl PreparedMacros {
    pub(crate) fn has_changes(&self) -> bool {
        self.old != self.next
    }
}

impl Keyboard {
    fn macro_size(&self) -> Result<(usize, usize)> {
        let count = self.exchange(&[0x0c], 1)?[1] as usize;
        let reply = self.exchange(&[0x0d], 1)?;
        let size = u16::from_be_bytes([reply[1], reply[2]]) as usize;
        if count == 0 || count > 32 || size < count || size > 8192 {
            return Err("O tamanho do banco de macros não é reconhecido.".into());
        }
        Ok((count, size))
    }

    fn read_macro_buffer(&self, size: usize) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity(size);
        for offset in (0..size).step_by(28) {
            let [hi, lo] = (offset as u16).to_be_bytes();
            let count = (size - offset).min(28);
            let reply = self.exchange(&[0x0e, hi, lo, count as u8], 4)?;
            data.extend_from_slice(&reply[4..4 + count]);
        }
        Ok(data)
    }

    pub fn read_macros(&self) -> Result<Vec<Vec<Step>>> {
        let (count, size) = self.macro_size()?;
        let data = self.read_macro_buffer(size)?;
        let (macros, _) = packed_macros(&data, count)?;
        Ok(macros.into_iter().map(unpack_steps).collect())
    }

    fn write_macro_buffer(&self, from: &[u8], to: &[u8]) -> Result<()> {
        for (page, (old, new)) in from.chunks(28).zip(to.chunks(28)).enumerate() {
            if old == new {
                continue;
            }
            let [hi, lo] = ((page * 28) as u16).to_be_bytes();
            let mut command = vec![0x0f, hi, lo, new.len() as u8];
            command.extend_from_slice(new);
            self.exchange(&command, 4)?;
        }
        Ok(())
    }

    pub fn save_macro(&self, slot: usize, steps: &[Step]) -> Result<()> {
        let mut input = Vec::new();
        for step in steps {
            step.encode(&mut input)?;
        }
        let prepared = self.prepare_macro_updates(&[(slot, input.as_slice())], None)?;
        self.commit_macros(prepared)
    }

    pub(crate) fn prepare_macros(&self, slots: &[Vec<u8>]) -> Result<PreparedMacros> {
        let replacements: Vec<_> = slots
            .iter()
            .enumerate()
            .map(|(i, bytes)| (i, bytes.as_slice()))
            .collect();
        self.prepare_macro_updates(&replacements, Some(slots.len()))
    }

    fn prepare_macro_updates(
        &self,
        replacements: &[(usize, &[u8])],
        expected_slots: Option<usize>,
    ) -> Result<PreparedMacros> {
        let (count, size) = self.macro_size()?;
        if expected_slots.is_some_and(|expected| count != expected)
            || replacements.iter().any(|(slot, _)| *slot >= count)
        {
            return Err("Os slots de macro não correspondem ao teclado conectado.".into());
        }
        let old = self.read_macro_buffer(size)?;
        let (macros, old_end) = packed_macros(&old, count)?;
        let mut body = Vec::new();
        for (index, bytes) in macros.into_iter().enumerate() {
            if let Some((_, input)) = replacements.iter().find(|(slot, _)| *slot == index) {
                validate_encoded_macro(input)?;
                body.extend_from_slice(input);
            } else {
                body.extend_from_slice(bytes);
            }
            body.push(0);
        }
        if body.len() > size {
            return Err(format!(
                "As macros ocupam {} bytes. O teclado comporta {size}.",
                body.len()
            )
            .into());
        }
        if body.len() > old_end && old[old_end..body.len()].iter().any(|&byte| byte != 0) {
            return Err(
                "A macro ultrapassaria a área livre e sobrescreveria dados do teclado.".into(),
            );
        }
        let mut next = old.clone();
        next[..old_end].fill(0);
        next[..body.len()].copy_from_slice(&body);
        Ok(PreparedMacros { old, next })
    }

    pub(crate) fn commit_macros(&self, prepared: PreparedMacros) -> Result<()> {
        let PreparedMacros { old, next } = prepared;
        if old == next {
            return Ok(());
        }
        let size = old.len();
        let result = self.write_macro_buffer(&old, &next).and_then(|()| {
            if self.read_macro_buffer(size)? == next {
                Ok(())
            } else {
                Err("O teclado devolveu um banco de macros diferente.".into())
            }
        });
        if let Err(error) = result {
            let rollback = self.read_macro_buffer(size).and_then(|current| {
                self.write_macro_buffer(&current, &old)?;
                Ok(self.read_macro_buffer(size)? == old)
            });
            let status = if matches!(rollback, Ok(true)) {
                "Macros anteriores restauradas."
            } else {
                "Leia as macros do teclado antes de tentar novamente."
            };
            return Err(format!("{error} {status}").into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_extended_key_with_zero_low_byte_without_splitting_slot() {
        let data = [1, 5, 0, 0x77, 1, 4, 1, 2, 0, 0, 0xaa];
        let (slots, end) = packed_macros(&data, 2).unwrap();
        assert_eq!(end, 10);
        assert_eq!(unpack_steps(slots[0]), [Step::Tap(0x7700), Step::Wait(255)]);
        let mut encoded = Vec::new();
        for step in unpack_steps(slots[0]) {
            step.encode(&mut encoded).unwrap();
        }
        assert_eq!(encoded, slots[0]);
    }
}
