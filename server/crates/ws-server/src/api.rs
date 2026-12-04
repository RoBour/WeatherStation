//! HTTP API és a beágyazott webes felület.

use std::sync::{Arc, Mutex};

use axum::extract::rejection::JsonRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use ws_contracts::*;
use ws_core::{
    PressureTrend, battery_percent, dew_point_c, outlook_hu, plausible, sea_level_pressure_hpa,
};
use ws_storage::{IngestBatch, Reading, Storage};

use crate::config::{Config, valid_device_id};

const INDEX_HTML: &str = include_str!("../web/index.html");
/// Ennél régebbi pufferelt mérést nem fogadunk el (az állomás órája hibás lehet)
const MAX_AGE_S: u32 = 14 * 86400;
/// A diagramonkénti pontok felső korlátja
const MAX_POINTS: i64 = 800;

#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

struct Inner {
    storage: Mutex<Storage>,
    cfg: Config,
}

impl AppState {
    pub fn new(storage: Storage, cfg: Config) -> Self {
        Self {
            inner: Arc::new(Inner {
                storage: Mutex::new(storage),
                cfg,
            }),
        }
    }

    pub fn cfg(&self) -> &Config {
        &self.inner.cfg
    }

    /// Adatbázis-művelet egy blokkolható szálon
    pub async fn db<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Storage) -> ws_storage::Result<T> + Send + 'static,
    {
        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || {
            let mut s = inner.storage.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut s)
        })
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?
        .map_err(|e| ApiError::internal(e.to_string()))
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/api/v1/health", get(health))
        .route("/api/v1/ingest", post(ingest))
        .route("/api/v1/current", get(current))
        .route("/api/v1/history", get(history))
        .route("/api/v1/devices", get(devices))
        .with_state(state)
}

// ---------- hibák ----------

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
    fn internal(message: String) -> Self {
        tracing::error!("belső hiba: {message}");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "belső hiba")
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorResponse {
                error: self.message,
            }),
        )
            .into_response()
    }
}

fn now_s() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn round(v: f64, decimals: i32) -> f64 {
    let m = 10f64.powi(decimals);
    (v * m).round() / m
}

// ---------- oldalak ----------

async fn index() -> impl IntoResponse {
    ([(header::CACHE_CONTROL, "no-cache")], Html(INDEX_HTML))
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

// ---------- adatfogadás ----------

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

/// Időben állandó összehasonlítás, hogy a token ne legyen kitalálható a válaszidőből
fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn to_stored(r: &IngestReading, now: i64) -> Reading {
    Reading {
        ts: now - i64::from(r.age_s),
        temp_c: plausible(r.t, -60.0, 70.0),
        rh_pct: plausible(r.rh, 0.0, 100.0),
        pressure_hpa: plausible(r.p, 300.0, 1100.0),
        vbat: plausible(r.vbat, 0.0, 6.0),
        vsol: plausible(r.vsol, 0.0, 12.0),
        tbox_c: plausible(r.tbox, -60.0, 100.0),
        rain_tips: r.rain_tips.map(i64::from),
        wind_avg_ms: plausible(r.wind_avg, 0.0, 100.0),
        wind_gust_ms: plausible(r.wind_gust, 0.0, 120.0),
        wind_dir_deg: plausible(r.wind_dir, 0.0, 360.0),
        extra: (!r.extra.is_empty())
            .then(|| serde_json::Value::Object(r.extra.clone()).to_string()),
    }
}

async fn ingest(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Result<Json<IngestRequest>, JsonRejection>,
) -> Result<Json<IngestResponse>, ApiError> {
    let Json(req) = body.map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, e.body_text()))?;
    if !valid_device_id(&req.device) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "érvénytelen eszközazonosító",
        ));
    }
    let cfg = state.cfg();
    let authorized = match (cfg.device(&req.device), bearer(&headers)) {
        (Some(d), Some(t)) => ct_eq(&d.token, t),
        _ => false,
    };
    if !authorized {
        tracing::warn!(
            "elutasított adatküldés: {} (ismeretlen eszköz vagy hibás token – WS_DEVICES)",
            req.device
        );
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "ismeretlen eszköz vagy hibás token",
        ));
    }

    let now = now_s();
    let status = req.status.clone().unwrap_or_default();
    let skipped = req.readings.iter().filter(|r| r.age_s > MAX_AGE_S).count();
    let batch = IngestBatch {
        device_id: req.device.clone(),
        received_at: now,
        fw: req.fw.clone(),
        boot: req.boot.map(i64::from),
        rssi: status.rssi.map(i64::from),
        wake_ms: status.wake_ms.map(i64::from),
        sensor: status.sensor.clone(),
        dropped: status.dropped.map(i64::from),
        errors: status.errors.join(","),
        readings: req
            .readings
            .iter()
            .filter(|r| r.age_s <= MAX_AGE_S)
            .map(|r| to_stored(r, now))
            .collect(),
    };
    let received = req.readings.len();
    let accepted = state.db(move |s| s.record_ingest(&batch)).await?;
    tracing::info!(
        "{}: {accepted}/{received} mérés{}{}",
        req.device,
        if skipped > 0 {
            format!(", {skipped} túl régi")
        } else {
            String::new()
        },
        if status.errors.is_empty() {
            String::new()
        } else {
            format!(", hibák: {}", status.errors.join(","))
        }
    );

    let config = (cfg.measure_s.is_some() || cfg.send_s.is_some()).then_some(DeviceConfig {
        measure_s: cfg.measure_s,
        send_s: cfg.send_s,
    });
    Ok(Json(IngestResponse {
        server_time: now,
        accepted,
        config,
    }))
}

