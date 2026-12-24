use std::path::PathBuf;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use tracing::{error, info};

pub struct TempFileGuard {
    paths: Vec<PathBuf>,
}

impl TempFileGuard {
    pub fn new() -> Self {
        Self { paths: Vec::new() }
    }

    pub fn push(&mut self, path: PathBuf) {
        self.paths.push(path);
    }

    pub fn disarm(&mut self) {
        self.paths.clear();
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if !self.paths.is_empty() {
            let paths = std::mem::take(&mut self.paths);
            tokio::spawn(async move {
                for path in paths {
                    info!(?path, "request dropped, deleting orphaned file");
                    if let Err(e) = tokio::fs::remove_file(&path).await {
                        error!(?path, ?e, "failed to remove orphaned file");
                    }
                }
            });
        }
    }
}

pub fn b64_encode(input: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(input)
}
