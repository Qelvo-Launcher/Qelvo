//! EasyTier download, process control and CLI helpers.
//!
//! Portions are based on PCL-CE (Apache-2.0); see THIRD_PARTY_NOTICES.md.
//!
//! EasyTier is an LGPL-3.0 network engine. Qelvo downloads the official
//! unmodified release at runtime and communicates with it through its CLI, so
//! the launcher itself remains under the MPL-2.0.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::Value;

pub const VERSION: &str = "2.6.4";
const CLI_TIMEOUT: Duration = Duration::from_secs(6);
const READY_TIMEOUT: Duration = Duration::from_secs(35);
const FALLBACK_NODES: &[&str] = &[
    "tcp://public.easytier.top:11010",
    "tcp://public2.easytier.cn:54321",
    "https://etnode.zkitefly.eu.org/node1",
    "https://etnode.zkitefly.eu.org/node2",
    "https://etnode.zkitefly.eu.org/-node1",
    "https://etnode.zkitefly.eu.org/-node2",
];

#[derive(Clone, Debug)]
pub struct EnginePaths {
    pub root: PathBuf,
    pub core: PathBuf,
    pub cli: PathBuf,
}

impl EnginePaths {
    pub fn from_config(binary_path: Option<&str>, data_dir: &Path) -> Option<Self> {
        if let Some(path) = binary_path {
            let path = Path::new(path);
            if path.is_file() {
                let root = path.parent()?.to_path_buf();
                let core = if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("easytier-core"))
                {
                    path.to_path_buf()
                } else {
                    root.join(core_name())
                };
                let cli = root.join(cli_name());
                let paths = Self { root, core, cli };
                if paths.is_valid() {
                    return Some(paths);
                }
            } else if path.is_dir() {
                let paths = Self {
                    root: path.to_path_buf(),
                    core: path.join(core_name()),
                    cli: path.join(cli_name()),
                };
                if paths.is_valid() {
                    return Some(paths);
                }
            }
        }

        let managed = managed_root(data_dir)?;
        let paths = Self {
            core: managed.join(core_name()),
            cli: managed.join(cli_name()),
            root: managed,
        };
        if paths.is_valid() {
            return Some(paths);
        }

        find_in_tree(&data_dir.join("EasyTier"))
    }

    pub fn is_valid(&self) -> bool {
        self.core.is_file() && self.cli.is_file()
    }
}

pub struct HostNetwork {
    pub mc_port: u16,
    pub scaffolding_port: u16,
}

