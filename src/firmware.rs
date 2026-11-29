use crate::keyboard::Result;
use std::{fs::File, io::Read, path::Path};

const NORMAL: [u8; 4] = [0x37, 0x3b, 0x10, 0x58];
const BOOT: [u8; 4] = [0x37, 0x3b, 0x20, 0x24];
const MAX_PACKAGE: usize = 4 * 1024 * 1024;

#[derive(Debug)]
pub struct PackageInfo {
    pub version: String,
    pub payload_length: usize,
    pub checksum: u32,
}

impl PackageInfo {
    pub fn read(path: &Path) -> Result<Self> {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
        {
            return Err("Selecione um pacote oficial com extensão .bin.".into());
        }
        let mut file = File::open(path)?.take((MAX_PACKAGE + 1) as u64);
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        Self::parse(&data)
    }

    fn parse(data: &[u8]) -> Result<Self> {
        if !(19..=MAX_PACKAGE).contains(&data.len()) {
            return Err("O tamanho do pacote não é compatível.".into());
        }
        if data[..4] != NORMAL || data[4..8] != BOOT {
            return Err(
                "O pacote não identifica o MAD68 HE RGB USB 373B:1058 e seu modo de atualização."
                    .into(),
            );
        }
        let payload_length = u32::from_be_bytes(data[10..14].try_into()?) as usize;
        if payload_length == 0 || payload_length != data.len() - 18 {
            return Err("O tamanho declarado da imagem não corresponde ao arquivo.".into());
        }
        Ok(Self {
            version: format!("{:X}.{:02X}", data[8], data[9]),
            payload_length,
            checksum: u32::from_be_bytes(data[data.len() - 4..].try_into()?),
        })
    }
}

pub fn official_versions() -> Result<Vec<String>> {
    use std::os::windows::process::CommandExt;
    let system_root =
        std::env::var_os("SystemRoot").ok_or("O Windows não informou sua pasta de sistema.")?;
    let curl = std::path::PathBuf::from(system_root)
        .join("System32")
        .join("curl.exe");
    let response = std::process::Command::new(curl)
        .creation_flags(0x0800_0000)
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "8",
            "--max-filesize",
            "262144",
            "--proto",
            "=https",
            "https://api-hub-cloud.atk.pro/firmware/14139/4184/Mad68/list",
        ])
        .output()?;
    if !response.status.success() {
        return Err("O catálogo oficial de firmware não respondeu.".into());
    }
    #[derive(serde::Deserialize)]
    struct Catalogue {
        data: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        version: serde_json::Value,
    }
    let result: Catalogue = serde_json::from_slice(&response.stdout)?;
    Ok(result
        .data
        .into_iter()
        .filter_map(|item| match item.version {
            serde_json::Value::String(value) => Some(value),
            serde_json::Value::Number(value) => Some(value.to_string()),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_model_and_declared_size() {
        let bytes = [
            0x37, 0x3b, 0x10, 0x58, 0x37, 0x3b, 0x20, 0x24, 1, 6, 0, 0, 0, 1, 0xaa, 0x12, 0x34,
            0x56, 0x78,
        ];
        let image = PackageInfo::parse(&bytes).unwrap();
        assert_eq!(image.version, "1.06");
        assert_eq!(image.payload_length, 1);
        assert_eq!(image.checksum, 0x12345678);
        let mut foreign = bytes;
        foreign[3] = 0x59;
        assert!(PackageInfo::parse(&foreign).is_err());
        assert!(PackageInfo::parse(&bytes[..18]).is_err());
    }
}