// ---------- lekérdezések ----------

#[derive(Debug, Deserialize)]
struct DeviceQuery {
    device: Option<String>,
}

/// A kért, vagy ha nincs megadva, a legutóbb jelentkezett állomás
async fn resolve_device(
    state: &AppState,
    requested: Option<String>,
) -> Result<ws_storage::Device, ApiError> {
    let found = state
        .db(move |s| match requested {
            Some(id) => s.device(&id),
            None => Ok(s.devices()?.into_iter().next()),
        })
        .await?;
    found.ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "még nem érkezett adat ettől az állomástól",
        )
    })
}

fn device_info(d: ws_storage::Device, readings_total: i64) -> DeviceInfo {
    DeviceInfo {
        id: d.id,
        first_seen: d.first_seen,
        last_seen: d.last_seen,
        fw: d.fw,
        boot: d.boot.map(|v| v as u32),
        rssi: d.rssi.map(|v| v as i32),
        wake_ms: d.wake_ms.map(|v| v as u32),
        sensor: d.sensor,
        dropped: d.dropped.map(|v| v as u32),
        errors: d.errors,
        readings_total,
    }
}

fn sea_level(cfg: &Config, r: &Reading) -> Option<f64> {
    r.pressure_hpa
        .map(|p| sea_level_pressure_hpa(p, cfg.altitude_m, r.temp_c.unwrap_or(15.0)))
}

async fn current(
    State(state): State<AppState>,
    Query(q): Query<DeviceQuery>,
) -> Result<Json<CurrentResponse>, ApiError> {
    let dev = resolve_device(&state, q.device).await?;
    let id = dev.id.clone();
    let now = now_s();
    let day_start = jiff::Timestamp::from_second(now)
        .ok()
        .and_then(|t| t.to_zoned(state.cfg().tz.clone()).start_of_day().ok())
        .map(|z| z.timestamp().as_second())
        .unwrap_or(now - 86400);

    let (latest, earlier, today, total) = state
        .db(move |s| {
            let latest = s.latest_reading(&id)?;
            let earlier = match &latest {
                Some(l) => s.reading_near(&id, l.ts - 3 * 3600, 20 * 60)?,
                None => None,
            };
            let today = s.range_stats(&id, day_start, i64::MAX)?;
            let total = s.reading_count(&id)?;
            Ok((latest, earlier, today, total))
        })
        .await?;

    let cfg = state.cfg();
    let reading = latest.as_ref().map(|r| CurrentReading {
        ts: r.ts,
        temp_c: r.temp_c.map(|v| round(v, 2)),
        rh_pct: r.rh_pct.map(|v| round(v, 1)),
        dew_point_c: r
            .temp_c
            .zip(r.rh_pct)
            .and_then(|(t, rh)| dew_point_c(t, rh))
            .map(|v| round(v, 1)),
        pressure_hpa: r.pressure_hpa.map(|v| round(v, 2)),
        sea_level_hpa: sea_level(cfg, r).map(|v| round(v, 1)),
    });
    let pressure = match (
        latest.as_ref().and_then(|r| sea_level(cfg, r)),
        earlier.as_ref().and_then(|r| sea_level(cfg, r)),
    ) {
        (Some(now_p), Some(then_p)) => {
            let delta = now_p - then_p;
            let trend = PressureTrend::from_delta_3h(delta);
            Some(PressureInfo {
                delta_3h_hpa: round(delta, 1),
                trend,
                arrow: trend.arrow(),
                outlook: outlook_hu(now_p, trend),
            })
        }
        _ => None,
    };
    let battery = latest.as_ref().and_then(|r| {
        r.vbat.map(|v| BatteryInfo {
            vbat: round(v, 3),
            percent: battery_percent(v),
            vsol: r.vsol.map(|s| round(s, 2)),
            charging_likely: r.vsol.is_some_and(|s| s > 4.2),
        })
    });

    Ok(Json(CurrentResponse {
        device: device_info(dev, total),
        reading,
        today: DayStats {
            temp_min_c: today.temp_min_c.map(|v| round(v, 1)),
            temp_max_c: today.temp_max_c.map(|v| round(v, 1)),
            rh_min_pct: today.rh_min_pct.map(|v| round(v, 0)),
            rh_max_pct: today.rh_max_pct.map(|v| round(v, 0)),
        },
        pressure,
        battery,
    }))
}

