// server/src/main.rs
use actix_web::{get, App, HttpServer, Responder, HttpResponse};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sgp4::{Elements, Constants, MinutesSinceEpoch};
use chrono::{Utc, Duration};
use flate2::write::GzEncoder;
use flate2::Compression;

#[derive(Debug, Deserialize)]
struct CelesTrakTle {
    #[serde(alias = "OBJECT_NAME")]
    object_name: Option<String>,
    #[serde(alias = "LINE1")]
    line1: String,
    #[serde(alias = "LINE2")]
    line2: String,
}

#[derive(Serialize)]
struct EphemSample { ts: i64, lat: f64, lon: f64, alt_km: f64 }

/// Gzipped ephemerides endpoint (smaller payload)
#[get("/ephemerides_visual.json.gz")]
async fn ephem_visual() -> actix_web::Result<impl Responder> {
    let client = Client::builder().timeout(std::time::Duration::from_secs(30)).build().unwrap();
    let url = "https://celestrak.com/NORAD/elements/visual.json";
    let resp = client.get(url).send().await.map_err(|e| actix_web::error::ErrorBadRequest(e))?;
    let tles: Vec<CelesTrakTle> = resp.json().await.map_err(|e| actix_web::error::ErrorBadRequest(e))?;

    // demo limit: first 50 sats (adjust as needed)
    let max = 50usize.min(tles.len());
    let mut catalog: Vec<(String, Vec<EphemSample>)> = Vec::new();

    for t in tles.into_iter().take(max) {
        if let Ok(e) = Elements::from_tle(&t.line1, &t.line2) {
            if let Ok(consts) = Constants::from_elements(e.clone()) {
                let now = Utc::now();
                let mut samples: Vec<EphemSample> = Vec::new();
                // sample next 2 hours every 60s
                for i in 0..=120 {
                    let tdt = now + Duration::seconds(60 * i);
                    let mins_since = (tdt - e.epoch).num_seconds() as f64 / 60.0;
                    if let Ok(pred) = consts.propagate(MinutesSinceEpoch(mins_since)) {
                        let x = pred.position[0];
                        let y = pred.position[1];
                        let z = pred.position[2];
                        let lon = y.atan2(x).to_degrees();
                        let r = (x*x + y*y).sqrt();
                        let lat = z.atan2(r).to_degrees();
                        let alt = (x*x + y*y + z*z).sqrt() - 6371.0;
                        samples.push(EphemSample { ts: tdt.timestamp(), lat, lon, alt_km: alt });
                    }
                }
                catalog.push((t.object_name.unwrap_or_else(|| "SAT".to_string()), samples));
            }
        }
    }

    // serialize & gzip
    let json = serde_json::to_vec(&catalog).map_err(|e| actix_web::error::ErrorInternalServerError(e))?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    use std::io::Write;
    encoder.write_all(&json).map_err(|e| actix_web::error::ErrorInternalServerError(e))?;
    let compressed = encoder.finish().map_err(|e| actix_web::error::ErrorInternalServerError(e))?;
    Ok(HttpResponse::Ok().content_type("application/gzip").body(compressed))
}

/// Plain JSON ephemerides endpoint (fallback)
#[get("/ephemerides_visual.json")]
async fn ephem_visual_plain() -> actix_web::Result<impl Responder> {
    let client = Client::builder().timeout(std::time::Duration::from_secs(30)).build().unwrap();
    let url = "https://celestrak.com/NORAD/elements/visual.json";
    let resp = client.get(url).send().await.map_err(|e| actix_web::error::ErrorBadRequest(e))?;
    let tles: Vec<CelesTrakTle> = resp.json().await.map_err(|e| actix_web::error::ErrorBadRequest(e))?;

    let max = 50usize.min(tles.len());
    let mut catalog: Vec<(String, Vec<EphemSample>)> = Vec::new();

    for t in tles.into_iter().take(max) {
        if let Ok(e) = Elements::from_tle(&t.line1, &t.line2) {
            if let Ok(consts) = Constants::from_elements(e.clone()) {
                let now = Utc::now();
                let mut samples: Vec<EphemSample> = Vec::new();
                for i in 0..=120 {
                    let tdt = now + Duration::seconds(60 * i);
                    let mins_since = (tdt - e.epoch).num_seconds() as f64 / 60.0;
                    if let Ok(pred) = consts.propagate(MinutesSinceEpoch(mins_since)) {
                        let x = pred.position[0];
                        let y = pred.position[1];
                        let z = pred.position[2];
                        let lon = y.atan2(x).to_degrees();
                        let r = (x*x + y*y).sqrt();
                        let lat = z.atan2(r).to_degrees();
                        let alt = (x*x + y*y + z*z).sqrt() - 6371.0;
                        samples.push(EphemSample { ts: tdt.timestamp(), lat, lon, alt_km: alt });
                    }
                }
                catalog.push((t.object_name.unwrap_or_else(|| "SAT".into()), samples));
            }
        }
    }

    Ok(HttpResponse::Ok().json(&catalog))
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    println!("Ephemeris server listening on http://127.0.0.1:8081");
    HttpServer::new(|| App::new().service(ephem_visual).service(ephem_visual_plain))
        .bind(("127.0.0.1", 8081))?
        .run()
        .await
}
