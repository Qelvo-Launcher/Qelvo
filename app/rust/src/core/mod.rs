pub mod accounts;
pub mod content;
pub mod install;
pub mod instances;
pub mod java;
pub mod launch;
pub mod model;
pub mod modpack;
pub mod mods;
pub mod store;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use parking_lot::{Mutex, RwLock};
use tokio::runtime::Runtime;

use crate::api::types::{
    AccountSummary, AppSnapshot, CoreEvent, InstanceDetail, InstanceSummary, Settings, TaskFileInfo,
    TaskInfo,
};
use crate::core::model::{AccountsFile, InstanceRecord, StoredAccount};
use crate::core::store::Store;

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub struct RunningHandle {
    pub child: Arc<Mutex<std::process::Child>>,
    pub started_at: i64,
    pub task_id: String,
}

/// Estimates the current download speed from the aggregate byte counter that
/// crust-core reports. This works for every download stage, including loader
/// and Java runtime downloads that do not emit their own speed events.
pub struct SpeedMeter {
    last_at: Instant,
    last_bytes: u64,
    speed: f64,
}

impl SpeedMeter {
    pub fn new() -> Self {
        Self {
            last_at: Instant::now(),
            last_bytes: 0,
            speed: 0.0,
        }
    }

    pub fn sample(&mut self, bytes: u64) -> f64 {
        let now = Instant::now();
        if bytes < self.last_bytes {
            self.last_bytes = bytes;
            self.last_at = now;
            self.speed = 0.0;
            return 0.0;
        }
        let elapsed = now.duration_since(self.last_at).as_secs_f64();
        if elapsed < 0.25 {
            return self.speed;
        }
        let instant = bytes.saturating_sub(self.last_bytes) as f64 / elapsed;
        self.speed = if self.speed <= 0.0 {
            instant
        } else {
            self.speed * 0.45 + instant * 0.55
        };
        self.last_at = now;
        self.last_bytes = bytes;
        self.speed
    }
}

