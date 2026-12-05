use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct PlannedFile {
    /// Absolute path used to correlate the plan with later progress events.
    pub path: String,
    /// Display name, usually the file name.
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub enum Event {
    /// Announces every file that a download stage is going to process. Files
    /// are announced before downloading starts so a UI can show the complete
    /// list with per-file progress.
    Plan(Vec<PlannedFile>),
    Progress {
        downloaded: u64,
        total: u64,
        element: String,
        /// Absolute path of the file this update belongs to.
        file_path: String,
        /// Display name of the file.
        file: String,
        file_downloaded: u64,
        file_total: u64,
        file_done: bool,
    },
    Check {
        checked: usize,
        total: usize,
        element: String,
    },
    Speed(f64),
    Estimated(f64),
    Extract(String),
    Patch(String),
    Error(String),
}

pub type EventHandler = Arc<dyn Fn(Event) + Send + Sync>;

pub fn noop() -> EventHandler {
    Arc::new(|_| {})
}
