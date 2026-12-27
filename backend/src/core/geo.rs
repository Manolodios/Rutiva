//! Geospatial helpers + UTC/local timezone utilities.

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

pub const EARTH_RADIUS_M: f64 = 6_371_000.0;

pub fn utcnow() -> DateTime<Utc> {
    Utc::now()
}

pub fn parse_tz(tz_name: &str) -> Tz {
    tz_name.parse::<Tz>().unwrap_or(chrono_tz::UTC)
}

pub fn local_today(tz_name: &str) -> NaiveDate {
    let tz = parse_tz(tz_name);
    Utc::now().with_timezone(&tz).date_naive()
}

pub fn local_date(value: DateTime<Utc>, tz_name: &str) -> NaiveDate {
    let tz = parse_tz(tz_name);
    value.with_timezone(&tz).date_naive()
}

pub fn local_day_start_utc(day: Option<NaiveDate>, tz_name: &str) -> DateTime<Utc> {
    let tz = parse_tz(tz_name);
    let d = day.unwrap_or_else(|| local_today(tz_name));
    let naive = d.and_time(NaiveTime::MIN);
    tz.from_local_datetime(&naive)
        .earliest()
        .or_else(|| tz.from_local_datetime(&naive).latest())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&naive))
}

pub fn seconds_until_next_midnight(tz_name: &str, now: Option<DateTime<Utc>>) -> f64 {
    let tz = parse_tz(tz_name);
    let current = now.unwrap_or_else(Utc::now).with_timezone(&tz);
    let tomorrow_date = current.date_naive() + Duration::days(1);
    let tomorrow_naive = tomorrow_date.and_time(NaiveTime::MIN);
    let tomorrow = tz
        .from_local_datetime(&tomorrow_naive)
        .earliest()
        .or_else(|| tz.from_local_datetime(&tomorrow_naive).latest())
        .unwrap_or_else(|| current + Duration::days(1));
    let secs = (tomorrow.with_timezone(&Utc) - current.with_timezone(&Utc)).num_milliseconds() as f64
        / 1000.0;
    secs.max(1.0)
}

pub fn iso_utc(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
}

pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let p1 = lat1.to_radians();
    let p2 = lat2.to_radians();
    let dphi = (lat2 - lat1).to_radians();
    let dlambda = (lon2 - lon1).to_radians();
    let a = (dphi / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dlambda / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.min(1.0).sqrt().asin()
}

pub fn implied_speed_kmh(distance_m: f64, seconds: f64) -> f64 {
    if seconds <= 0.0 {
        return f64::INFINITY;
    }
    (distance_m / seconds) * 3.6
}

pub fn valid_coordinates(lat: f64, lon: f64) -> bool {
    (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}
