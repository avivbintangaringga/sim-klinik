use std::sync::Arc;

use sqlx::{MySql, Pool};
use typst_as_lib::TypstEngine;

#[derive(Clone)]
pub struct AppState {
    pub db: Pool<MySql>,
    pub typst: Arc<TypstEngine>,
}