pub struct EngineConfig {
    pub network_name: String,
    pub network_secret: String,
    pub machine_id: String,
    pub public_nodes: Vec<String>,
    pub host: Option<HostNetwork>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EtPeer {
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub ipv4: String,
    #[serde(default)]
    pub nat_type: String,
}

impl EtPeer {
    pub fn ip(&self) -> &str {
        self.ipv4.split('/').next().unwrap_or(&self.ipv4)
    }
}

pub struct Engine {
    child: Mutex<Child>,
    rpc_port: u16,
    cli: PathBuf,
    hostname: String,
    log: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

impl Engine {
    pub fn start(
        paths: &EnginePaths,
        config: &EngineConfig,
        log: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
    ) -> Result<Arc<Self>> {
        let rpc_port = free_tcp_port().ok_or_else(|| anyhow!("no free RPC port"))?;
        let hostname = if config.host.is_some() {
            format!(
                "scaffolding-mc-server-{}",
                config.host.as_ref().unwrap().scaffolding_port
            )
        } else {
            uuid::Uuid::new_v4().to_string()
        };
        let mut args = vec![
            "--no-tun".to_owned(),
            "--multi-thread".to_owned(),
            "--enable-kcp-proxy".to_owned(),
            "--enable-quic-proxy".to_owned(),
            "--latency-first".to_owned(),
            "--encryption-algorithm".to_owned(),
            "aes-gcm".to_owned(),
            "--compression".to_owned(),
            "zstd".to_owned(),
            "--default-protocol".to_owned(),
            "tcp".to_owned(),
            "--network-name".to_owned(),
            config.network_name.clone(),
            "--network-secret".to_owned(),
            config.network_secret.clone(),
            "--machine-id".to_owned(),
            config.machine_id.clone(),
            "--rpc-portal".to_owned(),
            format!("127.0.0.1:{rpc_port}"),
            "--private-mode".to_owned(),
            "true".to_owned(),
            "--p2p-only".to_owned(),
            "--hostname".to_owned(),
            hostname.clone(),
            "-l".to_owned(),
            "tcp://0.0.0.0:0".to_owned(),
            "-l".to_owned(),
            "udp://0.0.0.0:0".to_owned(),
        ];
        if let Some(host) = &config.host {
            args.extend([
                "-i".to_owned(),
                "10.144.144.1".to_owned(),
                "--tcp-whitelist".to_owned(),
                host.scaffolding_port.to_string(),
                "--tcp-whitelist".to_owned(),
                host.mc_port.to_string(),
                "--udp-whitelist".to_owned(),
                host.scaffolding_port.to_string(),
                "--udp-whitelist".to_owned(),
                host.mc_port.to_string(),
            ]);
        } else {
            args.extend([
                "-d".to_owned(),
                "--tcp-whitelist".to_owned(),
                "0".to_owned(),
                "--udp-whitelist".to_owned(),
                "0".to_owned(),
            ]);
        }
        for node in &config.public_nodes {
            if !node.trim().is_empty() {
                args.push("-p".to_owned());
                args.push(node.trim().to_owned());
            }
        }

        let mut command = Command::new(&paths.core);
        command
            .args(&args)
            .current_dir(&paths.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .with_context(|| format!("launching {}", paths.core.display()))?;
        if let Some(stdout) = child.stdout.take() {
            spawn_log_reader(stdout, Arc::clone(&log));
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_log_reader(stderr, Arc::clone(&log));
        }

        let engine = Arc::new(Self {
            child: Mutex::new(child),
            rpc_port,
            cli: paths.cli.clone(),
            hostname,
            log,
            stop,
        });

        let deadline = Instant::now() + READY_TIMEOUT;
        while Instant::now() < deadline {
            if engine.stop.load(Ordering::Acquire) {
                engine.kill();
                bail!("cancelled");
            }
            if !engine.is_alive() {
                bail!("EasyTier exited during startup");
            }
            match engine.peers() {
                Ok(peers) if !peers.is_empty() => return Ok(engine),
                _ => thread::sleep(Duration::from_millis(700)),
            }
        }
        engine.kill();
        bail!("EasyTier did not become ready")
    }

    pub fn is_alive(&self) -> bool {
        let Ok(mut child) = self.child.lock() else {
            return false;
        };
        matches!(child.try_wait(), Ok(None))
    }

    pub fn kill(&self) {
        let Ok(mut child) = self.child.lock() else {
            return;
        };
        let _ = child.kill();
        let _ = child.wait();
    }

    pub fn peers(&self) -> Result<Vec<EtPeer>> {
        let output = self.run_cli(&["-o", "json", "peer"])?;
        let Some(start) = output.find('[') else {
            bail!("EasyTier CLI did not return JSON");
        };
        let Some(end) = output.rfind(']') else {
            bail!("EasyTier CLI did not return JSON");
        };
        let value: Vec<EtPeer> = serde_json::from_str(&output[start..=end])
            .context("decoding the EasyTier peer list")?;
        Ok(value)
    }

    pub fn add_forward(&self, local_port: u16, target_ip: &str, target_port: u16) -> Result<()> {
        self.run_cli(&[
            "port-forward",
            "add",
            "tcp",
            &format!("127.0.0.1:{local_port}"),
            &format!("{target_ip}:{target_port}"),
        ])?;
        Ok(())
    }

    pub fn find_host(&self) -> Result<Option<(String, u16)>> {
        for peer in self.peers()? {
            let Some(port) = peer.hostname.strip_prefix("scaffolding-mc-server-") else {
                continue;
            };
            let Ok(port) = port.parse::<u16>() else {
                continue;
            };
            let ip = peer.ip();
            if ip.is_empty() {
                continue;
            }
            return Ok(Some((ip.to_owned(), port)));
        }
        Ok(None)
    }

    pub fn local_peer(&self) -> Result<Option<EtPeer>> {
        Ok(self
            .peers()?
            .into_iter()
            .find(|peer| peer.hostname == self.hostname))
    }

    fn run_cli(&self, args: &[&str]) -> Result<String> {
        let mut command = Command::new(&self.cli);
        command
            .arg("--rpc-portal")
            .arg(format!("127.0.0.1:{}", self.rpc_port))
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .with_context(|| format!("running {}", self.cli.display()))?;
        let deadline = Instant::now() + CLI_TIMEOUT;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(40));
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    bail!("EasyTier CLI timed out");
                }
                Err(error) => return Err(error.into()),
            }
        }
        let output = child.wait_with_output().context("reading EasyTier CLI")?;
        let mut text = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            self.log.lock().unwrap().push(stderr.trim().to_owned());
        }
        if text.trim().is_empty() {
            text = stderr.to_string();
        }
        if !output.status.success() && text.trim().is_empty() {
            bail!("EasyTier CLI exited with {}", output.status);
        }
        Ok(text)
    }
}

