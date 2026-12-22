//! Fetches forecasts for the user's places from Open-Meteo.

use crate::{emit, os, shared};
use orchard_core::settings::Place;
use orchard_core::weather::{forecast_url, parse, parse_places, search_url, Forecast};
use serde::Serialize;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Report {
    pub place: Place,
    /// `None` until the first answer arrives.
    pub forecast: Option<Forecast>,
}

static NOW: Mutex<Vec<Report>> = Mutex::new(vec![]);
static LINE: OnceLock<Mutex<Sender<()>>> = OnceLock::new();

pub fn now() -> Vec<Report> {
    NOW.lock().unwrap().clone()
}

/// Windows' own web client turns down certificates it can't look up, the forecast
/// server's among them. So go with our own list of authorities first, and let the
/// system try after that, since it knows about office proxies and we don't.
fn fetch(url: &str) -> Result<String, String> {
    let ours = || -> Result<String, ureq::Error> {
        let request = ureq::get(url).config().timeout_global(Some(Duration::from_secs(12))).build();
        request.call()?.body_mut().read_to_string()
    };
    ours().or_else(|first| os::fetch(url).map_err(|then| format!("{first}, then {then}")))
}

pub fn find(query: &str) -> Result<Vec<Place>, String> {
    if query.trim().is_empty() {
        return Ok(vec![]);
    }
    fetch(&search_url(query)).map(|t| parse_places(&t)).map_err(|_| "Couldn’t reach the weather service. Check your connection and try again.".into())
}

/// Asks for fresh forecasts now rather than at the next regular check.
pub fn refresh() {
    if let Some(tx) = LINE.get() {
        let _ = tx.lock().unwrap().send(());
    }
}

pub fn start() {
    let (tx, rx) = channel();
    let _ = LINE.set(Mutex::new(tx));
    std::thread::spawn(move || {
        let mut units = None;
        loop {
            let wanted = shared().settings.lock().unwrap().weather.clone();
            let same_units = units.replace(wanted.fahrenheit) == Some(wanted.fahrenheit);
            let old = now();
            // Show the list straight away, keeping readings we already have.
            let mut reports: Vec<Report> = wanted
                .places
                .iter()
                .map(|p| Report {
                    place: p.clone(),
                    forecast: old.iter().find(|r| same_units && r.place == *p).and_then(|r| r.forecast.clone()),
                })
                .collect();
            publish(&reports);
            let mut failed = false;
            for r in &mut reports {
                let answer = fetch(&forecast_url(&r.place, wanted.fahrenheit));
                match answer.as_ref().ok().and_then(|t| parse(t)) {
                    Some(f) => r.forecast = Some(f),
                    None => {
                        failed = true;
                        #[cfg(debug_assertions)]
                        eprintln!("weather for {}: {answer:?}", r.place.name);
                    }
                }
            }
            publish(&reports);
            let wait = if failed { 60 } else { 20 * 60 };
            let _ = rx.recv_timeout(Duration::from_secs(wait));
            while rx.try_recv().is_ok() {}
        }
    });
}

fn publish(reports: &[Report]) {
    let mut now = NOW.lock().unwrap();
    if *now != reports {
        *now = reports.to_vec();
        drop(now);
        emit("weather", reports.to_vec());
    }
}
