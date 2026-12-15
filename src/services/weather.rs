use crate::state::AppStateHandle;
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

static WEATHER_GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Deserialize)]
struct IpWhoResp {
    city: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

#[derive(Deserialize)]
struct GeoSearchResp {
    results: Option<Vec<GeoItem>>,
}

#[derive(Deserialize)]
struct GeoItem {
    name: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Deserialize)]
struct OpenMeteoResp {
    current: Option<OpenMeteoCurrent>,
}

#[derive(Deserialize)]
struct OpenMeteoCurrent {
    temperature_2m: f32,
    apparent_temperature: f32,
    relative_humidity_2m: f32,
    wind_speed_10m: f32,
    weather_code: i32,
}

pub fn spawn_weather_service(state: AppStateHandle) {
    thread::Builder::new()
        .name("weather-poller".into())
        .spawn(move || loop {
            let ok = fetch_weather_once(&state);
            let wait = if ok {
                Duration::from_secs(15 * 60)
            } else {
                Duration::from_secs(15)
            };
            thread::sleep(wait);
        })
        .ok();
}

pub fn refresh_weather_now(state: AppStateHandle) {
    thread::Builder::new()
        .name("weather-refresh".into())
        .spawn(move || {
            let _ = fetch_weather_once(&state);
        })
        .ok();
}

fn fetch_weather_once(state: &AppStateHandle) -> bool {
    let my_gen = WEATHER_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let configured_city = state
        .lock()
        .map(|mut st| {
            st.weather.loading = true;
            st.config.weather_city.trim().to_string()
        })
        .unwrap_or_default();

    let agent = crate::services::https_agent(8);

    let coords: Option<(String, f64, f64)> = if !configured_city.is_empty() {
        let geo_url = format!(
            "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json",
            urlencoding::encode(&configured_city)
        );
        let response = agent.get(&geo_url).call();
        if let Err(error) = &response {
            crate::services::log::error(format!(
                "weather: location lookup failed: {:?}",
                error.kind()
            ));
        }
        response
            .ok()
            .and_then(|r| r.into_json::<GeoSearchResp>().ok())
            .and_then(|g| g.results)
            .and_then(|mut list| list.pop())
            .map(|item| (item.name, item.latitude, item.longitude))
    } else {
        let response = agent.get("https://ipwho.is/").call();
        if let Err(error) = &response {
            crate::services::log::error(format!(
                "weather: location lookup failed: {:?}",
                error.kind()
            ));
        }
        response
            .ok()
            .and_then(|r| r.into_json::<IpWhoResp>().ok())
            .and_then(|ip| {
                Some((
                    ip.city.unwrap_or_else(|| "Local".into()),
                    ip.latitude?,
                    ip.longitude?,
                ))
            })
    };

    let Some((city, lat, lon)) = coords else {
        if WEATHER_GEN.load(Ordering::SeqCst) != my_gen {
            return false;
        }
        if let Ok(mut st) = state.lock() {
            st.weather.loading = false;
            st.weather.last_error = Some("Location unavailable (set city in Settings)".into());
            if st.weather.condition == "Fetching..." {
                st.weather.condition = "Offline".into();
            }
        }
        return false;
    };

    let meteo_url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m",
        lat, lon
    );

    let response = agent.get(&meteo_url).call();
    if let Err(error) = &response {
        crate::services::log::error(format!(
            "weather: forecast request failed: {:?}",
            error.kind()
        ));
    }
    if let Ok(resp) = response {
        if let Ok(data) = resp.into_json::<OpenMeteoResp>() {
            if let Some(cur) = data.current {
                if WEATHER_GEN.load(Ordering::SeqCst) != my_gen {
                    return true;
                }
                let (cond, icon) = wmo_code_to_label(cur.weather_code);
                if let Ok(mut st) = state.lock() {
                    st.weather.city = city;
                    st.weather.temp_c = Some(cur.temperature_2m);
                    st.weather.feels_like_c = Some(cur.apparent_temperature);
                    st.weather.humidity_pct = Some(cur.relative_humidity_2m.round() as u8);
                    st.weather.wind_kph = Some(cur.wind_speed_10m);
                    st.weather.condition = cond.into();
                    st.weather.badge_icon = icon.into();
                    st.weather.loading = false;
                    st.weather.last_error = None;
                }
                return true;
            }
        }
    }

    // A newer refresh owns the loading state now.
    if WEATHER_GEN.load(Ordering::SeqCst) != my_gen {
        return false;
    }
    if let Ok(mut st) = state.lock() {
        st.weather.loading = false;
        st.weather.last_error = Some("Weather fetch failed".into());
    }
    false
}

fn wmo_code_to_label(code: i32) -> (&'static str, &'static str) {
    match code {
        0 => ("Clear", "SUN"),
        1 | 2 => ("Partly Cloudy", "CLD"),
        3 => ("Overcast", "OVC"),
        45 | 48 => ("Fog", "FOG"),
        51 | 53 | 55 | 56 | 57 => ("Drizzle", "DRZ"),
        61 | 63 | 65 | 66 | 67 | 80..=82 => ("Rain", "RAN"),
        71 | 73 | 75 | 77 | 85 | 86 => ("Snow", "SNW"),
        95 | 96 | 99 => ("Thunderstorm", "STM"),
        _ => ("Fair", "SKY"),
    }
}
