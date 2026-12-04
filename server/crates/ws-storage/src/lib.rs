//! SQLite tárolás: migrációk, mérések, állomások, lekérdezések.
//!
//! Az idő mindenhol Unix-másodperc (UTC). A nyers mérések nem törlődnek:
//! 5 perces adatból évente ~105 ezer sor keletkezik, ez néhány MB.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("az adatbázis sémája ({found}) újabb, mint amit ez a verzió ismer ({supported})")]
    SchemaTooNew { found: i64, supported: i64 },
    #[error("mentés: {0}")]
    Backup(String),
}

pub type Result<T> = std::result::Result<T, StorageError>;

/// Sorrendben futó migrációk; az index + 1 a séma verziója (`PRAGMA user_version`).
const MIGRATIONS: &[&str] = &[
    // 1: állomások, mérések, állomásállapot
    r#"
    CREATE TABLE devices (
        id          TEXT PRIMARY KEY,
        first_seen  INTEGER NOT NULL,
        last_seen   INTEGER NOT NULL,
        fw          TEXT,
        boot        INTEGER,
        rssi        INTEGER,
        wake_ms     INTEGER,
        sensor      TEXT,
        dropped     INTEGER,
        errors      TEXT NOT NULL DEFAULT ''
    );

    CREATE TABLE readings (
        device_id     TEXT NOT NULL REFERENCES devices(id),
        ts            INTEGER NOT NULL,
        temp_c        REAL,
        rh_pct        REAL,
        pressure_hpa  REAL,
        vbat          REAL,
        vsol          REAL,
        tbox_c        REAL,
        rain_tips     INTEGER,
        wind_avg_ms   REAL,
        wind_gust_ms  REAL,
        wind_dir_deg  REAL,
        extra         TEXT,
        received_at   INTEGER NOT NULL,
        PRIMARY KEY (device_id, ts)
    ) WITHOUT ROWID;

    CREATE TABLE device_status (
        device_id  TEXT NOT NULL REFERENCES devices(id),
        ts         INTEGER NOT NULL,
        boot       INTEGER,
        rssi       INTEGER,
        wake_ms    INTEGER,
        dropped    INTEGER,
        errors     TEXT NOT NULL DEFAULT '',
        PRIMARY KEY (device_id, ts)
    ) WITHOUT ROWID;
    "#,
];

/// Egy tárolt mérés
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    pub ts: i64,
    pub temp_c: Option<f64>,
    pub rh_pct: Option<f64>,
    pub pressure_hpa: Option<f64>,
    pub vbat: Option<f64>,
    pub vsol: Option<f64>,
    pub tbox_c: Option<f64>,
    pub rain_tips: Option<i64>,
    pub wind_avg_ms: Option<f64>,
    pub wind_gust_ms: Option<f64>,
    pub wind_dir_deg: Option<f64>,
    /// JSON-objektum a még nem ismert mezőkkel
    pub extra: Option<String>,
}

/// Egy beérkezett csomag, már abszolút időbélyegekkel
#[derive(Debug, Clone, Default)]
pub struct IngestBatch {
    pub device_id: String,
    pub received_at: i64,
    pub fw: Option<String>,
    pub boot: Option<i64>,
    pub rssi: Option<i64>,
    pub wake_ms: Option<i64>,
    pub sensor: Option<String>,
    pub dropped: Option<i64>,
    /// vesszővel elválasztott hibakódok
    pub errors: String,
    pub readings: Vec<Reading>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub first_seen: i64,
    pub last_seen: i64,
    pub fw: Option<String>,
    pub boot: Option<i64>,
    pub rssi: Option<i64>,
    pub wake_ms: Option<i64>,
    pub sensor: Option<String>,
    pub dropped: Option<i64>,
    pub errors: Vec<String>,
}

/// Min/max egy időszakra
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RangeStats {
    pub temp_min_c: Option<f64>,
    pub temp_max_c: Option<f64>,
    pub rh_min_pct: Option<f64>,
    pub rh_max_pct: Option<f64>,
}

