//! Beállítások környezeti változókból (a Container Manager felületén szerkeszthetők).
//!
//! | Változó          | Alapérték           | Jelentés                                           |
//! |------------------|---------------------|----------------------------------------------------|
//! | `WS_BIND`        | `0.0.0.0:8090`      | figyelő cím                                        |
//! | `WS_DATA_DIR`    | `./data`            | adatbázis és napi mentések (konténerben: `/data`)  |
//! | `WS_DEVICES`     | –                   | `azonosító:token` párok vesszővel elválasztva      |
//! | `WS_ALTITUDE_M`  | `0`                 | az állomás tengerszint feletti magassága (m)       |
//! | `WS_TZ`          | `Europe/Budapest`   | időzóna a napi statisztikákhoz                     |
//! | `WS_MEASURE_S`   | –                   | ha meg van adva: az állomás mérési intervalluma    |
//! | `WS_SEND_S`      | –                   | ha meg van adva: az állomás küldési intervalluma   |
//! | `WS_BACKUP_DAYS` | `7`                 | ennyi napi mentést tart meg (0: nincs mentés)      |

use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Device {
    pub id: String,
    pub token: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: SocketAddr,
    pub data_dir: PathBuf,
    pub devices: Vec<Device>,
    pub altitude_m: f64,
    pub tz: jiff::tz::TimeZone,
    pub measure_s: Option<u32>,
    pub send_s: Option<u32>,
    pub backup_days: u32,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let var = |k: &str| {
            get(k)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };

        let bind = var("WS_BIND")
            .unwrap_or_else(|| "0.0.0.0:8090".into())
            .parse()
            .map_err(|e| format!("WS_BIND: {e}"))?;
        let data_dir = PathBuf::from(var("WS_DATA_DIR").unwrap_or_else(|| "./data".into()));
        let devices = match var("WS_DEVICES") {
            Some(s) => parse_devices(&s)?,
            None => Vec::new(),
        };
        let altitude_m = match var("WS_ALTITUDE_M") {
            Some(s) => s
                .parse::<f64>()
                .map_err(|e| format!("WS_ALTITUDE_M: {e}"))?,
            None => 0.0,
        };
        if !(-500.0..=9000.0).contains(&altitude_m) {
            return Err(format!(
                "WS_ALTITUDE_M: valószínűtlen magasság: {altitude_m}"
            ));
        }
        let tz_name = var("WS_TZ").unwrap_or_else(|| "Europe/Budapest".into());
        let tz =
            jiff::tz::TimeZone::get(&tz_name).map_err(|e| format!("WS_TZ ({tz_name}): {e}"))?;
        let interval = |k: &str| -> Result<Option<u32>, String> {
            match var(k) {
                None => Ok(None),
                Some(s) => {
                    let v: u32 = s.parse().map_err(|e| format!("{k}: {e}"))?;
                    if !(30..=86400).contains(&v) {
                        return Err(format!("{k}: 30 és 86400 másodperc között kell lennie"));
                    }
                    Ok(Some(v))
                }
            }
        };
        let backup_days = match var("WS_BACKUP_DAYS") {
            Some(s) => s.parse().map_err(|e| format!("WS_BACKUP_DAYS: {e}"))?,
            None => 7,
        };
        Ok(Self {
            bind,
            data_dir,
            devices,
            altitude_m,
            tz,
            measure_s: interval("WS_MEASURE_S")?,
            send_s: interval("WS_SEND_S")?,
            backup_days,
        })
    }

    pub fn device(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }
}

pub fn valid_device_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn parse_devices(s: &str) -> Result<Vec<Device>, String> {
    let mut out: Vec<Device> = Vec::new();
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (id, token) = part.split_once(':').ok_or_else(|| {
            format!("WS_DEVICES: hiányzó token itt: \"{part}\" (formátum: azonosító:token)")
        })?;
        let (id, token) = (id.trim(), token.trim());
        if !valid_device_id(id) {
            return Err(format!(
                "WS_DEVICES: érvénytelen azonosító: \"{id}\" (betű, szám, - és _)"
            ));
        }
        if token.len() < 16 {
            return Err(format!(
                "WS_DEVICES: a(z) {id} tokenje túl rövid (legalább 16 karakter)"
            ));
        }
        if out.iter().any(|d| d.id == id) {
            return Err(format!("WS_DEVICES: kétszer szerepel: {id}"));
        }
        out.push(Device {
            id: id.into(),
            token: token.into(),
        });
    }
    Ok(out)
}

/// Véletlen, 32 hexa karakteres token
pub fn random_token() -> String {
    let mut buf = [0u8; 16];
    getrandom::fill(&mut buf).expect("az operációs rendszer véletlenszám-forrása nem elérhető");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(vars: &[(&str, &str)]) -> Result<Config, String> {
        let m: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|k| m.get(k).cloned())
    }

    #[test]
    fn defaults() {
        let c = cfg(&[]).unwrap();
        assert_eq!(c.bind.port(), 8090);
        assert!(c.devices.is_empty());
        assert_eq!(c.altitude_m, 0.0);
        assert_eq!(c.measure_s, None);
        assert_eq!(c.backup_days, 7);
    }

    #[test]
    fn parses_devices_and_values() {
        let c = cfg(&[
            (
                "WS_DEVICES",
                "ws-kert-01:0123456789abcdef0123, ws-2:fedcba9876543210fedc",
            ),
            ("WS_ALTITUDE_M", "112"),
            ("WS_MEASURE_S", "300"),
        ])
        .unwrap();
        assert_eq!(c.devices.len(), 2);
        assert_eq!(c.device("ws-2").unwrap().token, "fedcba9876543210fedc");
        assert_eq!(c.altitude_m, 112.0);
        assert_eq!(c.measure_s, Some(300));
    }

    #[test]
    fn rejects_bad_values() {
        assert!(cfg(&[("WS_DEVICES", "ws-1")]).is_err());
        assert!(cfg(&[("WS_DEVICES", "ws 1:0123456789abcdef")]).is_err());
        assert!(cfg(&[("WS_DEVICES", "ws-1:short")]).is_err());
        assert!(cfg(&[("WS_DEVICES", "a:0123456789abcdef,a:0123456789abcdef")]).is_err());
        assert!(cfg(&[("WS_MEASURE_S", "5")]).is_err());
        assert!(cfg(&[("WS_TZ", "Mars/Olympus")]).is_err());
    }

    #[test]
    fn random_tokens_differ() {
        let (a, b) = (random_token(), random_token());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
}
