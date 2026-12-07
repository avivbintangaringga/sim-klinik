use sqlx::{MySql, Pool, mysql::MySqlPoolOptions};
use tracing::info;

pub async fn connect(url: &str) -> anyhow::Result<Pool<MySql>> {
    info!("connecting to database");
    let pool = MySqlPoolOptions::new()
        .max_connections(10)
        .connect(url)
        .await?;

    info!("successfully connected to database");
    Ok(pool)
}
