//! Native Terracotta/Scaffolding multiplayer integration.
//!
//! Qelvo implements the Scaffolding protocol directly and uses an unmodified
//! EasyTier release as the peer-to-peer transport. No Terracotta executable is
//! bundled or launched.
//!
//! The protocol implementation follows the Apache-2.0 PCL-CE implementation and
//! the public Scaffolding-MC specification.

mod easytier;
mod lan;
mod room;
mod scaffolding;

use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::api::types::{TerracottaConfigInfo, TerracottaMemberInfo, TerracottaStatus};
use easytier::{Engine, EngineConfig, EnginePaths, HostNetwork};
use room::Room;
use scaffolding::{HostContext, Profile};

const IDLE: &str = "idle";
const WAITING: &str = "waiting";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct TerracottaConfig {
    #[serde(default)]
    public_nodes: Vec<String>,
    #[serde(default)]
    binary_path: Option<String>,
}

struct Inner {
    generation: u64,
    index: u64,
    state: String,
    room: Option<String>,
    url: Option<String>,
    difficulty: Option<String>,
    exception_type: Option<u32>,
    members: Vec<Profile>,
    engine: Option<Arc<Engine>>,
    host: Option<Arc<HostContext>>,
    error: Option<String>,
    installing: bool,
    download_progress: Option<f64>,
    stop: Arc<AtomicBool>,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            generation: 0,
            index: 0,
            state: IDLE.to_owned(),
            room: None,
            url: None,
            difficulty: None,
            exception_type: None,
            members: Vec::new(),
            engine: None,
            host: None,
            error: None,
            installing: false,
            download_progress: None,
            stop: Arc::new(AtomicBool::new(true)),
        }
    }
}

struct Shared {
    inner: Mutex<Inner>,
    log: Arc<Mutex<Vec<String>>>,
}

impl Shared {
    fn log(&self, line: impl Into<String>) {
        let line = line.into();
        let mut log = self.log.lock().unwrap();
        log.push(line);
        while log.len() > 160 {
            log.remove(0);
        }
    }

    fn begin(&self, state: &str, room: Option<&str>) -> (u64, Arc<AtomicBool>) {
        let (generation, stop, old_engine) = {
            let mut inner = self.inner.lock().unwrap();
            inner.stop.store(true, Ordering::Release);
            let old_engine = inner.engine.take();
            let stop = Arc::new(AtomicBool::new(false));
            inner.stop = Arc::clone(&stop);
            inner.generation = inner.generation.wrapping_add(1);
            inner.index = inner.index.wrapping_add(1);
            inner.state = state.to_owned();
            inner.room = room.map(str::to_owned);
            inner.url = None;
            inner.difficulty = None;
            inner.exception_type = None;
            inner.members.clear();
            inner.host = None;
            inner.error = None;
            (inner.generation, stop, old_engine)
        };
        if let Some(engine) = old_engine {
            engine.kill();
        }
        (generation, stop)
    }

    fn is_current(&self, generation: u64) -> bool {
        self.inner.lock().unwrap().generation == generation
    }

    fn set_state(&self, generation: u64, state: &str, f: impl FnOnce(&mut Inner)) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.generation != generation {
            return false;
        }
        inner.state = state.to_owned();
        f(&mut inner);
        inner.index = inner.index.wrapping_add(1);
        true
    }

    fn update(&self, generation: u64, f: impl FnOnce(&mut Inner)) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.generation != generation {
            return false;
        }
        f(&mut inner);
        inner.index = inner.index.wrapping_add(1);
        true
    }

    fn update_members(&self, generation: u64, members: Vec<Profile>) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.generation != generation {
            return false;
        }
        if inner.members != members {
            inner.members = members;
            inner.index = inner.index.wrapping_add(1);
        }
        true
    }

    fn set_engine(&self, generation: u64, engine: Arc<Engine>) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.generation != generation {
            return false;
        }
        inner.engine = Some(engine);
        true
    }

    fn set_host(&self, generation: u64, host: Arc<HostContext>) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.generation != generation {
            return false;
        }
        inner.host = Some(host);
        true
    }

    fn fail(&self, generation: u64, exception_type: u32) {
        let engine = {
            let mut inner = self.inner.lock().unwrap();
            if inner.generation != generation {
                return;
            }
            inner.state = "exception".to_owned();
            inner.exception_type = Some(exception_type);
            inner.generation = inner.generation.wrapping_add(1);
            inner.index = inner.index.wrapping_add(1);
            inner.stop.store(true, Ordering::Release);
            inner.engine.take()
        };
        if let Some(engine) = engine {
            engine.kill();
        }
    }

    fn cancel(&self, error: Option<String>) {
        let (engine, stop) = {
            let mut inner = self.inner.lock().unwrap();
            inner.stop.store(true, Ordering::Release);
            let stop = Arc::clone(&inner.stop);
            let engine = inner.engine.take();
            inner.host = None;
            inner.generation = inner.generation.wrapping_add(1);
            inner.index = inner.index.wrapping_add(1);
            inner.state = WAITING.to_owned();
            inner.room = None;
            inner.url = None;
            inner.difficulty = None;
            inner.exception_type = None;
            inner.members.clear();
            inner.error = error;
            (engine, stop)
        };
        stop.store(true, Ordering::Release);
        if let Some(engine) = engine {
            engine.kill();
        }
    }
}

