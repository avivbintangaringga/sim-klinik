use std::{
    fmt::{Debug, Display},
    sync::Arc,
    time::Instant,
};

use serde::Serialize;
use tracing::{info, trace, warn};
use typst::{diag::Warned, foundations::Dict, syntax::ast::Str};
use typst_as_lib::{TypstAsLibError, TypstEngine, conversions::IntoFileId};
use typst_layout::PagedDocument;

use crate::models::AppError;

pub struct TypstGenerator {
    engine: TypstEngine,
}

impl TypstGenerator {
    pub fn new(engine: TypstEngine) -> TypstGenerator {
        Self { engine }
    }

    pub fn pdf(
        &self,
        file: impl IntoFileId + Display + Copy,
        input: Option<impl Serialize>,
    ) -> Result<Vec<u8>, AppError> {
        info!("compiling pdf: {file}");
        let start = Instant::now();

        let compile_result = match input {
            Some(input) => {
                let input_value = serde_json::to_value(&input)?;
                let input_dict: Dict = serde_json::from_value(input_value)?;
                self.engine.compile_with_input(file, input_dict)
            }
            None => self.engine.compile(file),
        };

        for warning in compile_result.warnings {
            warn!(
                "pdf compilation for file: {} has warning: {}",
                file, warning.message
            )
        }

        let doc: PagedDocument = compile_result.output?;
        let pdf = typst_pdf::pdf(&doc, &Default::default())?;
        let elapsed = start.elapsed();
        info!("pdf compile and generation finished in {elapsed:.2?}");
        Ok(pdf)
    }
}