pub fn calc_difficulty(local: &str, host: &str) -> &'static str {
    let matches = |needles: &[&str]| {
        needles.iter().any(|needle| {
            local.to_ascii_lowercase().contains(needle)
                || host.to_ascii_lowercase().contains(needle)
        })
    };
    if matches(&["open"]) {
        "EASIEST"
    } else if matches(&["fullcone", "nopat"]) {
        "SIMPLE"
    } else if matches(&["portrestricted", "restricted"]) {
        "MEDIUM"
    } else {
        "TOUGH"
    }
}

pub fn free_tcp_port() -> Option<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
    listener.local_addr().ok().map(|address| address.port())
}

pub fn resolve_public_nodes(extra: &[String]) -> Vec<String> {
    let mut nodes = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |node: String| {
        let node = node.trim().to_owned();
        if !node.is_empty() && seen.insert(node.clone()) {
            nodes.push(node);
        }
    };
    for node in extra {
        push(node.clone());
    }
    if let Ok(client) = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
    {
        if let Ok(response) = client
            .get("https://uptime.easytier.cn/api/nodes?page=1&per_page=50&is_active=true")
            .header(reqwest::header::USER_AGENT, "Qelvo")
            .send()
        {
            if let Ok(value) = response.json::<Value>() {
                if let Some(items) = value
                    .get("data")
                    .and_then(|data| data.get("items"))
                    .and_then(Value::as_array)
                {
                    for item in items {
                        let active = item
                            .get("is_active")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let relay = item
                            .get("allow_relay")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        if !active || !relay {
                            continue;
                        }
                        if let Some(address) = item.get("address").and_then(Value::as_str) {
                            push(address.to_owned());
                        }
                    }
                }
            }
        }
    }
    for node in FALLBACK_NODES {
        push((*node).to_owned());
    }
    nodes.truncate(6);
    nodes
}

pub fn install(
    data_dir: &Path,
    progress: &dyn Fn(Option<f64>),
    log: &dyn Fn(String),
) -> Result<EnginePaths> {
    let package = platform_package()
        .ok_or_else(|| anyhow!("no EasyTier build is available for this platform"))?;
    let archive_name = format!("{package}-v{VERSION}.zip");
    // Mainland China deployments should not depend on GitHub directly. These
    // mirrors proxy the official release over HTTPS; the SHA-256 digest below
    // is checked before anything is extracted or executed.
    let github =
        format!("https://github.com/EasyTier/EasyTier/releases/download/v{VERSION}/{archive_name}");
    let mut urls = vec![
        // FMCL-compatible China mirror; serves every platform.
        format!("https://easytier.jingdu.qzz.io/download/v{VERSION}/{archive_name}"),
        format!("https://ghfast.top/{github}"),
        format!("https://gh-proxy.com/{github}"),
        format!("https://ghproxy.net/{github}"),
        format!("https://ghproxy.cn/{github}"),
    ];
    if cfg!(windows) {
        // The PCL-CE mirrors currently publish Windows packages only.
        urls.push(format!(
            "https://staticassets.naids.com/resources/pclce/static/easytier/{archive_name}"
        ));
        urls.push(format!(
            "https://s3.pysio.online/pcl2-ce/static/easytier/{archive_name}"
        ));
    }
    // Official GitHub release as the final fallback. Mainland users normally
    // succeed with the mirrors above; direct GitHub is kept for everyone else.
    urls.push(github);
    let root = data_dir.join("EasyTier").join(VERSION).join(package);
    fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
    let archive = std::env::temp_dir().join(format!(
        "qelvo-easytier-{}-{}.zip",
        std::process::id(),
        super::now_millis()
    ));
    let mut last_error = String::from("no download source available");
    let mut downloaded = false;
    for url in urls {
        match download_archive(&url, &archive, progress) {
            Ok(()) => {
                if let Some(expected) = expected_digest(package) {
                    match sha256_file(&archive) {
                        Ok(actual) if actual == expected => {}
                        Ok(actual) => {
                            let _ = fs::remove_file(&archive);
                            let message = format!(
                                "EasyTier SHA-256 mismatch: expected {expected}, got {actual}"
                            );
                            log(message.clone());
                            last_error = message;
                            continue;
                        }
                        Err(error) => {
                            let _ = fs::remove_file(&archive);
                            log(format!("EasyTier digest check failed: {error:#}"));
                            last_error = format!("{error:#}");
                            continue;
                        }
                    }
                }
                log(format!("Downloaded EasyTier from {url}"));
                downloaded = true;
                break;
            }
            Err(error) => {
                log(format!("EasyTier download failed: {error:#}"));
                last_error = format!("{error:#}");
            }
        }
    }
    if !downloaded {
        let _ = fs::remove_file(&archive);
        bail!("{last_error}");
    }
    let extracted = extract_zip(&archive, &root);
    let _ = fs::remove_file(&archive);
    extracted?;
    let paths = EnginePaths {
        core: root.join(core_name()),
        cli: root.join(cli_name()),
        root,
    };
    if !paths.is_valid() {
        bail!("the EasyTier archive did not contain easytier-core and easytier-cli");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [&paths.core, &paths.cli] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))
                .with_context(|| format!("marking {} executable", path.display()))?;
        }
    }
    #[cfg(target_os = "macos")]
    {
        for path in [&paths.core, &paths.cli] {
            let _ = Command::new("xattr")
                .args(["-d", "com.apple.quarantine"])
                .arg(path)
                .status();
        }
    }
    Ok(paths)
}

