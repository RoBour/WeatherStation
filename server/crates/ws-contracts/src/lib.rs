//! Az API adatszerkezetei. Az állomás csomagja: docs/RENDSZERTERV.md 4.3.
//! Az F4-ben ezekből generálódnak a TypeScript típusok (ts-rs).

use serde::{Deserialize, Serialize};
use ws_core::PressureTrend;

// ---------- állomás -> szerver ----------

#[derive(Debug, Clone, Deserialize)]
pub struct IngestRequest {
    pub device: String,
    #[serde(default)]
    pub fw: Option<String>,
    #[serde(default)]
    pub boot: Option<u32>,
    #[serde(default)]
    pub readings: Vec<IngestReading>,
    #[serde(default)]
    pub status: Option<IngestStatus>,
}

/// Egy mérés. Minden mérőmező opcionális; az ismeretlen mezők az `extra`-ba kerülnek.
#[derive(Debug, Clone, Deserialize)]
pub struct IngestReading {
    /// Hány másodperce készült a mérés (a küldéshez képest)
    pub age_s: u32,
    pub t: Option<f64>,
    pub rh: Option<f64>,
    pub p: Option<f64>,
    pub vbat: Option<f64>,
    pub vsol: Option<f64>,
    pub tbox: Option<f64>,
    pub rain_tips: Option<u32>,
    pub wind_avg: Option<f64>,
    pub wind_gust: Option<f64>,
    pub wind_dir: Option<f64>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct IngestStatus {
    pub rssi: Option<i32>,
    pub wake_ms: Option<u32>,
    pub sensor: Option<String>,
    pub dropped: Option<u32>,
    #[serde(default)]
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IngestResponse {
    pub server_time: i64,
    pub accepted: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<DeviceConfig>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measure_s: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send_s: Option<u32>,
}

// ---------- szerver -> UI ----------

#[derive(Debug, Clone, Serialize)]
pub struct CurrentResponse {
    pub device: DeviceInfo,
    pub reading: Option<CurrentReading>,
    pub today: DayStats,
    pub pressure: Option<PressureInfo>,
    pub battery: Option<BatteryInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CurrentReading {
    pub ts: i64,
    pub temp_c: Option<f64>,
    pub rh_pct: Option<f64>,
    pub dew_point_c: Option<f64>,
    pub pressure_hpa: Option<f64>,
    pub sea_level_hpa: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DayStats {
    pub temp_min_c: Option<f64>,
    pub temp_max_c: Option<f64>,
    pub rh_min_pct: Option<f64>,
    pub rh_max_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PressureInfo {
    /// a tengerszinti nyomás változása 3 óra alatt
    pub delta_3h_hpa: f64,
    pub trend: PressureTrend,
    pub arrow: &'static str,
    pub outlook: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatteryInfo {
    pub vbat: f64,
    pub percent: u8,
    pub vsol: Option<f64>,
    pub charging_likely: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceInfo {
    pub id: String,
    pub first_seen: i64,
    pub last_seen: i64,
    pub fw: Option<String>,
    pub boot: Option<u32>,
    pub rssi: Option<i32>,
    pub wake_ms: Option<u32>,
    pub sensor: Option<String>,
    pub dropped: Option<u32>,
    pub errors: Vec<String>,
    pub readings_total: i64,
}

/// Oszlopos idősor (a diagramkönyvtárak így szeretik): minden tömb azonos hosszú.
#[derive(Debug, Clone, Default, Serialize)]
pub struct HistoryResponse {
    pub bucket_s: i64,
    pub ts: Vec<i64>,
    pub temp_c: Vec<Option<f64>>,
    pub dew_point_c: Vec<Option<f64>>,
    pub rh_pct: Vec<Option<f64>>,
    pub sea_level_hpa: Vec<Option<f64>>,
    pub vbat: Vec<Option<f64>>,
    pub vsol: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorResponse {
    pub error: String,
}
