//! Időjárási számítások I/O nélkül. Minden függvény tiszta, unit-tesztelhető.

use serde::Serialize;

/// Harmatpont (°C) a Magnus-képlettel (Sonntag-állandók), -45..60 °C között pontos.
pub fn dew_point_c(temp_c: f64, rh_pct: f64) -> Option<f64> {
    if !(0.0..=100.0).contains(&rh_pct) || rh_pct <= 0.0 {
        return None;
    }
    const A: f64 = 17.62;
    const B: f64 = 243.12;
    let gamma = (rh_pct / 100.0).ln() + A * temp_c / (B + temp_c);
    Some(B * gamma / (A - gamma))
}

/// Tengerszintre átszámított légnyomás (hPa) a nemzetközi barometrikus
/// magasságformulával, az aktuális hőmérséklettel korrigálva.
pub fn sea_level_pressure_hpa(station_hpa: f64, altitude_m: f64, temp_c: f64) -> f64 {
    if altitude_m == 0.0 {
        return station_hpa;
    }
    let h = 0.0065 * altitude_m;
    station_hpa * (1.0 - h / (temp_c + h + 273.15)).powf(-5.257)
}

/// A 3 órás nyomásváltozás besorolása (a WMO-gyakorlat küszöbeivel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PressureTrend {
    RisingFast,
    Rising,
    Steady,
    Falling,
    FallingFast,
}

impl PressureTrend {
    /// `delta_hpa`: a mostani és a 3 órával korábbi nyomás különbsége
    pub fn from_delta_3h(delta_hpa: f64) -> Self {
        match delta_hpa {
            d if d >= 3.5 => Self::RisingFast,
            d if d >= 1.0 => Self::Rising,
            d if d > -1.0 => Self::Steady,
            d if d > -3.5 => Self::Falling,
            _ => Self::FallingFast,
        }
    }

    pub fn arrow(self) -> &'static str {
        match self {
            Self::RisingFast => "⇈",
            Self::Rising => "↗",
            Self::Steady => "→",
            Self::Falling => "↘",
            Self::FallingFast => "⇊",
        }
    }
}

/// Egyszerű, a nyomásból és a trendből adódó kilátás (az F4-ben Zambretti váltja).
pub fn outlook_hu(sea_level_hpa: f64, trend: PressureTrend) -> &'static str {
    use PressureTrend::*;
    match trend {
        FallingFast => "Gyorsan eső nyomás – viharos, csapadékos idő várható",
        Falling if sea_level_hpa < 1005.0 => "Eső nyomás – csapadék valószínű",
        Falling => "Eső nyomás – romló idő",
        Steady if sea_level_hpa >= 1020.0 => "Tartósan magas nyomás – derült, száraz idő",
        Steady if sea_level_hpa < 1000.0 => {
            "Tartósan alacsony nyomás – változékony, csapadékos idő"
        }
        Steady => "Nincs jelentős változás",
        Rising if sea_level_hpa < 1005.0 => "Emelkedő nyomás – javuló idő",
        Rising => "Emelkedő nyomás – szép idő",
        RisingFast => "Gyorsan emelkedő nyomás – rövid javulás, szeles idő",
    }
}

/// Li-ion cella becsült töltöttsége (%) nyugalmi feszültségből, lineáris
/// interpolációval egy tipikus kisütési görbén. Terhelés alatt csak tájékoztató.
pub fn battery_percent(vbat: f64) -> u8 {
    const CURVE: [(f64, f64); 11] = [
        (3.30, 0.0),
        (3.50, 5.0),
        (3.61, 10.0),
        (3.69, 20.0),
        (3.75, 30.0),
        (3.79, 40.0),
        (3.83, 50.0),
        (3.88, 60.0),
        (3.95, 70.0),
        (4.04, 85.0),
        (4.18, 100.0),
    ];
    if vbat <= CURVE[0].0 {
        return 0;
    }
    for w in CURVE.windows(2) {
        let ((v0, p0), (v1, p1)) = (w[0], w[1]);
        if vbat <= v1 {
            return (p0 + (vbat - v0) / (v1 - v0) * (p1 - p0)).round() as u8;
        }
    }
    100
}

/// Hihetőségi ellenőrzés: a tartományon kívüli érték hiányzónak számít.
pub fn plausible(value: Option<f64>, min: f64, max: f64) -> Option<f64> {
    value.filter(|v| v.is_finite() && (min..=max).contains(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn dew_point_matches_reference_values() {
        // Referencia: 20 °C / 50 % -> 9,3 °C; 0 °C / 80 % -> -3,0 °C; 30 °C / 100 % -> 30 °C
        assert!(close(dew_point_c(20.0, 50.0).unwrap(), 9.3, 0.1));
        assert!(close(dew_point_c(0.0, 80.0).unwrap(), -3.0, 0.1));
        assert!(close(dew_point_c(30.0, 100.0).unwrap(), 30.0, 0.01));
        assert_eq!(dew_point_c(20.0, 0.0), None);
        assert_eq!(dew_point_c(20.0, 120.0), None);
    }

    #[test]
    fn sea_level_pressure_adds_about_12_hpa_per_100_m() {
        let p0 = sea_level_pressure_hpa(1000.0, 100.0, 15.0);
        assert!(close(p0, 1011.9, 0.3), "{p0}");
        assert_eq!(sea_level_pressure_hpa(1000.0, 0.0, 15.0), 1000.0);
    }

    #[test]
    fn trend_thresholds() {
        assert_eq!(PressureTrend::from_delta_3h(0.4), PressureTrend::Steady);
        assert_eq!(PressureTrend::from_delta_3h(-0.99), PressureTrend::Steady);
        assert_eq!(PressureTrend::from_delta_3h(1.5), PressureTrend::Rising);
        assert_eq!(PressureTrend::from_delta_3h(-2.0), PressureTrend::Falling);
        assert_eq!(
            PressureTrend::from_delta_3h(-4.0),
            PressureTrend::FallingFast
        );
        assert_eq!(PressureTrend::from_delta_3h(5.0), PressureTrend::RisingFast);
    }

    #[test]
    fn battery_curve_is_monotonic_and_clamped() {
        assert_eq!(battery_percent(3.0), 0);
        assert_eq!(battery_percent(4.3), 100);
        assert_eq!(battery_percent(3.83), 50);
        let mut last = 0;
        for mv in (3300..=4200).step_by(10) {
            let p = battery_percent(mv as f64 / 1000.0);
            assert!(p >= last);
            last = p;
        }
    }

    #[test]
    fn plausibility_filter() {
        assert_eq!(plausible(Some(25.0), -60.0, 70.0), Some(25.0));
        assert_eq!(plausible(Some(150.0), -60.0, 70.0), None);
        assert_eq!(plausible(Some(f64::NAN), -60.0, 70.0), None);
        assert_eq!(plausible(None, -60.0, 70.0), None);
    }
}