#[derive(Debug, Deserialize)]
struct HistoryQuery {
    device: Option<String>,
    /// az utolsó ennyi óra (alapérték: 24)
    hours: Option<i64>,
    from: Option<i64>,
    to: Option<i64>,
    /// vödörméret másodpercben; ha nincs megadva, a szerver választ
    bucket: Option<i64>,
}

/// Olyan „kerek" vödörméret, amellyel a pontok száma legfeljebb MAX_POINTS
fn auto_bucket(span_s: i64) -> i64 {
    const STEPS: [i64; 10] = [0, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200, 86400];
    // 5 perces mérésekkel a nyers adat ~2,8 napig fér bele
    STEPS
        .into_iter()
        .find(|&b| span_s / b.max(300) <= MAX_POINTS)
        .unwrap_or(86400)
}

async fn history(
    State(state): State<AppState>,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<HistoryResponse>, ApiError> {
    let dev = resolve_device(&state, q.device).await?;
    let to = q.to.unwrap_or_else(|| now_s() + 60);
    let hours = q.hours.unwrap_or(24).clamp(1, 24 * 366 * 5);
    let from = q.from.unwrap_or(to - hours * 3600);
    if from >= to {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "a from értéknek kisebbnek kell lennie, mint a to",
        ));
    }
    let bucket = q
        .bucket
        .unwrap_or_else(|| auto_bucket(to - from))
        .clamp(0, 86400 * 31);
    let id = dev.id;
    let points = state.db(move |s| s.history(&id, from, to, bucket)).await?;

    let cfg = state.cfg();
    let mut out = HistoryResponse {
        bucket_s: bucket,
        ..Default::default()
    };
    for p in points {
        out.ts.push(p.ts);
        out.temp_c.push(p.temp_c.map(|v| round(v, 2)));
        out.rh_pct.push(p.rh_pct.map(|v| round(v, 1)));
        out.dew_point_c.push(
            p.temp_c
                .zip(p.rh_pct)
                .and_then(|(t, rh)| dew_point_c(t, rh))
                .map(|v| round(v, 1)),
        );
        out.sea_level_hpa.push(p.pressure_hpa.map(|pr| {
            round(
                sea_level_pressure_hpa(pr, cfg.altitude_m, p.temp_c.unwrap_or(15.0)),
                2,
            )
        }));
        out.vbat.push(p.vbat.map(|v| round(v, 3)));
        out.vsol.push(p.vsol.map(|v| round(v, 2)));
    }
    Ok(Json(out))
}