fn download_archive(url: &str, destination: &Path, progress: &dyn Fn(Option<f64>)) -> Result<()> {
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(900))
        .build()
        .context("building the EasyTier download client")?;
    let mut response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, "Qelvo")
        .send()
        .with_context(|| format!("requesting {url}"))?;
    if !response.status().is_success() {
        bail!("HTTP {} from {url}", response.status().as_u16());
    }
    let total = response.content_length();
    let mut file = fs::File::create(destination)
        .with_context(|| format!("creating {}", destination.display()))?;
    let mut buffer = [0u8; 64 * 1024];
    let mut received = 0u64;
    loop {
        let len = response.read(&mut buffer).context("reading EasyTier")?;
        if len == 0 {
            break;
        }
        file.write_all(&buffer[..len]).context("writing EasyTier")?;
        received += len as u64;
        if let Some(total) = total.filter(|total| *total > 0) {
            progress(Some((received as f64 / total as f64).clamp(0.0, 1.0)));
        } else {
            progress(None);
        }
    }
    file.flush()?;
    Ok(())
}

fn extract_zip(archive: &Path, root: &Path) -> Result<()> {
    let file = fs::File::open(archive).with_context(|| format!("opening {}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file).context("reading the EasyTier archive")?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if !entry.is_file() {
            continue;
        }
        let Some(name) = std::path::Path::new(entry.name())
            .file_name()
            .and_then(|name| name.to_str())
        else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let destination = root.join(name);
        let mut output = fs::File::create(&destination)
            .with_context(|| format!("creating {}", destination.display()))?;
        io::copy(&mut entry, &mut output)
            .with_context(|| format!("extracting {}", destination.display()))?;
    }
    Ok(())
}

fn managed_root(data_dir: &Path) -> Option<PathBuf> {
    let package = platform_package()?;
    Some(data_dir.join("EasyTier").join(VERSION).join(package))
}

fn find_in_tree(root: &Path) -> Option<EnginePaths> {
    if !root.is_dir() {
        return None;
    }
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > 4 {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push((path, depth + 1));
                continue;
            }
            if path.file_name().and_then(|name| name.to_str()) != Some(core_name()) {
                continue;
            }
            let Some(parent) = path.parent().map(|parent| parent.to_path_buf()) else {
                continue;
            };
            let paths = EnginePaths {
                root: parent.clone(),
                core: path,
                cli: parent.join(cli_name()),
            };
            if paths.is_valid() {
                return Some(paths);
            }
        }
    }
    None
}

