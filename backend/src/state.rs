use std::sync::Arc;

use crate::{config::Configuration, typst_generator::TypstGenerator};
use sqlx::{MySql, Pool, Sqlite};

#[derive(Clone)]
pub struct AppState {
    pub config: Configuration,
    pub db: Pool<MySql>,
    pub db_app: Pool<Sqlite>,
    pub typst: Arc<TypstGenerator>,
}