pub struct TerracottaManager {
    data_dir: PathBuf,
    config_path: PathBuf,
    config: RwLock<TerracottaConfig>,
    shared: Arc<Shared>,
}

impl TerracottaManager {
    pub fn new(data_dir: PathBuf) -> Result<Self> {
        let config_path = data_dir.join("terracotta.json");
        let config = load_config(&config_path).unwrap_or_default();
        Ok(Self {
            data_dir,
            config_path,
            config: RwLock::new(config),
            shared: Arc::new(Shared {
                inner: Mutex::new(Inner::default()),
                log: Arc::new(Mutex::new(Vec::new())),
            }),
        })
    }

    pub fn config_info(&self) -> TerracottaConfigInfo {
        let config = self.config.read().unwrap();
        TerracottaConfigInfo {
            binary_path: config.binary_path.clone(),
            public_nodes: config.public_nodes.clone(),
        }
    }

    pub fn save_config(
        &self,
        public_nodes: Vec<String>,
        binary_path: Option<String>,
    ) -> Result<TerracottaConfigInfo> {
        let config = TerracottaConfig {
            public_nodes: public_nodes
                .into_iter()
                .map(|node| node.trim().to_owned())
                .filter(|node| !node.is_empty())
                .collect(),
            binary_path: binary_path
                .map(|path| path.trim().to_owned())
                .filter(|path| !path.is_empty()),
        };
        write_config(&self.config_path, &config)?;
        *self.config.write().unwrap() = config;
        Ok(self.config_info())
    }

    pub fn snapshot(&self) -> TerracottaStatus {
        let paths = self.engine_paths();
        let installed = paths.is_some();
        let inner = self.shared.inner.lock().unwrap();
        TerracottaStatus {
            installed,
            running: installed || inner.state != IDLE,
            starting: false,
            busy: false,
            installing: inner.installing,
            download_progress: inner.download_progress,
            state: inner.state.clone(),
            version: Some(easytier::VERSION.to_owned()),
            room: inner.room.clone(),
            url: inner.url.clone(),
            difficulty: inner.difficulty.clone(),
            exception_type: inner.exception_type,
            members: inner
                .members
                .iter()
                .map(|profile| TerracottaMemberInfo {
                    machine_id: profile.machine_id.clone(),
                    name: profile.name.clone(),
                    vendor: profile.vendor.clone(),
                    kind: profile.kind.clone(),
                })
                .collect(),
            binary_path: paths.map(|paths| paths.core.to_string_lossy().to_string()),
            error: inner.error.clone(),
            log_tail: self.shared.log.lock().unwrap().clone(),
        }
    }

    pub fn ensure_ready(&self) -> TerracottaStatus {
        self.snapshot()
    }

    pub fn refresh(&self) -> TerracottaStatus {
        self.refresh_members();
        self.snapshot()
    }

    fn refresh_members(&self) {
        let (host, generation) = {
            let inner = self.shared.inner.lock().unwrap();
            (inner.host.clone(), inner.generation)
        };
        if let Some(host) = host {
            let profiles = host.profiles();
            self.shared.update_members(generation, profiles);
        }
    }