impl Default for SpeedMeter {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Core {
    pub runtime: Runtime,
    pub store: Store,
    pub settings: RwLock<Settings>,
    pub accounts: RwLock<AccountsFile>,
    pub tasks: Mutex<HashMap<String, TaskInfo>>,
    pub task_emit_times: Mutex<HashMap<String, Instant>>,
    pub cancelled_tasks: Mutex<HashSet<String>>,
    pub task_notifies: Mutex<HashMap<String, Arc<tokio::sync::Notify>>>,
    pub running: Mutex<HashMap<String, RunningHandle>>,
    pub events: tokio::sync::broadcast::Sender<CoreEvent>,
    pub logs: Mutex<HashMap<String, VecDeque<String>>>,
    pub china_network: RwLock<Option<bool>>,
    pub http: reqwest::Client,
}

impl Core {
    pub fn new() -> Result<Arc<Self>> {
        let store = Store::new()?;
        let settings = store.load_settings()?;
        let accounts = store.load_accounts().unwrap_or_default();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("qelvo-core")
            .build()
            .context("failed to start the Qelvo core runtime")?;
        let (events, _) = tokio::sync::broadcast::channel(4096);
        let http = reqwest::Client::builder()
            .user_agent(format!("Qelvo/{}", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(20))
            .build()
            .context("failed to build the HTTP client")?;
        let core = Arc::new(Self {
            runtime,
            store,
            settings: RwLock::new(settings),
            accounts: RwLock::new(accounts),
            tasks: Mutex::new(HashMap::new()),
            task_emit_times: Mutex::new(HashMap::new()),
            cancelled_tasks: Mutex::new(HashSet::new()),
            task_notifies: Mutex::new(HashMap::new()),
            running: Mutex::new(HashMap::new()),
            events,
            logs: Mutex::new(HashMap::new()),
            china_network: RwLock::new(None),
            http,
        });
        core.ensure_base_dirs()?;
        core.apply_download_mirror();
        Ok(core)
    }

    fn ensure_base_dirs(&self) -> Result<()> {
        let root = self.game_root();
        std::fs::create_dir_all(root.join("instances"))?;
        std::fs::create_dir_all(root.join("libraries"))?;
        std::fs::create_dir_all(root.join("assets"))?;
        std::fs::create_dir_all(root.join("versions"))?;
        std::fs::create_dir_all(self.store.cache_dir())?;
        Ok(())
    }

    pub fn game_root(&self) -> PathBuf {
        let settings = self.settings.read();
        PathBuf::from(&settings.game_root)
    }

    pub fn settings_snapshot(&self) -> Settings {
        self.settings.read().clone()
    }

    pub fn save_settings(&self, settings: Settings) -> Result<()> {
        let mirror_changed = {
            let current = self.settings.read();
            current.download_mirror != settings.download_mirror
        };
        let root_changed = {
            let current = self.settings.read();
            current.game_root != settings.game_root
        };
        self.store.save_settings(&settings)?;
        *self.settings.write() = settings;
        // Mirror detection can take several seconds on a cold cache, so only
        // re-run it when the source actually changes.
        if mirror_changed {
            self.apply_download_mirror();
        }
        if root_changed {
            self.ensure_base_dirs()?;
        }
        Ok(())
    }

    fn apply_download_mirror(&self) {
        let mode = self.settings.read().download_mirror.clone();
        let enabled = match mode.as_str() {
            "bmclapi" => true,
            "official" => false,
            _ => self.detect_china_network(),
        };
        crust_core::network::mirror::set_enabled(enabled);
    }

    fn detect_china_network(&self) -> bool {
        if let Some(value) = *self.china_network.read() {
            return value;
        }
        let detected = self.runtime.block_on(async {
            let request = self
                .http
                .get("https://myip.ipip.net")
                .timeout(Duration::from_secs(3))
                .send();
            match tokio::time::timeout(Duration::from_secs(4), request).await {
                Ok(Ok(response)) => response.text().await.ok().map(|text| {
                    text.contains("中国") || text.to_lowercase().contains("china")
                }),
                _ => None,
            }
        });
        let value = detected.unwrap_or_else(is_china_region);
        *self.china_network.write() = Some(value);
        value
    }

    pub fn emit(&self, event: CoreEvent) {
        let _ = self.events.send(event);
    }

    pub fn toast(&self, level: &str, message: impl Into<String>) {
        self.emit(CoreEvent {
            kind: "toast".to_owned(),
            level: level.to_owned(),
            message: message.into(),
            ..Default::default()
        });
    }

    pub fn notify_instances(&self) {
        self.emit(CoreEvent {
            kind: "instances".to_owned(),
            ..Default::default()
        });
    }

    pub fn notify_accounts(&self) {
        self.emit(CoreEvent {
            kind: "accounts".to_owned(),
            ..Default::default()
        });
    }

    pub fn snapshot(&self) -> AppSnapshot {
        AppSnapshot {
            data_dir: self.store.data_dir.to_string_lossy().to_string(),
            game_root: self.game_root().to_string_lossy().to_string(),
            instances: self.instance_summaries(),
            accounts: self.account_summaries(),
            settings: self.settings_snapshot(),
            running_instances: self.running_ids(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
        }
    }

    pub fn account_summaries(&self) -> Vec<AccountSummary> {
        self.accounts
            .read()
            .accounts
            .iter()
            .map(StoredAccount::summary)
            .collect()
    }

    pub fn active_account(&self) -> Option<StoredAccount> {
        let accounts = self.accounts.read();
        accounts
            .accounts
            .iter()
            .find(|account| account.active)
            .or_else(|| accounts.accounts.first())
            .cloned()
    }

    pub fn set_active_account(&self, id: &str) -> Result<()> {
        {
            let mut accounts = self.accounts.write();
            let mut found = false;
            for account in &mut accounts.accounts {
                account.active = account.account.uuid == id;
                found |= account.active;
            }
            if !found {
                anyhow::bail!("account not found");
            }
            self.store.save_accounts(&accounts)?;
        }
        self.notify_accounts();
        Ok(())
    }

    pub fn save_accounts_file(&self) -> Result<()> {
        let accounts = self.accounts.read().clone();
        self.store.save_accounts(&accounts)?;
        Ok(())
    }

    pub fn instance_summaries(&self) -> Vec<InstanceSummary> {
        let root = self.game_root();
        let running = self.running.lock();
        self.store
            .list_instances(&root)
            .unwrap_or_default()
            .into_iter()
            .map(|record| {
                let mod_count = mods::count_mods(&root, &record.id);
                record.summary(running.contains_key(&record.id), mod_count)
            })
            .collect()
    }

    pub fn instance_detail(&self, id: &str) -> Result<InstanceDetail> {
        let root = self.game_root();
        let record = self.store.load_instance(&root, id)?;
        let running = self.running.lock().contains_key(id);
        let mod_count = mods::count_mods(&root, id);
        let dir = self.store.instance_dir(&root, id)?;
        Ok(InstanceDetail {
            summary: record.summary(running, mod_count),
            game_dir: dir.to_string_lossy().to_string(),
            java_path: record.java_path.clone(),
            memory_min_mb: record.memory_min_mb,
            memory_max_mb: record.memory_max_mb,
            jvm_args: record.jvm_args.clone(),
            game_args: record.game_args.clone(),
            notes: record.notes.clone(),
            server: record.server.clone(),
            width: record.width,
            height: record.height,
            fullscreen: record.fullscreen,
            log_path: dir
                .join("logs")
                .join("latest.log")
                .to_string_lossy()
                .to_string(),
        })
    }

    pub fn save_instance_record(&self, record: &InstanceRecord) -> Result<()> {
        self.store.save_instance(&self.game_root(), record)
    }

    pub fn task_start(&self, kind: &str, title: impl Into<String>) -> String {
        self.task_start_for(kind, title, None)
    }

    pub fn task_start_for(
        &self,
        kind: &str,
        title: impl Into<String>,
        instance_id: Option<&str>,
    ) -> String {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let task = TaskInfo {
            id: id.clone(),
            kind: kind.to_owned(),
            instance_id: instance_id.map(str::to_owned),
            title: title.into(),
            status: "running".to_owned(),
            current: 0,
            total: 0,
            message: String::new(),
            error: None,
            started_at: now_millis(),
            finished_at: None,
            speed: 0.0,
            files: Vec::new(),
        };
        {
            let mut tasks = self.tasks.lock();
            tasks.insert(id.clone(), task.clone());
            // Keep the task list bounded without ever dropping running work.
            let mut finished: Vec<(i64, String)> = tasks
                .values()
                .filter(|entry| entry.status != "running")
                .map(|entry| (entry.started_at, entry.id.clone()))
                .collect();
            const MAX_FINISHED_TASKS: usize = 80;
            if finished.len() > MAX_FINISHED_TASKS {
                let overflow = finished.len() - MAX_FINISHED_TASKS;
                finished.sort_by_key(|(started_at, _)| *started_at);
                for (_, stale) in finished.into_iter().take(overflow) {
                    tasks.remove(&stale);
                }
            }
        }
        self.task_notifies
            .lock()
            .insert(id.clone(), Arc::new(tokio::sync::Notify::new()));
        self.emit_task(&task, false);
        id
    }

    /// Returns a running task scoped to `instance_id`. An empty `kinds` list
    /// matches every kind of task.
    pub fn running_task_for(&self, instance_id: &str, kinds: &[&str]) -> Option<TaskInfo> {
        self.tasks
            .lock()
            .values()
            .find(|task| {
                task.status == "running"
                    && task.instance_id.as_deref() == Some(instance_id)
                    && (kinds.is_empty() || kinds.contains(&task.kind.as_str()))
            })
            .cloned()
    }

    pub fn is_task_cancelled(&self, id: &str) -> bool {
        self.cancelled_tasks.lock().contains(id)
    }

    pub fn cancel_task(&self, id: &str) -> bool {
        let cancelled = {
            let mut tasks = self.tasks.lock();
            let Some(task) = tasks.get_mut(id) else {
                return false;
            };
            if task.status != "running" {
                return false;
            }
            task.status = "cancelled".to_owned();
            task.finished_at = Some(now_millis());
            task.message = "Cancelled".to_owned();
            task.clone()
        };
        self.cancelled_tasks.lock().insert(id.to_owned());
        if let Some(notify) = self.task_notifies.lock().remove(id) {
            notify.notify_one();
        }
        self.emit_task(&cancelled, true);
        true
    }

    pub async fn wait_task_cancelled(&self, id: &str) {
        let notify = self.task_notifies.lock().get(id).cloned();
        let Some(notify) = notify else {
            std::future::pending::<()>().await;
            return;
        };
        let notified = notify.notified();
        if self.is_task_cancelled(id) {
            return;
        }
        notified.await;
    }

    pub fn task_update(
        &self,
        id: &str,
        current: i64,
        total: i64,
        message: impl Into<String>,
    ) {
        let task = {
            let mut tasks = self.tasks.lock();
            let Some(task) = tasks.get_mut(id) else { return };
            task.current = current;
            task.total = total;
            task.message = message.into();
            task.speed = 0.0;
            task.clone()
        };
        self.emit_task(&task, false);
    }

    pub fn task_message(&self, id: &str, message: impl Into<String>) {
        let task = {
            let mut tasks = self.tasks.lock();
            let Some(task) = tasks.get_mut(id) else { return };
            task.message = message.into();
            task.speed = 0.0;
            task.clone()
        };
        self.emit_task(&task, false);
    }

    /// Adds the complete file plan for a download stage. Existing entries are
    /// kept so plans from several stages can be merged into one list.
    pub fn task_plan(&self, id: &str, files: Vec<(String, String, u64)>) {
        let task = {
            let mut tasks = self.tasks.lock();
            let Some(task) = tasks.get_mut(id) else { return };
            for (path, name, size) in files {
                let key = if path.is_empty() { name.clone() } else { path };
                if let Some(existing) = task.files.iter_mut().find(|file| file.path == key) {
                    existing.name = name;
                    if existing.total <= 0 {
                        existing.total = size as i64;
                    }
                } else {
                    task.files.push(TaskFileInfo {
                        name,
                        path: key,
                        current: 0,
                        total: size as i64,
                        done: false,
                    });
                }
            }
            task.clone()
        };
        self.emit_task(&task, false);
    }

    /// Updates overall download progress and the progress of the current file in
    /// a single event. File events are throttled so large downloads do not flood
    /// the Flutter isolate with thousands of updates per second.
    pub fn task_download(
        &self,
        id: &str,
        current: i64,
        total: i64,
        message: impl Into<String>,
        speed: f64,
        file: Option<(&str, &str, i64, i64, bool)>,
    ) {
        let force = file.map(|(_, _, _, _, done)| done).unwrap_or(false);
        let task = {
            let mut tasks = self.tasks.lock();
            let Some(task) = tasks.get_mut(id) else { return };
            task.current = current;
            task.total = total;
            task.message = message.into();
            task.speed = speed;
            if let Some((name, path, file_current, file_total, done)) = file {
                let key = if path.is_empty() { name } else { path };
                if let Some(existing) = task.files.iter_mut().find(|entry| entry.path == key) {
                    existing.name = name.to_owned();
                    existing.current = file_current;
                    existing.total = file_total.max(file_current);
                    existing.done = done;
                } else {
                    task.files.push(TaskFileInfo {
                        name: name.to_owned(),
                        path: key.to_owned(),
                        current: file_current,
                        total: file_total.max(file_current),
                        done,
                    });
                }
            }
            let mut times = self.task_emit_times.lock();
            let now = Instant::now();
            let emit = force
                || times
                    .get(id)
                    .map(|last| now.duration_since(*last) >= Duration::from_millis(120))
                    .unwrap_or(true);
            if emit {
                times.insert(id.to_owned(), now);
                Some(task.clone())
            } else {
                None
            }
        };
        if let Some(task) = task {
            self.emit_task(&task, false);
        }
    }

    pub fn task_finish(&self, id: &str, error: Option<String>) {
        self.task_notifies.lock().remove(id);
        self.cancelled_tasks.lock().remove(id);
        self.task_emit_times.lock().remove(id);
        let task = {
            let mut tasks = self.tasks.lock();
            let Some(task) = tasks.get_mut(id) else { return };
            if task.status == "cancelled" {
                return;
            }
            task.status = if error.is_some() {
                "failed".to_owned()
            } else {
                "done".to_owned()
            };
            task.error = error;
            task.finished_at = Some(now_millis());
            if task.total > 0 {
                task.current = task.total;
            }
            task.clone()
        };
        self.emit_task(&task, true);
    }

    fn emit_task(&self, task: &TaskInfo, done: bool) {
        self.emit(CoreEvent {
            kind: "task".to_owned(),
            task_id: Some(task.id.clone()),
            current: task.current,
            total: task.total,
            message: task.error.clone().unwrap_or_else(|| task.message.clone()),
            level: if task.error.is_some() {
                "error".to_owned()
            } else {
                "info".to_owned()
            },
            done,
            ..Default::default()
        });
    }

    pub fn list_tasks(&self) -> Vec<TaskInfo> {
        let mut tasks: Vec<TaskInfo> = self.tasks.lock().values().cloned().collect();
        tasks.sort_by_key(|task| task.started_at);
        tasks
    }

    pub fn running_ids(&self) -> Vec<String> {
        self.running.lock().keys().cloned().collect()
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.running.lock().contains_key(id)
    }

    pub fn log(&self, instance_id: &str, level: &str, line: impl Into<String>) {
        let line = line.into();
        {
            let mut logs = self.logs.lock();
            let buffer = logs.entry(instance_id.to_owned()).or_default();
            buffer.push_back(line.clone());
            while buffer.len() > 3000 {
                buffer.pop_front();
            }
        }
        self.emit(CoreEvent {
            kind: "log".to_owned(),
            instance_id: Some(instance_id.to_owned()),
            message: line,
            level: level.to_owned(),
            ..Default::default()
        });
    }

    pub fn get_logs(&self, instance_id: &str, limit: usize) -> Vec<String> {
        let logs = self.logs.lock();
        logs.get(instance_id)
            .map(|buffer| {
                let start = buffer.len().saturating_sub(limit);
                buffer.iter().skip(start).cloned().collect()
            })
            .unwrap_or_default()
    }

    pub fn clear_logs(&self, instance_id: &str) {
        self.logs.lock().remove(instance_id);
    }

    pub fn set_last_played(&self, id: &str) {
        let root = self.game_root();
        if let Ok(mut record) = self.store.load_instance(&root, id) {
            record.last_played_at = Some(now_millis());
            let _ = self.store.save_instance(&root, &record);
        }
    }
}

fn is_china_region() -> bool {
    let chinese_locale = ["LANG", "LC_ALL", "LANGUAGE"].iter().any(|key| {
        std::env::var(key)
            .map(|value| {
                let value = value.to_lowercase();
                value.contains("zh_cn") || value.contains("zh-cn")
            })
            .unwrap_or(false)
    });
    let china_tz = std::env::var("TZ")
        .map(|value| value.contains("Shanghai") || value.contains("Chongqing"))
        .unwrap_or(false);
    chinese_locale || china_tz
}

pub fn elapsed_ms(started_at: i64) -> i64 {
    (now_millis() - started_at).max(0)
}