/// Idősor egy pontja (vödrös átlag)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HistoryPoint {
    pub ts: i64,
    pub temp_c: Option<f64>,
    pub rh_pct: Option<f64>,
    pub pressure_hpa: Option<f64>,
    pub vbat: Option<f64>,
    pub vsol: Option<f64>,
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    /// Az adatbázisfájl megnyitása (szükség esetén létrehozása) és migrálása
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    /// Memóriabeli adatbázis, tesztekhez
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let mut s = Self { conn };
        s.migrate()?;
        Ok(s)
    }

    fn migrate(&mut self) -> Result<()> {
        let supported = MIGRATIONS.len() as i64;
        let found: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        if found > supported {
            return Err(StorageError::SchemaTooNew { found, supported });
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// Egy csomag mentése egy tranzakcióban. Az azonos időbélyegű ismételt
    /// mérést (pl. elveszett válasz utáni újraküldés) figyelmen kívül hagyja.
    /// Visszaadja az újonnan eltárolt mérések számát.
    pub fn record_ingest(&mut self, b: &IngestBatch) -> Result<usize> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO devices (id, first_seen, last_seen, fw, boot, rssi, wake_ms, sensor, dropped, errors)
             VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                last_seen = excluded.last_seen,
                fw = COALESCE(excluded.fw, fw),
                boot = COALESCE(excluded.boot, boot),
                rssi = COALESCE(excluded.rssi, rssi),
                wake_ms = COALESCE(excluded.wake_ms, wake_ms),
                sensor = COALESCE(excluded.sensor, sensor),
                dropped = COALESCE(excluded.dropped, dropped),
                errors = excluded.errors",
            params![
                b.device_id, b.received_at, b.fw, b.boot, b.rssi, b.wake_ms, b.sensor, b.dropped,
                b.errors
            ],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO device_status (device_id, ts, boot, rssi, wake_ms, dropped, errors)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![b.device_id, b.received_at, b.boot, b.rssi, b.wake_ms, b.dropped, b.errors],
        )?;
        let mut accepted = 0;
        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO readings
                 (device_id, ts, temp_c, rh_pct, pressure_hpa, vbat, vsol, tbox_c,
                  rain_tips, wind_avg_ms, wind_gust_ms, wind_dir_deg, extra, received_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            )?;
            for r in &b.readings {
                accepted += stmt.execute(params![
                    b.device_id,
                    r.ts,
                    r.temp_c,
                    r.rh_pct,
                    r.pressure_hpa,
                    r.vbat,
                    r.vsol,
                    r.tbox_c,
                    r.rain_tips,
                    r.wind_avg_ms,
                    r.wind_gust_ms,
                    r.wind_dir_deg,
                    r.extra,
                    b.received_at
                ])?;
            }
        }
        tx.commit()?;
        Ok(accepted)
    }

    fn device_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Device> {
        let errors: String = r.get(9)?;
        Ok(Device {
            id: r.get(0)?,
            first_seen: r.get(1)?,
            last_seen: r.get(2)?,
            fw: r.get(3)?,
            boot: r.get(4)?,
            rssi: r.get(5)?,
            wake_ms: r.get(6)?,
            sensor: r.get(7)?,
            dropped: r.get(8)?,
            errors: errors
                .split(',')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        })
    }

    const DEVICE_COLS: &'static str =
        "id, first_seen, last_seen, fw, boot, rssi, wake_ms, sensor, dropped, errors";

    /// Az összes állomás, a legutóbb jelentkezett elöl
    pub fn devices(&self) -> Result<Vec<Device>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {} FROM devices ORDER BY last_seen DESC",
            Self::DEVICE_COLS
        ))?;
        let rows = stmt.query_map([], Self::device_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn device(&self, id: &str) -> Result<Option<Device>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {} FROM devices WHERE id = ?1", Self::DEVICE_COLS),
                [id],
                Self::device_from_row,
            )
            .optional()?)
    }

    pub fn reading_count(&self, device_id: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM readings WHERE device_id = ?1",
            [device_id],
            |r| r.get(0),
        )?)
    }

    fn reading_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Reading> {
        Ok(Reading {
            ts: r.get(0)?,
            temp_c: r.get(1)?,
            rh_pct: r.get(2)?,
            pressure_hpa: r.get(3)?,
            vbat: r.get(4)?,
            vsol: r.get(5)?,
            tbox_c: r.get(6)?,
            rain_tips: r.get(7)?,
            wind_avg_ms: r.get(8)?,
            wind_gust_ms: r.get(9)?,
            wind_dir_deg: r.get(10)?,
            extra: r.get(11)?,
        })
    }

    const READING_COLS: &'static str = "ts, temp_c, rh_pct, pressure_hpa, vbat, vsol, tbox_c, \
         rain_tips, wind_avg_ms, wind_gust_ms, wind_dir_deg, extra";

    pub fn latest_reading(&self, device_id: &str) -> Result<Option<Reading>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM readings WHERE device_id = ?1 ORDER BY ts DESC LIMIT 1",
                    Self::READING_COLS
                ),
                [device_id],
                Self::reading_from_row,
            )
            .optional()?)
    }

    /// A `ts`-hez legközelebbi mérés, legfeljebb `tolerance_s` eltéréssel
    pub fn reading_near(
        &self,
        device_id: &str,
        ts: i64,
        tolerance_s: i64,
    ) -> Result<Option<Reading>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM readings
                     WHERE device_id = ?1 AND ts BETWEEN ?2 - ?3 AND ?2 + ?3
                     ORDER BY ABS(ts - ?2) LIMIT 1",
                    Self::READING_COLS
                ),
                params![device_id, ts, tolerance_s],
                Self::reading_from_row,
            )
            .optional()?)
    }

    /// Min/max a [from, to) időszakra
    pub fn range_stats(&self, device_id: &str, from: i64, to: i64) -> Result<RangeStats> {
        Ok(self.conn.query_row(
            "SELECT MIN(temp_c), MAX(temp_c), MIN(rh_pct), MAX(rh_pct)
             FROM readings WHERE device_id = ?1 AND ts >= ?2 AND ts < ?3",
            params![device_id, from, to],
            |r| {
                Ok(RangeStats {
                    temp_min_c: r.get(0)?,
                    temp_max_c: r.get(1)?,
                    rh_min_pct: r.get(2)?,
                    rh_max_pct: r.get(3)?,
                })
            },
        )?)
    }

    /// Idősor a [from, to) időszakra, `bucket_s` másodperces átlagokkal
    /// (`bucket_s` <= 1: nyers mérések)
    pub fn history(
        &self,
        device_id: &str,
        from: i64,
        to: i64,
        bucket_s: i64,
    ) -> Result<Vec<HistoryPoint>> {
        let b = bucket_s.max(1);
        let mut stmt = self.conn.prepare(
            "SELECT (ts / ?4) * ?4 AS bt, AVG(temp_c), AVG(rh_pct), AVG(pressure_hpa), AVG(vbat), AVG(vsol)
             FROM readings
             WHERE device_id = ?1 AND ts >= ?2 AND ts < ?3
             GROUP BY bt ORDER BY bt",
        )?;
        let rows = stmt.query_map(params![device_id, from, to, b], |r| {
            Ok(HistoryPoint {
                ts: r.get(0)?,
                temp_c: r.get(1)?,
                rh_pct: r.get(2)?,
                pressure_hpa: r.get(3)?,
                vbat: r.get(4)?,
                vsol: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Konzisztens másolat a teljes adatbázisról (futás közben is biztonságos)
    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            return Err(StorageError::Backup(format!(
                "{} már létezik",
                dest.display()
            )));
        }
        if let Some(dir) = dest.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        if let Err(e) = self
            .conn
            .execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])
        {
            let _ = std::fs::remove_file(dest);
            return Err(e.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(received_at: i64, readings: Vec<Reading>) -> IngestBatch {
        IngestBatch {
            device_id: "ws-1".into(),
            received_at,
            fw: Some("0.1.0".into()),
            boot: Some(7),
            rssi: Some(-70),
            wake_ms: Some(1200),
            sensor: Some("BME280".into()),
            dropped: Some(0),
            errors: "wifi,http".into(),
            readings,
        }
    }

    fn reading(ts: i64, t: f64) -> Reading {
        Reading {
            ts,
            temp_c: Some(t),
            rh_pct: Some(50.0),
            pressure_hpa: Some(1000.0),
            ..Default::default()
        }
    }

    #[test]
    fn migrates_to_latest_version() {
        let s = Storage::open_in_memory().unwrap();
        assert_eq!(s.schema_version().unwrap(), MIGRATIONS.len() as i64);
    }

    #[test]
    fn ingest_stores_readings_and_device_and_ignores_duplicates() {
        let mut s = Storage::open_in_memory().unwrap();
        let n = s
            .record_ingest(&batch(1000, vec![reading(700, 1.0), reading(1000, 2.0)]))
            .unwrap();
        assert_eq!(n, 2);
        // újraküldés: az azonos időbélyegű mérés nem duplikálódik
        let n = s
            .record_ingest(&batch(1300, vec![reading(1000, 2.0), reading(1300, 3.0)]))
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(s.reading_count("ws-1").unwrap(), 3);

        let d = s.device("ws-1").unwrap().unwrap();
        assert_eq!(d.first_seen, 1000);
        assert_eq!(d.last_seen, 1300);
        assert_eq!(d.errors, vec!["wifi", "http"]);
        assert_eq!(s.devices().unwrap().len(), 1);

        assert_eq!(s.latest_reading("ws-1").unwrap().unwrap().temp_c, Some(3.0));
        assert_eq!(s.reading_near("ws-1", 990, 60).unwrap().unwrap().ts, 1000);
        assert!(s.reading_near("ws-1", 5000, 60).unwrap().is_none());
    }

    #[test]
    fn stats_and_history_buckets() {
        let mut s = Storage::open_in_memory().unwrap();
        let rs = (0..12).map(|i| reading(i * 300, i as f64)).collect();
        s.record_ingest(&batch(3600, rs)).unwrap();

        let st = s.range_stats("ws-1", 0, 3600).unwrap();
        assert_eq!(st.temp_min_c, Some(0.0));
        assert_eq!(st.temp_max_c, Some(11.0));

        let raw = s.history("ws-1", 0, 3600, 0).unwrap();
        assert_eq!(raw.len(), 12);
        let half_hours = s.history("ws-1", 0, 3600, 1800).unwrap();
        assert_eq!(half_hours.len(), 2);
        assert_eq!(half_hours[0].temp_c, Some(2.5)); // 0..5 átlaga
        assert_eq!(half_hours[1].ts, 1800);
    }

    #[test]
    fn backup_creates_a_copy() {
        let dir = std::env::temp_dir().join(format!("ws-storage-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Storage::open(&dir.join("ws.db")).unwrap();
        s.record_ingest(&batch(100, vec![reading(100, 1.0)]))
            .unwrap();
        let dest = dir.join("backup.db");
        s.backup_to(&dest).unwrap();
        let copy = Storage::open(&dest).unwrap();
        assert_eq!(copy.reading_count("ws-1").unwrap(), 1);
        assert!(s.backup_to(&dest).is_err());
        drop(copy);
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
