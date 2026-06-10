// Weather query capability for Elaina's Lumos system.
// Uses the free Open-Meteo API (no API key required).
// Provides structured weather data that can be injected into
// dialogue context and displayed in the Lumos settings tab.

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::Result;

/// Structured weather conditions returned by the query.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherConditions {
    /// Current temperature (Celsius or Fahrenheit depending on config).
    pub temperature: f64,
    /// Relative humidity percentage (0-100).
    pub humidity: i64,
    /// WMO weather code (0=clear, 1-3=partly cloudy, 45-48=fog, 51-67=rain, 71-77=snow, 80-99=showers/thunderstorms).
    pub weather_code: i64,
    /// Human-readable weather description derived from the WMO code.
    pub weather_description: String,
    /// Wind speed in km/h.
    pub wind_speed: f64,
    /// ISO8601 timestamp of when the query was made.
    pub queried_at: String,
}

/// Weather capability using the Open-Meteo API.
pub struct WeatherService {
    client: Client,
}

impl WeatherService {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }

    /// Query current weather at the given coordinates.
    /// `imperial`: if true, use Fahrenheit; otherwise Celsius.
    pub async fn query_current(
        &self,
        lat: f64,
        lon: f64,
        imperial: bool,
    ) -> Result<WeatherConditions> {
        let temp_unit = if imperial {
            "fahrenheit"
        } else {
            "celsius"
        };

        let url = format!(
            "https://api.open-meteo.com/v1/forecast\
             ?latitude={lat}\
             &longitude={lon}\
             &current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m\
             &temperature_unit={temp_unit}\
             &timezone=auto",
        );

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| crate::AppError::Other(format!("Weather API request failed: {e}")))?;

        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|e| crate::AppError::Other(format!("Weather API parse failed: {e}")))?;

        let current = body["current"].clone();
        let weather_code = current["weather_code"]
            .as_i64()
            .unwrap_or(0);

        Ok(WeatherConditions {
            temperature: current["temperature_2m"].as_f64().unwrap_or(0.0),
            humidity: current["relative_humidity_2m"].as_i64().unwrap_or(0),
            weather_code,
            weather_description: wmo_description(weather_code).into(),
            wind_speed: current["wind_speed_10m"].as_f64().unwrap_or(0.0),
            queried_at: chrono::Utc::now().to_rfc3339(),
        })
    }
}

/// Map WMO weather code to a short human-readable description.
fn wmo_description(code: i64) -> &'static str {
    match code {
        0 => "Clear sky",
        1..=3 => "Partly cloudy",
        45 | 48 => "Foggy",
        51..=57 => "Drizzle",
        61..=67 => "Rain",
        71..=77 => "Snow",
        80..=82 => "Rain showers",
        85 | 86 => "Snow showers",
        95 | 96 | 99 => "Thunderstorm",
        _ => "Unknown",
    }
}

/// Build a dialogue context summary string from weather conditions.
pub fn weather_context_string(conditions: &WeatherConditions) -> String {
    format!(
        "Current weather: {}°{}, {}%, {}, wind {} km/h.",
        conditions.temperature,
        if conditions.temperature > 50.0 {
            "F"
        } else {
            "C"
        },
        conditions.humidity,
        conditions.weather_description,
        conditions.wind_speed,
    )
}
