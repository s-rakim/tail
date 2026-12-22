//! Builds requests for Open-Meteo and boils its answers down to what we show.

use crate::settings::Place;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Hour {
    /// Hour of the day at that place, 0 to 23.
    pub hour: u8,
    pub temp: f64,
    pub sky: Sky,
    pub day: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Day {
    /// Like "2026-12-22".
    pub date: String,
    pub low: f64,
    pub high: f64,
    pub sky: Sky,
    /// Chance of rain or snow, percent.
    pub wet: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Forecast {
    pub temp: f64,
    pub feels: f64,
    pub wind: f64,
    pub humidity: f64,
    pub sky: Sky,
    pub text: &'static str,
    pub day: bool,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
}

/// Weather codes from the World Meteorological Organization.
fn read(code: u8) -> (Sky, &'static str) {
    match code {
        0 => (Sky::Clear, "Clear"),
        1 => (Sky::Clear, "Mostly clear"),
        2 => (Sky::Partly, "Partly cloudy"),
        3 => (Sky::Cloudy, "Cloudy"),
        45 | 48 => (Sky::Fog, "Fog"),
        51..=57 => (Sky::Rain, "Drizzle"),
        61 | 80 => (Sky::Rain, "Light rain"),
        63 | 66 | 81 => (Sky::Rain, "Rain"),
        65 | 67 | 82 => (Sky::Rain, "Heavy rain"),
        71 | 77 | 85 => (Sky::Snow, "Light snow"),
        73 => (Sky::Snow, "Snow"),
        75 | 86 => (Sky::Snow, "Heavy snow"),
        95 => (Sky::Storm, "Thunderstorm"),
        96 | 99 => (Sky::Storm, "Thunderstorm with hail"),
        _ => (Sky::Cloudy, "Cloudy"),
    }
}

pub fn forecast_url(p: &Place, fahrenheit: bool) -> String {
    let units = if fahrenheit { "&temperature_unit=fahrenheit&wind_speed_unit=mph" } else { "" };
    // Two decimals is about a kilometer: right town, not your exact address.
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m\
         &hourly=temperature_2m,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &timezone=auto&forecast_days=7{units}",
        p.lat, p.lon
    )
}

pub fn search_url(query: &str) -> String {
    let mut q = String::new();
    for b in query.trim().bytes().take(100) {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => q.push(b as char),
            _ => q.push_str(&format!("%{b:02X}")),
        }
    }
    format!("https://geocoding-api.open-meteo.com/v1/search?name={q}&count=6&language=en&format=json")
}

#[derive(Deserialize)]
struct Raw {
    current: Now,
    hourly: Hours,
    daily: Days,
}

#[derive(Deserialize)]
struct Now {
    time: String,
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: f64,
    is_day: u8,
    weather_code: u8,
    wind_speed_10m: f64,
}

#[derive(Deserialize)]
struct Hours {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    weather_code: Vec<Option<u8>>,
    is_day: Vec<Option<u8>>,
}

#[derive(Deserialize)]
struct Days {
    time: Vec<String>,
    weather_code: Vec<Option<u8>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    precipitation_probability_max: Vec<Option<f64>>,
}

pub fn parse(json: &str) -> Option<Forecast> {
    let raw: Raw = serde_json::from_str(json).ok()?;
    let at = |list: &[Option<f64>], i: usize| list.get(i).copied().flatten();
    // Times are local to the place and sort as text, so this finds "now".
    let hour_now = raw.current.time.get(..13)?;
    let first = raw.hourly.time.iter().position(|t| t.get(..13).is_some_and(|t| t >= hour_now)).unwrap_or(0);
    let hours = (first..raw.hourly.time.len())
        .take(24)
        .filter_map(|i| {
            Some(Hour {
                hour: raw.hourly.time[i].get(11..13)?.parse().ok()?,
                temp: at(&raw.hourly.temperature_2m, i)?,
                sky: read(raw.hourly.weather_code.get(i).copied()??).0,
                day: raw.hourly.is_day.get(i).copied()?? == 1,
            })
        })
        .collect();
    let days = (0..raw.daily.time.len())
        .filter_map(|i| {
            Some(Day {
                date: raw.daily.time[i].clone(),
                low: at(&raw.daily.temperature_2m_min, i)?,
                high: at(&raw.daily.temperature_2m_max, i)?,
                sky: read(raw.daily.weather_code.get(i).copied()??).0,
                wet: at(&raw.daily.precipitation_probability_max, i),
            })
        })
        .collect();
    let (sky, text) = read(raw.current.weather_code);
    Some(Forecast {
        temp: raw.current.temperature_2m,
        feels: raw.current.apparent_temperature,
        wind: raw.current.wind_speed_10m,
        humidity: raw.current.relative_humidity_2m,
        sky,
        text,
        day: raw.current.is_day == 1,
        hours,
        days,
    })
}

