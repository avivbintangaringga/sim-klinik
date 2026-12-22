use std::sync::Arc;

use crate::typst_generator::TypstGenerator;
use sqlx::{MySql, Pool};

#[derive(Clone)]
pub struct AppState {
    pub db: Pool<MySql>,
    pub typst: Arc<TypstGenerator>,
}
