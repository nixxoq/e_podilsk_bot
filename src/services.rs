use crate::{
    AppState,
    models::{StopRaw, StopsResponse, TrackingSession, VehicleRaw, VehiclesResponse},
};
use reqwest::Client;
use std::{sync::Arc, time::Duration};
use teloxide::{
    Bot,
    payloads::EditMessageTextSetters,
    prelude::{ChatId, Requester},
    types::{InlineKeyboardMarkup, MessageId, ParseMode},
};
use tokio::time::sleep;

const BASE_URL: &str = "https://api-transport.podilska-gromada.gov.ua";
const EARTH_RADIUS: f64 = 6371000.0;

fn get_headers() -> reqwest::header::HeaderMap {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert("user-agent", "Dart/3.7 (dart:io)".parse().unwrap());
    headers.insert("accept-encoding", "gzip".parse().unwrap());
    headers.insert(
        "host",
        "api-transport.podilska-gromada.gov.ua".parse().unwrap(),
    );
    headers
}

pub async fn fetch_vehicles(client: &Client) -> Result<Vec<VehicleRaw>, reqwest::Error> {
    let url = format!("{}/vehicles/list", BASE_URL);
    let response = client.post(&url).headers(get_headers()).send().await?;
    let api_resp = response.json::<VehiclesResponse>().await?;
    Ok(api_resp.vehicles)
}

pub async fn fetch_stops(client: &Client) -> Result<Vec<StopRaw>, reqwest::Error> {
    let url = format!("{}/stops/list", BASE_URL);
    let response = client.get(&url).headers(get_headers()).send().await?;
    let api_resp = response.json::<StopsResponse>().await?;
    Ok(api_resp.stops)
}

pub fn calculate_distance(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> f64 {
    let d_lat = (lat2 - lat1).to_radians();
    let d_lng = (lng2 - lng1).to_radians();
    let a = (d_lat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lng / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    EARTH_RADIUS * c
}

pub fn estimate_minutes(dist_meters: f64) -> u64 {
    (dist_meters / 416.0).ceil() as u64
}

pub fn get_direction_arrow(course_str: &str) -> &'static str {
    let course: f64 = course_str.parse().unwrap_or(0.0);
    match course {
        c if (337.5..360.0).contains(&c) || (0.0..22.5).contains(&c) => "⬆️",
        c if (22.5..67.5).contains(&c) => "↗️",
        c if (67.5..112.5).contains(&c) => "➡️",
        c if (112.5..157.5).contains(&c) => "↘️",
        c if (157.5..202.5).contains(&c) => "⬇️",
        c if (202.5..247.5).contains(&c) => "↙️",
        c if (247.5..292.5).contains(&c) => "⬅️",
        c if (292.5..337.5).contains(&c) => "↖️",
        _ => "⏺",
    }
}

pub async fn run_tracking_loop(
    bot: Bot,
    state: Arc<AppState>,
    chat_id: ChatId,
    msg_id: MessageId,
    kb: InlineKeyboardMarkup,
) {
    let redis_key = format!("tracking:{}", chat_id);

    loop {
        let session_opt: Option<TrackingSession> =
            state.redis.get(&redis_key).await.unwrap_or(None);

        let session = match session_opt {
            Some(s) => s,
            None => {
                let _ = bot
                    .edit_message_text(
                        chat_id,
                        msg_id,
                        "🛑 <b>Відстеження завершено.</b>\nТисніть /start для вибору зупинки.",
                    )
                    .parse_mode(ParseMode::Html)
                    .await;
                break;
            }
        };

        match fetch_vehicles(&state.http).await {
            Ok(vehicles) => {
                let active_routes_set: std::collections::HashSet<String> =
                    vehicles.iter().map(|v| v.name.trim().to_string()).collect();

                let offline_routes: Vec<String> = session
                    .allowed_routes
                    .iter()
                    .filter(|r| !active_routes_set.contains(*r))
                    .cloned()
                    .collect();

                let mut incoming: Vec<(String, String, f64, u64)> = vehicles
                    .into_iter()
                    .filter_map(|v| {
                        let v_name_clean = v.name.trim();

                        if !session.allowed_routes.iter().any(|r| r == v_name_clean) {
                            return None;
                        }

                        let v_lat = v.lat.parse::<f64>().ok()?;
                        let v_lng = v.lng.parse::<f64>().ok()?;

                        let dist = calculate_distance(session.lat, session.lng, v_lat, v_lng);

                        if dist <= 5000.0 {
                            let eta = estimate_minutes(dist);
                            let arrow = get_direction_arrow(&v.course);
                            Some((v.name, arrow.to_string(), dist, eta))
                        } else {
                            None
                        }
                    })
                    .collect();

                incoming.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());
                incoming.truncate(7);

                let time_now = chrono::Local::now().format("%H:%M:%S");
                let mut text = format!(
                    "🚏 <b>{}</b>\n🕒 Оновлено: {}\n\n",
                    session.stop_name, time_now
                );

                if incoming.is_empty() {
                    text.push_str("<i>Транспорту поблизу немає...</i> 🐢\n");

                    if !offline_routes.is_empty() {
                        let list = offline_routes.join(", ");
                        text.push_str(&format!(
                            "\n⚠️ <b>Ці маршрути зараз не на лінії:</b> {}",
                            list
                        ));
                    }
                } else {
                    for (name, arrow, dist, eta) in incoming {
                        text.push_str(&format!(
                            "🚌 <b>{}</b> {} — {:.0} м (~{} хв)\n",
                            name, arrow, dist, eta
                        ));
                    }

                    if !offline_routes.is_empty() {
                        let list = offline_routes.join(", ");
                        text.push_str(&format!("\n⚠️ <i>Не курсують зараз: {}</i>", list));
                    }
                }

                if let Err(e) = bot
                    .edit_message_text(chat_id, msg_id, &text)
                    .parse_mode(ParseMode::Html)
                    .reply_markup(kb.clone())
                    .await
                    && (e.to_string().contains("Forbidden")
                        || e.to_string().contains("chat not found"))
                {
                    let _ = state.redis.delete(&redis_key).await;
                    break;
                }
            }
            Err(e) => {
                println!("API Error: {:?}", e);
            }
        }

        sleep(Duration::from_secs(4)).await;
    }
}
