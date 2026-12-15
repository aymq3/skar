//! City clocks: finds a city's time zone and tells its current time.

use crate::config::WorldClock;
use chrono::{DateTime, FixedOffset, TimeZone, Utc};
use chrono_tz::{Tz, TZ_VARIANTS};
use serde::Deserialize;

/// The time now in a zone like `Europe/London` or `UTC+05:30`. `None` if the zone is unknown.
pub fn time_in(zone: &str, now: DateTime<Utc>) -> Option<DateTime<FixedOffset>> {
    if let Some(minutes) = parse_utc_offset(zone) {
        return Some(now.with_timezone(&FixedOffset::east_opt(minutes * 60)?));
    }
    let tz: Tz = zone.parse().ok()?;
    Some(tz.from_utc_datetime(&now.naive_utc()).fixed_offset())
}

pub fn format_utc_offset(minutes: i32) -> String {
    let magnitude = minutes.unsigned_abs();
    let sign = if minutes < 0 { '-' } else { '+' };
    format!("UTC{sign}{:02}:{:02}", magnitude / 60, magnitude % 60)
}

/// Reads `UTC`, `UTC+2`, `UTC-03:30` or `+05:45` as minutes east of UTC.
fn parse_utc_offset(text: &str) -> Option<i32> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("UTC") {
        return Some(0);
    }
    let text = match text.get(..3) {
        Some(prefix) if prefix.eq_ignore_ascii_case("UTC") => text[3..].trim(),
        _ => text,
    };
    let negative = text.starts_with(['-', '−']);
    let digits = text.strip_prefix(['+', '-', '−'])?;
    let (hours, minutes) = digits.split_once(':').unwrap_or((digits, "0"));
    let (hours, minutes) = (hours.parse::<i32>().ok()?, minutes.parse::<i32>().ok()?);
    if !(0..=14).contains(&hours) || !(0..60).contains(&minutes) {
        return None;
    }
    let total = hours * 60 + minutes;
    Some(if negative { -total } else { total })
}

#[derive(Deserialize)]
struct Places {
    results: Option<Vec<Place>>,
}

#[derive(Deserialize)]
struct Place {
    name: String,
    timezone: Option<String>,
}

/// Finds a clock for a city name or UTC offset. May use the network, so never call it from
/// drawing code.
pub fn find(query: &str) -> Result<WorldClock, &'static str> {
    let query = query.trim();
    if let Some(clock) = find_offline(query) {
        return Ok(clock);
    }
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json",
        urlencoding::encode(query)
    );
    let places: Places = super::https_agent(8)
        .get(&url)
        .call()
        .map_err(|_| "Couldn't look up this city")?
        .into_json()
        .map_err(|_| "Couldn't look up this city")?;
    places
        .results
        .into_iter()
        .flatten()
        .find_map(|place| {
            let zone = place.timezone?;
            time_in(&zone, Utc::now())?;
            Some(WorldClock { label: place.name, zone })
        })
        .ok_or("City not found")
}

/// Offsets, and cities that time zones are named after.
fn find_offline(query: &str) -> Option<WorldClock> {
    if let Some(minutes) = parse_utc_offset(query) {
        let zone = format_utc_offset(minutes);
        return Some(WorldClock { label: zone.clone(), zone });
    }
    TZ_VARIANTS.iter().find_map(|tz| {
        let (_, city) = tz.name().rsplit_once('/')?;
        let city = city.replace('_', " ");
        city.eq_ignore_ascii_case(query).then(|| WorldClock {
            label: city,
            zone: tz.name().to_owned(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_time_in_cities_and_offsets() {
        let summer = "2026-07-01T12:00:00Z".parse().unwrap();
        let winter = "2026-01-01T12:00:00Z".parse().unwrap();
        let clock = |zone, now| time_in(zone, now).map(|t| t.format("%H:%M").to_string());
        assert_eq!(clock("Europe/London", summer).unwrap(), "13:00");
        assert_eq!(clock("Europe/London", winter).unwrap(), "12:00");
        assert_eq!(clock("UTC+05:45", winter).unwrap(), "17:45");
        assert_eq!(clock("UTC-3", winter).unwrap(), "09:00");
        assert_eq!(clock("Nowhere", winter), None);
    }

    #[test]
    fn finds_zone_cities_without_the_network() {
        assert_eq!(find_offline("new york").unwrap().zone, "America/New_York");
        assert_eq!(find_offline("Tokyo").unwrap().label, "Tokyo");
        assert_eq!(find_offline("utc+5:30").unwrap().zone, "UTC+05:30");
        assert!(find_offline("Springfield").is_none());
        assert!(find_offline("").is_none());
    }
}
