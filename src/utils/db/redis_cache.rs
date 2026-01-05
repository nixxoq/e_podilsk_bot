use redis::{Client, RedisError};
use serde::{Serialize, de::DeserializeOwned};

#[derive(Clone)]
pub struct RedisCache {
    client: Client,
}

impl RedisCache {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    pub async fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, RedisError> {
        let mut con = self.client.get_multiplexed_async_connection().await?;
        let result: Option<String> = redis::AsyncCommands::get(&mut con, key).await?;
        Ok(result.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub async fn set<T: Serialize + Sync>(
        &self,
        key: &str,
        value: &T,
        ttl_seconds: usize,
    ) -> Result<(), RedisError> {
        let mut con = self.client.get_multiplexed_async_connection().await?;
        let json_value = serde_json::to_string(value).unwrap();
        let _: () =
            redis::AsyncCommands::set_ex(&mut con, key, json_value, ttl_seconds as u64).await?;
        Ok(())
    }

    pub async fn delete(&self, key: &str) -> Result<(), RedisError> {
        let mut con = self.client.get_multiplexed_async_connection().await?;
        let _: i64 = redis::AsyncCommands::del(&mut con, key).await?;
        Ok(())
    }
}
