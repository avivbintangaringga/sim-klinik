use std::str::FromStr;

use sqlx::{
    MySql, Pool, Sqlite,
    mysql::MySqlPoolOptions,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use tracing::info;

pub async fn connect(url: &str) -> anyhow::Result<Pool<MySql>> {
    info!("connecting to khanza's database");
    let pool = MySqlPoolOptions::new()
        .max_connections(10)
        .connect(url)
        .await?;

    info!("successfully connected to khanza's database");
    Ok(pool)
}

pub async fn connect_sqlite(url: &str) -> anyhow::Result<Pool<Sqlite>> {
    info!("connecting to app database");
    let connect = SqliteConnectOptions::from_str(url)?.create_if_missing(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(10)
        .connect_with(connect)
        .await?;

    info!("successfully connected to app database");
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}
