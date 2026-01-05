use crate::{
    AppState,
    models::{StopRaw, TrackingSession, User},
    services::{calculate_distance, run_tracking_loop},
    utils::db::orm::QueryBuilder,
    utils::paginator::{ItemsBuild, Paginator},
};
use oximod::Model;
use std::sync::Arc;
use teloxide::{
    Bot,
    payloads::{AnswerCallbackQuerySetters, EditMessageReplyMarkupSetters, SendMessageSetters},
    prelude::{Message, Requester, ResponseResult},
    types::{
        ButtonRequest, CallbackQuery, InlineKeyboardButton, InlineKeyboardMarkup, KeyboardButton,
        KeyboardMarkup, ParseMode,
    },
};

pub async fn handle_start(bot: Bot, msg: Message, state: Arc<AppState>) -> ResponseResult<()> {
    let chat_id = msg.chat.id;
    let username = msg.chat.username().map(|s| s.to_string());
    let first_name = msg.chat.first_name().unwrap_or("User").to_string();

    let existing_user = QueryBuilder::<User>::new()
        .filter("chat_id", chat_id.0)
        .first()
        .await;

    if let Ok(None) = existing_user {
        let user = User {
            _id: None,
            chat_id: chat_id.0,
            username,
            first_name,
        };
        let _ = user.save().await;
    }

    let location_btn = KeyboardButton::new("📍 Знайти найближчі").request(ButtonRequest::Location);

    let reply_kb = KeyboardMarkup::new(vec![vec![location_btn]])
        .resize_keyboard()
        .persistent();

    bot.send_message(
        chat_id,
        "Привіт! Натисніть кнопку внизу, щоб знайти найближчі зупинки, або оберіть зі списку:",
    )
    .reply_markup(reply_kb)
    .await?;

    let keyboard = Paginator::from("stops", &state.stops)
        .per_page(10)
        .columns(1)
        .build(|stop| InlineKeyboardButton::callback(&stop.name, format!("track:{}", stop.id)));

    bot.send_message(chat_id, "🚏 <b>Список усіх зупинок:</b>")
        .parse_mode(ParseMode::Html)
        .reply_markup(keyboard)
        .await?;

    Ok(())
}

pub async fn handle_location(bot: Bot, msg: Message, state: Arc<AppState>) -> ResponseResult<()> {
    let chat_id = msg.chat.id;
    let location = msg.location().unwrap();
    let (lat, lng) = (location.latitude, location.longitude);

    let mut stops_with_dist: Vec<(&StopRaw, f64)> = state
        .stops
        .iter()
        .map(|s| {
            let s_lat = s.lat.parse::<f64>().unwrap_or(0.0);
            let s_lng = s.lng.parse::<f64>().unwrap_or(0.0);
            let dist = calculate_distance(lat, lng, s_lat, s_lng);
            (s, dist)
        })
        .collect();

    stops_with_dist.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    let nearest_stops: Vec<&StopRaw> = stops_with_dist
        .into_iter()
        .take(5)
        .map(|(s, _)| s)
        .collect();

    if nearest_stops.is_empty() {
        bot.send_message(chat_id, "На жаль, зупинок поруч не знайдено.")
            .await?;
        return Ok(());
    }

    let mut buttons = Vec::new();
    for stop in nearest_stops {
        let s_lat = stop.lat.parse::<f64>().unwrap_or(0.0);
        let s_lng = stop.lng.parse::<f64>().unwrap_or(0.0);
        let dist = calculate_distance(lat, lng, s_lat, s_lng);

        let label = format!("{} (~{:.0} м)", stop.name, dist);
        buttons.push(vec![InlineKeyboardButton::callback(
            &label,
            format!("track:{}", stop.id),
        )]);
    }

    let keyboard = InlineKeyboardMarkup::new(buttons);

    bot.send_message(chat_id, "📍 <b>Ось 5 найближчих зупинок:</b>")
        .parse_mode(ParseMode::Html)
        .reply_markup(keyboard)
        .await?;

    Ok(())
}

pub async fn handle_callback(
    bot: Bot,
    q: CallbackQuery,
    state: Arc<AppState>,
) -> ResponseResult<()> {
    let data = match q.data {
        Some(s) => s,
        None => return Ok(()),
    };
    let msg = match q.message {
        Some(m) => m,
        None => return Ok(()),
    };
    let chat_id = msg.chat().id;

    if data.starts_with("stops:page:") {
        if let Some(page_str) = data.strip_prefix("stops:page:")
            && let Ok(page) = page_str.parse::<usize>()
        {
            let keyboard = Paginator::from("stops", &state.stops)
                .per_page(10)
                .columns(1)
                .current_page(page)
                .build(|stop| {
                    InlineKeyboardButton::callback(&stop.name, format!("track:{}", stop.id))
                });

            bot.edit_message_reply_markup(chat_id, msg.id())
                .reply_markup(keyboard)
                .await?;
        }
        bot.answer_callback_query(q.id).await?;
    } else if data.starts_with("track:") {
        if let Some(stop_id) = data.strip_prefix("track:")
            && let Some(stop) = state.stops.iter().find(|s| s.id == stop_id)
        {
            let stop_lat = stop.lat.parse::<f64>().unwrap_or(0.0);
            let stop_lng = stop.lng.parse::<f64>().unwrap_or(0.0);

            let allowed_routes: Vec<String> = stop
                .vehicles
                .iter()
                .map(|v| v.name.trim().to_string())
                .collect();

            let session = TrackingSession {
                stop_id: stop.id.clone(),
                stop_name: stop.name.clone(),
                lat: stop_lat,
                lng: stop_lng,
                allowed_routes,
            };
            let redis_key = format!("tracking:{}", chat_id);
            let _ = state.redis.set(&redis_key, &session, 600).await;

            let kb = InlineKeyboardMarkup::new(vec![vec![InlineKeyboardButton::callback(
                "🛑 Зупинити",
                "stop_tracking",
            )]]);

            let _ = bot.delete_message(chat_id, msg.id()).await;

            let sent_msg = bot
                .send_message(
                    chat_id,
                    format!("🔭 Стежу за зупинкою: <b>{}</b>...", stop.name),
                )
                .parse_mode(ParseMode::Html)
                .reply_markup(kb.clone())
                .await?;

            let bot_clone = bot.clone();
            let state_clone = state.clone();

            tokio::spawn(async move {
                run_tracking_loop(bot_clone, state_clone, chat_id, sent_msg.id, kb).await;
            });
        }
        bot.answer_callback_query(q.id).text("Запускаю...").await?;
    } else if data == "stop_tracking" {
        let redis_key = format!("tracking:{}", chat_id);
        let _ = state.redis.delete(&redis_key).await;
        bot.answer_callback_query(q.id).text("Зупинено").await?;
    }
    Ok(())
}