    pub fn install(&self) -> TerracottaStatus {
        if self.shared.inner.lock().unwrap().installing {
            return self.snapshot();
        }
        {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.installing = true;
            inner.download_progress = None;
            inner.error = None;
        }
        self.shared.log.lock().unwrap().clear();
        let shared = Arc::clone(&self.shared);
        let result = easytier::install(
            &self.data_dir,
            &|progress| {
                if let Ok(mut inner) = shared.inner.lock() {
                    inner.download_progress = progress;
                }
            },
            &|line| shared.log(line),
        );
        {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.installing = false;
            inner.download_progress = None;
            match &result {
                Ok(paths) => {
                    let mut config = self.config.write().unwrap();
                    config.binary_path = Some(paths.core.to_string_lossy().to_string());
                    if let Err(error) = write_config(&self.config_path, &config) {
                        inner.error = Some("Could not install Terracotta.".to_owned());
                        self.shared
                            .log(format!("saving EasyTier config failed: {error:#}"));
                    }
                }
                Err(error) => {
                    self.shared
                        .log(format!("EasyTier install failed: {error:#}"));
                    inner.error = Some("Could not install Terracotta.".to_owned());
                }
            }
        }
        self.snapshot()
    }

    pub fn start_host(&self, player_name: String, public_nodes: Vec<String>) -> TerracottaStatus {
        let Some(paths) = self.engine_paths() else {
            return self.snapshot();
        };
        let machine_id = self.machine_id();
        let player = if player_name.trim().is_empty() {
            "Terracotta Anonymous Host".to_owned()
        } else {
            player_name.trim().to_owned()
        };
        let vendor = self.vendor();
        let (generation, stop) = self.shared.begin("host-scanning", None);
        self.shared.log("Waiting for a Minecraft LAN world");
        let shared = Arc::clone(&self.shared);
        thread::spawn(move || {
            host_worker(
                shared,
                generation,
                stop,
                paths,
                machine_id,
                player,
                public_nodes,
                vendor,
            );
        });
        self.snapshot()
    }

    pub fn join(
        &self,
        room: String,
        player_name: String,
        public_nodes: Vec<String>,
    ) -> TerracottaStatus {
        let Some(room) = Room::parse(&room) else {
            self.set_error("The room code is invalid or Terracotta is not ready.");
            return self.snapshot();
        };
        let Some(paths) = self.engine_paths() else {
            return self.snapshot();
        };
        let machine_id = self.machine_id();
        let player = if player_name.trim().is_empty() {
            "Terracotta Anonymous Guest".to_owned()
        } else {
            player_name.trim().to_owned()
        };
        let vendor = self.vendor();
        let (generation, stop) = self.shared.begin("guest-connecting", Some(&room.code));
        let shared = Arc::clone(&self.shared);
        thread::spawn(move || {
            guest_worker(
                shared,
                generation,
                stop,
                paths,
                room,
                machine_id,
                player,
                public_nodes,
                vendor,
            );
        });
        self.snapshot()
    }

    pub fn reset(&self) -> TerracottaStatus {
        self.shared.cancel(None);
        self.snapshot()
    }

    pub fn stop(&self) -> TerracottaStatus {
        self.shared.cancel(None);
        self.snapshot()
    }

    fn set_error(&self, message: &str) {
        self.shared.inner.lock().unwrap().error = Some(message.to_owned());
    }

    fn engine_paths(&self) -> Option<EnginePaths> {
        let config = self.config.read().unwrap();
        EnginePaths::from_config(config.binary_path.as_deref(), &self.data_dir)
    }

    fn vendor(&self) -> String {
        format!(
            "Qelvo {}, EasyTier {}",
            env!("CARGO_PKG_VERSION"),
            easytier::VERSION
        )
    }

    fn machine_id(&self) -> String {
        let path = self.data_dir.join("machine-id");
        if let Ok(value) = fs::read_to_string(&path) {
            let value = value.trim();
            if !value.is_empty() {
                return value.to_owned();
            }
        }
        let value = uuid::Uuid::new_v4().to_string();
        let _ = fs::write(&path, &value);
        value
    }
}