async fn devices(State(state): State<AppState>) -> Result<Json<Vec<DeviceInfo>>, ApiError> {
    let list = state
        .db(|s| {
            let mut out = Vec::new();
            for d in s.devices()? {
                let n = s.reading_count(&d.id)?;
                out.push((d, n));
            }
            Ok(out)
        })
        .await?;
    Ok(Json(
        list.into_iter().map(|(d, n)| device_info(d, n)).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use tower::ServiceExt;

    const TOKEN: &str = "0123456789abcdef0123";

    fn app() -> Router {
        let cfg = Config::from_lookup(|k| match k {
            "WS_DEVICES" => Some(format!("ws-kert-01:{TOKEN}")),
            "WS_ALTITUDE_M" => Some("100".into()),
            "WS_MEASURE_S" => Some("300".into()),
            _ => None,
        })
        .unwrap();
        router(AppState::new(Storage::open_in_memory().unwrap(), cfg))
    }

    async fn send(app: &Router, req: Request<Body>) -> (StatusCode, serde_json::Value) {
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
        )
    }

    fn ingest_req(token: &str, body: &str) -> Request<Body> {
        Request::post("/api/v1/ingest")
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::from(body.to_owned()))
            .unwrap()
    }

    // A firmware által ténylegesen küldött formátum (firmware/src/uplink.cpp)
    const PAYLOAD: &str = r#"{"device":"ws-kert-01","fw":"0.1.0","boot":12,
        "readings":[
          {"age_s":10800,"t":10.00,"rh":60.0,"p":1000.00,"vbat":3.950},
          {"age_s":300,"t":12.50,"rh":55.0,"p":997.00,"vbat":3.900,"vsol":5.10},
          {"age_s":0,"t":12.80,"rh":54.0,"p":996.50,"vbat":3.910,"vsol":5.20,"lux":1234}
        ],
        "status":{"rssi":-67,"wake_ms":1180,"sensor":"BME280","dropped":0,"errors":["wifi"]}}"#;

    #[tokio::test]
    async fn ingest_then_current_and_history() {
        let app = app();
        let (st, body) = send(&app, ingest_req(TOKEN, PAYLOAD)).await;
        assert_eq!(st, StatusCode::OK, "{body}");
        assert_eq!(body["accepted"], 3);
        assert_eq!(body["config"]["measure_s"], 300);
        assert!(body["config"].get("send_s").is_none());
        assert!(body["server_time"].as_i64().unwrap() > 1_700_000_000);

        let (st, cur) = send(
            &app,
            Request::get("/api/v1/current").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{cur}");
        assert_eq!(cur["device"]["id"], "ws-kert-01");
        assert_eq!(cur["device"]["errors"][0], "wifi");
        assert_eq!(cur["device"]["readings_total"], 3);
        assert_eq!(cur["reading"]["temp_c"], 12.8);
        assert!(cur["reading"]["dew_point_c"].as_f64().unwrap() < 12.8);
        // 100 m magasság: a tengerszinti nyomás ~12 hPa-lal nagyobb
        let slp = cur["reading"]["sea_level_hpa"].as_f64().unwrap();
        assert!((1007.0..1010.0).contains(&slp), "{slp}");
        assert_eq!(cur["pressure"]["trend"], "falling_fast");
        assert_eq!(cur["battery"]["charging_likely"], true);

        let (st, h) = send(
            &app,
            Request::get("/api/v1/history?hours=6")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{h}");
        assert_eq!(h["bucket_s"], 0);
        assert_eq!(h["ts"].as_array().unwrap().len(), 3);
        assert_eq!(h["vsol"][0], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn ingest_rejects_wrong_token_unknown_device_and_bad_json() {
        let app = app();
        let (st, _) = send(&app, ingest_req("rossz-token-rossz-token", PAYLOAD)).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);
        let other = PAYLOAD.replace("ws-kert-01", "ws-masik");
        let (st, _) = send(&app, ingest_req(TOKEN, &other)).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);
        let (st, body) = send(&app, ingest_req(TOKEN, "{nem json")).await;
        assert_eq!(st, StatusCode::BAD_REQUEST);
        assert!(body["error"].is_string());
    }

    #[tokio::test]
    async fn implausible_and_too_old_values_are_dropped() {
        let app = app();
        let body = r#"{"device":"ws-kert-01","readings":[
            {"age_s":0,"t":150.0,"rh":-5,"p":1000},
            {"age_s":9999999,"t":20.0}]}"#;
        let (st, res) = send(&app, ingest_req(TOKEN, body)).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(res["accepted"], 1);
        let (_, cur) = send(
            &app,
            Request::get("/api/v1/current").body(Body::empty()).unwrap(),
        )
        .await;
        assert!(cur["reading"]["temp_c"].is_null());
        assert!(cur["reading"]["rh_pct"].is_null());
    }

    #[tokio::test]
    async fn empty_database_and_index_page() {
        let app = app();
        let (st, _) = send(
            &app,
            Request::get("/api/v1/current").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND);
        let res = app
            .clone()
            .oneshot(Request::get("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let (st, h) = send(
            &app,
            Request::get("/api/v1/health").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(h["status"], "ok");
    }

    #[test]
    fn auto_bucket_keeps_points_bounded() {
        assert_eq!(auto_bucket(24 * 3600), 0);
        for days in [1, 3, 7, 30, 365, 1500] {
            let span = days * 86400;
            let b = auto_bucket(span);
            assert!(
                span / b.max(300) <= MAX_POINTS || b == 86400,
                "{days} nap -> {b}"
            );
        }
    }
}
