use anyhow::{Result, bail};
use dotenvy::{dotenv, var};
use tracing::error;

#[derive(Debug, Clone)]
pub struct Configuration {
    pub db_url: String,
    pub port: u16,
    pub max_upload_size: usize,
}

impl Configuration {
    pub fn from_env() -> Result<Self> {
        if let Err(_) = dotenv() {
            println!(".env file not found. Skipping...")
        }

        let mut missing_env = Vec::new();
        let mut get = |key: &'static str| -> String {
            match var(key) {
                Ok(val) if !val.trim().is_empty() => val,
                _ => {
                    error!("missing var: {key}");
                    missing_env.push(key);
                    String::new()
                }
            }
        };

        let config = Self {
            db_url: get("DATABASE_URL"),
            port: get("PORT").parse().unwrap_or_default(),
            max_upload_size: get("MAX_UPLOAD_SIZE").parse().unwrap_or(10_485_760),
        };

        if missing_env.len() > 0 {
            let missing_vars = missing_env.join(", ");
            bail!("missing environment vars: {missing_vars}")
        } else {
            Ok(config)
        }
    }
}