fn host_worker(
    shared: Arc<Shared>,
    generation: u64,
    stop: Arc<AtomicBool>,
    paths: EnginePaths,
    machine_id: String,
    player: String,
    public_nodes: Vec<String>,
    vendor: String,
) {
    let Some(mc_port) = scan_until_found(&shared, generation, &stop) else {
        return;
    };
    if !shared.is_current(generation) {
        return;
    }
    let room = Room::create();
    let listener = match TcpListener::bind(("127.0.0.1", 0)) {
        Ok(listener) => listener,
        Err(error) => {
            shared.log(format!("Scaffolding listener failed: {error}"));
            shared.fail(generation, 3);
            return;
        }
    };
    let Ok(scaffolding_port) = listener.local_addr().map(|address| address.port()) else {
        shared.fail(generation, 3);
        return;
    };
    shared.log(format!(
        "LAN world found on {mc_port}; creating room {}",
        room.code
    ));
    shared.set_state(generation, "host-starting", |inner| {
        inner.room = Some(room.code.clone());
    });

    let nodes = easytier::resolve_public_nodes(&public_nodes);
    let engine = match Engine::start(
        &paths,
        &EngineConfig {
            network_name: room.network_name.clone(),
            network_secret: room.network_secret.clone(),
            machine_id: machine_id.clone(),
            public_nodes: nodes,
            host: Some(HostNetwork {
                mc_port,
                scaffolding_port,
            }),
        },
        Arc::clone(&shared.log),
        Arc::clone(&stop),
    ) {
        Ok(engine) => engine,
        Err(error) => {
            shared.log(format!("EasyTier host failed: {error:#}"));
            shared.fail(generation, 3);
            return;
        }
    };
    if !shared.set_engine(generation, Arc::clone(&engine)) {
        engine.kill();
        return;
    }
    let profile = Profile {
        name: player,
        machine_id,
        vendor,
        kind: "HOST".to_owned(),
    };
    let context = HostContext::new(profile.clone(), mc_port);
    if !shared.set_host(generation, Arc::clone(&context)) {
        engine.kill();
        return;
    }
    let server_stop = Arc::clone(&stop);
    let server_context = Arc::clone(&context);
    thread::spawn(move || scaffolding::serve(listener, server_context, server_stop));
    shared.set_state(generation, "host-ok", |inner| {
        inner.room = Some(room.code.clone());
        inner.members = vec![profile];
    });
    shared.log("Room ready");

    let mut failures = 0;
    while !stop.load(Ordering::Acquire) && shared.is_current(generation) {
        thread::sleep(Duration::from_secs(5));
        if stop.load(Ordering::Acquire) || !shared.is_current(generation) {
            break;
        }
        if !engine.is_alive() {
            shared.fail(generation, 3);
            break;
        }
        if lan::check_mc_tcp(mc_port) {
            failures = 0;
        } else {
            failures += 1;
            if failures >= 3 {
                shared.fail(generation, 4);
                break;
            }
        }
        context.prune();
        shared.update_members(generation, context.profiles());
    }
}

fn scan_until_found(shared: &Shared, generation: u64, stop: &AtomicBool) -> Option<u16> {
    while !stop.load(Ordering::Acquire) && shared.is_current(generation) {
        if let Some(port) = lan::scan_lan_port(stop) {
            return Some(port);
        }
        thread::sleep(Duration::from_millis(400));
    }
    None
}