pub fn parse_places(json: &str) -> Vec<Place> {
    #[derive(Deserialize)]
    struct Hit {
        name: String,
        latitude: f64,
        longitude: f64,
        admin1: Option<String>,
        country: Option<String>,
    }
    #[derive(Deserialize)]
    struct Hits {
        #[serde(default)]
        results: Vec<Hit>,
    }
    let hits = serde_json::from_str::<Hits>(json).map(|h| h.results).unwrap_or_default();
    hits.into_iter()
        .map(|h| {
            let region: Vec<String> = [h.admin1, h.country].into_iter().flatten().filter(|p| *p != h.name).collect();
            Place { name: h.name, region: region.join(", "), lat: h.latitude, lon: h.longitude }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"current":{"time":"2026-12-22T07:45","temperature_2m":5.4,"apparent_temperature":2.1,
        "is_day":0,"weather_code":2,"wind_speed_10m":10.8,"relative_humidity_2m":82},
        "hourly":{"time":["2026-12-22T06:00","2026-12-22T07:00","2026-12-22T08:00","2026-12-22T09:00"],
        "temperature_2m":[4.0,5.0,null,7.0],"weather_code":[0,3,61,95],"is_day":[0,0,1,1]},
        "daily":{"time":["2026-12-22","2026-12-23"],"weather_code":[71,45],"temperature_2m_max":[8.0,9.5],
        "temperature_2m_min":[-1.5,3.0],"precipitation_probability_max":[40,null]}}"#;

    #[test]
    fn reads_a_forecast_from_the_current_hour_on() {
        let f = parse(ANSWER).unwrap();
        assert_eq!((f.temp, f.sky, f.text, f.day), (5.4, Sky::Partly, "Partly cloudy", false));
        // 6 o'clock has passed, and 8 o'clock has no reading.
        assert_eq!(f.hours.iter().map(|h| h.hour).collect::<Vec<_>>(), [7, 9]);
        assert_eq!(f.days[0].sky, Sky::Snow);
        assert_eq!((f.days[0].low, f.days[1].wet), (-1.5, None));
        assert!(parse("{}").is_none());
    }

    #[test]
    fn finds_places() {
        let json = r#"{"results":[{"name":"London","latitude":42.98,"longitude":-81.23,"admin1":"Ontario","country":"Canada"},
            {"name":"Singapore","latitude":1.28,"longitude":103.85,"country":"Singapore"}]}"#;
        let places = parse_places(json);
        assert_eq!((places[0].region.as_str(), places[1].region.as_str()), ("Ontario, Canada", ""));
        assert!(parse_places(r#"{"generationtime_ms":0.2}"#).is_empty());
    }

    #[test]
    fn urls_are_safe_and_vague() {
        assert!(search_url("São Paulo&count=99").contains("name=S%C3%A3o%20Paulo%26count%3D99&count=6"));
        let p = Place { name: "x".into(), region: String::new(), lat: 51.507412, lon: -0.127758 };
        assert!(forecast_url(&p, false).contains("latitude=51.51&longitude=-0.13&"));
        assert!(forecast_url(&p, true).ends_with("temperature_unit=fahrenheit&wind_speed_unit=mph"));
    }
}
