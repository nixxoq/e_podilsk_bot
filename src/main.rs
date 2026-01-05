mod models;
mod services;
mod utils;

use crate::{
    models::StopRaw,
    utils::{
        db::redis_cache::RedisCache,
        handlers::{handle_callback, handle_location, handle_start},
    },
};
use oximod::OxiClient;
use std::sync::Arc;
use teloxide::prelude::*;

struct AppState {
    redis: RedisCache,
    http: reqwest::Client,
    stops: Vec<StopRaw>,
}

#[tokio::main]
async fn main() {
    env_logger::init();
    dotenv::dotenv().ok();

    let (redis_url, mongo_url) = (get_env!("REDIS_URL"), get_env!("MONGODB_URL"));
    let redis_cache = RedisCache::new(redis::Client::open(redis_url).unwrap());
    OxiClient::init_global(mongo_url).await.unwrap();

    let http_client = reqwest::Client::new();
    let stops = services::fetch_stops(&http_client)
        .await
        .unwrap_or_else(|_| vec![]);

    let app_state = Arc::new(AppState {
        redis: redis_cache,
        http: http_client,
        stops,
    });

    let bot = Bot::from_env();

    let handler = dptree::entry()
        .branch(Update::filter_message().branch(
            dptree::filter(|msg: Message| msg.location().is_some()).endpoint(handle_location),
        ))
        .branch(Update::filter_message().branch(
            dptree::filter(|msg: Message| msg.text() == Some("/start")).endpoint(handle_start),
        ))
        .branch(Update::filter_callback_query().endpoint(handle_callback));

    Dispatcher::builder(bot, handler)
        .dependencies(dptree::deps![app_state])
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;
}