fn guest_worker(
    shared: Arc<Shared>,
    generation: u64,
    stop: Arc<AtomicBool>,
    paths: EnginePaths,
    room: Room,
    machine_id: String,
    player: String,
    public_nodes: Vec<String>,
    vendor: String,
) {
    let nodes = easytier::resolve_public_nodes(&public_nodes);
    let engine = match Engine::start(
        &paths,
        &EngineConfig {
            network_name: room.network_name.clone(),
            network_secret: room.network_secret.clone(),
            machine_id: machine_id.clone(),
            public_nodes: nodes,
            host: None,
        },
        Arc::clone(&shared.log),
        Arc::clone(&stop),
    ) {
        Ok(engine) => engine,
        Err(error) => {
            shared.log(format!("EasyTier guest failed: {error:#}"));
            shared.fail(generation, 2);
            return;
        }
    };
    if !shared.set_engine(generation, Arc::clone(&engine)) {
        engine.kill();
        return;
    }
    shared.set_state(generation, "guest-starting", |inner| {
        inner.room = Some(room.code.clone());
        inner.difficulty = Some("UNKNOWN".to_owned());
    });

    let mut host = None;
    let mut local_nat = String::new();
    for _ in 0..60 {
        if stop.load(Ordering::Acquire) || !shared.is_current(generation) {
            return;
        }
        if !engine.is_alive() {
            shared.fail(generation, 2);
            return;
        }
        if local_nat.is_empty() {
            if let Ok(Some(local)) = engine.local_peer() {
                local_nat = local.nat_type.clone();
            }
        }
        match engine.find_host() {
            Ok(Some(found)) => {
                host = Some(found);
                break;
            }
            Ok(None) => thread::sleep(Duration::from_secs(1)),
            Err(_) => thread::sleep(Duration::from_secs(1)),
        }
    }
    let Some((host_ip, scaffolding_port)) = host else {
        shared.fail(generation, 0);
        return;
    };
    let host_nat = engine
        .peers()
        .ok()
        .and_then(|peers| {
            peers
                .into_iter()
                .find(|peer| peer.hostname.starts_with("scaffolding-mc-server-"))
        })
        .map(|peer| peer.nat_type)
        .unwrap_or_default();
    let difficulty = easytier::calc_difficulty(&local_nat, &host_nat);
    shared.update(generation, |inner| {
        inner.difficulty = Some(difficulty.to_owned());
    });
    shared.log(format!(
        "Host found at {host_ip}:{scaffolding_port} (difficulty {difficulty})"
    ));

    let Some(scaffolding_local) = easytier::free_tcp_port() else {
        shared.fail(generation, 2);
        return;
    };
    if let Err(error) = engine.add_forward(scaffolding_local, &host_ip, scaffolding_port) {
        shared.log(format!("Scaffolding port forward failed: {error:#}"));
        shared.fail(generation, 2);
        return;
    }

    let profile = Profile {
        name: player.clone(),
        machine_id: machine_id.clone(),
        vendor: vendor.clone(),
        kind: String::new(),
    };
    let mut client = 'connect: {
        for _ in 0..60 {
            if stop.load(Ordering::Acquire) || !shared.is_current(generation) {
                return;
            }
            if let Ok(mut client) = scaffolding::Client::connect(scaffolding_local) {
                if client.ping(&profile).is_ok() {
                    break 'connect client;
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
        shared.fail(generation, 0);
        return;
    };

    let mc_port = 'port: {
        for _ in 0..30 {
            if stop.load(Ordering::Acquire) || !shared.is_current(generation) {
                return;
            }
            match client.server_port() {
                Ok(Some(port)) => break 'port port,
                Ok(None) => thread::sleep(Duration::from_secs(1)),
                Err(_) => {
                    shared.fail(generation, 0);
                    return;
                }
            }
        }
        shared.fail(generation, 0);
        return;
    };

    let Some(mc_forward_local) = easytier::free_tcp_port() else {
        shared.fail(generation, 2);
        return;
    };
    if let Err(error) = engine.add_forward(mc_forward_local, &host_ip, mc_port) {
        shared.log(format!("Minecraft port forward failed: {error:#}"));
        shared.fail(generation, 2);
        return;
    }
    let advertised = match lan::spawn_forward(mc_forward_local, Arc::clone(&stop)) {
        Ok(port) => port,
        Err(error) => {
            shared.log(format!("Local TCP forward failed: {error}"));
            shared.fail(generation, 2);
            return;
        }
    };
    let profiles = client.profiles().unwrap_or_default();
    let host_name = profiles
        .iter()
        .find(|profile| profile.kind == "HOST")
        .map(|profile| profile.name.clone())
        .unwrap_or_else(|| "Terracotta".to_owned());
    lan::broadcast_lobby(
        format!("陶瓦联机大厅 | Terracotta LAN | {host_name}"),
        advertised,
        Arc::clone(&stop),
    );
    shared.set_state(generation, "guest-ok", |inner| {
        inner.room = Some(room.code.clone());
        inner.url = Some(format!("127.0.0.1:{advertised}"));
        inner.members = profiles.clone();
        inner.difficulty = Some(difficulty.to_owned());
    });
    shared.log("Joined room");

    while !stop.load(Ordering::Acquire) && shared.is_current(generation) {
        thread::sleep(Duration::from_secs(5));
        if stop.load(Ordering::Acquire) || !shared.is_current(generation) {
            break;
        }
        if !engine.is_alive() {
            shared.fail(generation, 2);
            break;
        }
        let started = Instant::now();
        if client.ping(&profile).is_err() {
            shared.fail(generation, 1);
            break;
        }
        let latency = started.elapsed().as_millis() as u64;
        match client.profiles() {
            Ok(profiles) => {
                shared.update(generation, |inner| {
                    inner.members = profiles;
                    inner.url = Some(format!("127.0.0.1:{advertised}"));
                });
                shared.log(format!("Heartbeat {latency}ms"));
            }
            Err(_) => {
                shared.fail(generation, 1);
                break;
            }
        }
    }
}

fn load_config(path: &std::path::Path) -> Result<TerracottaConfig> {
    if !path.exists() {
        return Ok(TerracottaConfig::default());
    }
    let raw = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

fn write_config(path: &std::path::Path, config: &TerracottaConfig) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(config)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

impl Drop for TerracottaManager {
    fn drop(&mut self) {
        self.shared.cancel(None);
    }
}
