use mongodb::bson::{doc, oid::ObjectId};
use oximod::Model;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Model)]
#[db("transport_bot")]
#[collection("users")]
pub struct User {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub _id: Option<ObjectId>,
    #[index(unique, name = "chat_id")]
    pub chat_id: i64,
    pub username: Option<String>,
    pub first_name: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct VehicleRaw {
    #[serde(rename = "id")]
    pub _id: String,
    pub name: String,
    #[serde(rename = "number")]
    pub _number: String,
    pub lat: String,
    pub lng: String,
    pub course: String,
}

#[derive(Debug, Deserialize)]
pub struct VehiclesResponse {
    pub vehicles: Vec<VehicleRaw>,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct StopVehicleInfo {
    pub name: String,
}

#[derive(Debug, Deserialize, Clone, Serialize)]
pub struct StopRaw {
    pub id: String,
    pub name: String,
    pub lat: String,
    pub lng: String,
    #[serde(default)]
    pub vehicles: Vec<StopVehicleInfo>,
}

#[derive(Debug, Deserialize)]
pub struct StopsResponse {
    pub stops: Vec<StopRaw>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TrackingSession {
    pub stop_id: String,
    pub stop_name: String,
    pub lat: f64,
    pub lng: f64,
    pub allowed_routes: Vec<String>,
}