fn expected_digest(package: &str) -> Option<&'static str> {
    match package {
        "easytier-linux-x86_64" => {
            Some("61b659eaedba658fa66fe47d17e1426cdd77e5d02fa15fed447bb4357c09dfd6")
        }
        "easytier-linux-aarch64" => {
            Some("f533ec25a7ea714e09f645615012200278058525795cc3bb690ff011aec1a70f")
        }
        "easytier-linux-riscv64" => {
            Some("58393357ff31770a45f922289874ac784f7f7be5cab50002115d29ab5bcaa64d")
        }
        "easytier-linux-loongarch64" => {
            Some("40c2cd76c0fe6d4a518181ec70d750fbbba36f1a24b3b4c44d4dfc58cb233cf8")
        }
        "easytier-linux-armv7hf" => {
            Some("af0186ce95ffbe90b0e9dc8df0e9a01563f59e94ea52212651950c34dc35ac37")
        }
        "easytier-macos-x86_64" => {
            Some("89fc28a6e6995259d76ce3f11775220e8a21c760e94df91a6a9db30a69b6982e")
        }
        "easytier-macos-aarch64" => {
            Some("4be1882d1aa36d31c1d6ba0596f2cf8a097e371f8da124212324b2e0f8df7e4b")
        }
        "easytier-windows-x86_64" => {
            Some("27af91e270e554709b048bd32327fefd2dfce5062ae1e8701af7550c6f525f84")
        }
        "easytier-windows-arm64" => {
            Some("37023f8a3451c9234b17ee2089a03dc344ce90d803b5b359cb6c46682b0549b4")
        }
        "easytier-windows-i686" => {
            Some("bf557daeccc5525d95b8a230c339d75554fb52d82d1e050e9a5202c92c02e09e")
        }
        _ => None,
    }
}

fn sha256_file(path: &std::path::Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let len = file.read(&mut buffer).context("hashing EasyTier")?;
        if len == 0 {
            break;
        }
        hasher.update(&buffer[..len]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn platform_package() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("easytier-windows-x86_64"),
        ("windows", "aarch64") => Some("easytier-windows-arm64"),
        ("windows", "x86") => Some("easytier-windows-i686"),
        ("linux", "x86_64") => Some("easytier-linux-x86_64"),
        ("linux", "aarch64") => Some("easytier-linux-aarch64"),
        ("linux", "riscv64") => Some("easytier-linux-riscv64"),
        ("linux", "loongarch64") => Some("easytier-linux-loongarch64"),
        ("linux", "arm") => Some("easytier-linux-armv7hf"),
        ("macos", "x86_64") => Some("easytier-macos-x86_64"),
        ("macos", "aarch64") => Some("easytier-macos-aarch64"),
        _ => None,
    }
}

fn core_name() -> &'static str {
    if cfg!(windows) {
        "easytier-core.exe"
    } else {
        "easytier-core"
    }
}

fn cli_name() -> &'static str {
    if cfg!(windows) {
        "easytier-cli.exe"
    } else {
        "easytier-cli"
    }
}

fn spawn_log_reader<R: Read + Send + 'static>(reader: R, log: Arc<Mutex<Vec<String>>>) {
    thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        for line in BufReader::new(reader).lines().flatten() {
            let line = line.trim().to_owned();
            if line.is_empty() {
                continue;
            }
            let mut log = log.lock().unwrap();
            log.push(line);
            if log.len() > 160 {
                log.remove(0);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_nat_difficulty() {
        assert_eq!(calc_difficulty("OpenInternet", "Unknown"), "EASIEST");
        assert_eq!(calc_difficulty("FullCone", "NoPAT"), "SIMPLE");
        assert_eq!(
            calc_difficulty("PortRestricted", "PortRestricted"),
            "MEDIUM"
        );
        assert_eq!(calc_difficulty("Symmetric", "Symmetric"), "TOUGH");
    }

    #[test]
    #[ignore = "downloads the EasyTier release"]
    fn installs_easytier() {
        let dir = std::env::temp_dir().join(format!("qelvo-easytier-test-{}", std::process::id()));
        let paths = install(&dir, &|_| {}, &|line| eprintln!("{line}")).expect("install");
        assert!(paths.is_valid());
        assert!(paths.core.is_file());
        assert!(paths.cli.is_file());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore = "downloads EasyTier and starts a local core"]
    fn starts_easytier_host() {
        let dir = std::env::temp_dir().join(format!("qelvo-easytier-host-{}", std::process::id()));
        let paths = install(&dir, &|_| {}, &|line| eprintln!("{line}")).expect("install");
        let stop = Arc::new(AtomicBool::new(false));
        let engine = Engine::start(
            &paths,
            &EngineConfig {
                network_name: format!("qelvo-test-{}", std::process::id()),
                network_secret: "test-secret".to_owned(),
                machine_id: format!("qelvo-machine-{}", std::process::id()),
                public_nodes: Vec::new(),
                host: Some(HostNetwork {
                    mc_port: 25565,
                    scaffolding_port: 23456,
                }),
            },
            Arc::new(Mutex::new(Vec::new())),
            stop,
        )
        .expect("start EasyTier");
        let peers = engine.peers().expect("peer list");
        assert!(
            peers
                .iter()
                .any(|peer| peer.hostname == "scaffolding-mc-server-23456")
        );
        engine.kill();
        let _ = fs::remove_dir_all(dir);
    }
}
