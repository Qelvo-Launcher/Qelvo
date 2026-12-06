use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use crust_core::foundation::events::{Event, PlannedFile};
use crust_core::launcher::Launch;

use crate::core::install::{account_for_launch, launch_options};
use crate::core::{Core, RunningHandle, SpeedMeter, now_millis};

pub fn launch(core: Arc<Core>, instance_id: &str) -> Result<String> {
    let root = core.game_root();
    let record = core.store.load_instance(&root, instance_id)?;
    if core.is_running(instance_id) {
        bail!("The instance is already running");
    }
    if core
        .running_task_for(instance_id, &["install", "modpack"])
        .is_some()
    {
        bail!("Wait for the installation to finish before launching");
    }
    if core
        .running_task_for(instance_id, &["launch"])
        .is_some()
    {
        bail!("The instance is already launching");
    }
    let task_id = core.task_start_for(
        "launch",
        format!("Launching {}", record.name),
        Some(instance_id),
    );
    let task_for_task = task_id.clone();
    let core_ref = Arc::clone(&core);
    let id = instance_id.to_owned();
    core.runtime.spawn_blocking(move || {
        match prepare_and_spawn(Arc::clone(&core_ref), &id, &task_for_task) {
            Ok(()) => {}
            Err(error) => {
                let message = error.to_string();
                core_ref.task_finish(&task_for_task, Some(message.clone()));
                if message.contains("cancelled") {
                    core_ref.log(&id, "warning", "Launch cancelled");
                    core_ref.toast("info", "Launch cancelled");
                } else {
                    core_ref.log(&id, "error", format!("Launch failed: {message}"));
                    core_ref.toast("error", format!("Launch failed: {message}"));
                }
            }
        }
    });
    Ok(task_id)
}

fn prepare_and_spawn(core: Arc<Core>, instance_id: &str, task_id: &str) -> Result<()> {
    let root = core.game_root();
    let record = core.store.load_instance(&root, instance_id)?;
    let options = launch_options(&core, &record)?;
    let account = account_for_launch(&core)?;
    let log_id = instance_id.to_owned();
    let task_id_owned = task_id.to_owned();
    let core_ref = Arc::clone(&core);
    let meter = Arc::new(parking_lot::Mutex::new(SpeedMeter::new()));
    let meter_for_event = Arc::clone(&meter);
    let last_logged = Arc::new(parking_lot::Mutex::new(String::new()));
    let last_logged_for_event = Arc::clone(&last_logged);
    let events: crust_core::foundation::events::EventHandler = Arc::new(move |event: Event| {
        match event {
            Event::Plan(files) => {
                core_ref.task_plan(
                    &task_id_owned,
                    files
                        .into_iter()
                        .map(|PlannedFile { path, name, size }| (path, name, size))
                        .collect(),
                );
            }
            Event::Progress {
                downloaded,
                total,
                element,
                file_path,
                file,
                file_downloaded,
                file_total,
                file_done,
            } => {
                let speed = meter_for_event.lock().sample(downloaded);
                {
                    let mut logged = last_logged_for_event.lock();
                    if *logged != file {
                        *logged = file.clone();
                        core_ref.log(&log_id, "info", format!("Preparing {file}"));
                    }
                }
                core_ref.task_download(
                    &task_id_owned,
                    downloaded as i64,
                    total.max(downloaded) as i64,
                    format!("Downloading {element}"),
                    speed,
                    Some((
                        &file,
                        &file_path,
                        file_downloaded as i64,
                        file_total as i64,
                        file_done,
                    )),
                );
            }
            Event::Check {
                checked, total, ..
            } => {
                core_ref.task_update(&task_id_owned, checked as i64, total as i64, "Verifying files");
            }
            Event::Extract(element) => {
                core_ref.log(&log_id, "info", format!("Extracting {element}"));
                core_ref.task_message(&task_id_owned, format!("Extracting {element}"));
            }
            Event::Patch(element) => {
                core_ref.log(&log_id, "info", format!("Patching {element}"));
                core_ref.task_message(&task_id_owned, format!("Patching {element}"));
            }
            Event::Error(error) => {
                core_ref.log(&log_id, "error", error);
            }
            Event::Speed(_) | Event::Estimated(_) => {}
        }
    });
    let launch = Launch::new(options, account)
        .map_err(|error| anyhow::anyhow!("Could not initialize launcher: {error}"))?
        .with_events(events);
    core.task_update(task_id, 0, 0, "Verifying and completing game files");
    let prepared = core.runtime.block_on(async {
        tokio::select! {
            result = launch.prepare() => result.map_err(|error| {
                anyhow::anyhow!("Failed to prepare game files: {error}")
            }),
            _ = core.wait_task_cancelled(task_id) => bail!("Task cancelled"),
        }
    })?;
    if core.is_task_cancelled(task_id) {
        bail!("Task cancelled");
    }
    let plan = launch
        .plan(&prepared)
        .map_err(|error| anyhow::anyhow!("Failed to build the launch command: {error}"))?;
    core.task_update(task_id, 0, 0, "Starting process");

    let instance_dir = core.store.instance_dir(&root, instance_id)?;
    let logs_dir = instance_dir.join("logs");
    std::fs::create_dir_all(&logs_dir)?;
    let log_path = logs_dir.join("latest.log");
    let _ = std::fs::rename(&log_path, logs_dir.join("previous.log"));
    let log_file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;
    let log_file = Arc::new(parking_lot::Mutex::new(log_file));

    let mut command = Command::new(&plan.java);
    command
        .args(&plan.args)
        .current_dir(&plan.working_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("Could not start Java: {}", plan.java.display()))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    if let Some(stdout) = stdout {
        stream_output(Arc::clone(&core), instance_id, stdout, "info", log_file.clone());
    }
    if let Some(stderr) = stderr {
        stream_output(Arc::clone(&core), instance_id, stderr, "error", log_file.clone());
    }

    let child = Arc::new(parking_lot::Mutex::new(child));
    let started_at = now_millis();
    core.running.lock().insert(
        instance_id.to_owned(),
        RunningHandle {
            child: child.clone(),
            started_at,
            task_id: task_id.to_owned(),
        },
    );
    core.set_last_played(instance_id);
    core.notify_instances();
    core.emit(crate::api::types::CoreEvent {
        kind: "state".to_owned(),
        instance_id: Some(instance_id.to_owned()),
        message: "running".to_owned(),
        ..Default::default()
    });
    core.task_finish(task_id, None);
    core.toast("success", format!("Started {}", record.name));

    let core_ref = Arc::clone(&core);
    let id = instance_id.to_owned();
    core.runtime.spawn_blocking(move || {
        let status = {
            let mut child = child.lock();
            child.wait()
        };
        let code = status.as_ref().ok().and_then(|status| status.code());
        {
            let mut running = core_ref.running.lock();
            running.remove(&id);
        }
        match status {
            Ok(status) if status.success() => {
                core_ref.log(&id, "info", "Game exited normally");
            }
            Ok(_) => {
                core_ref.log(
                    &id,
                    "warning",
                    format!(
                        "Game process exited: {}",
                        code.map(|code| format!("Code {code}"))
                            .unwrap_or_else(|| "No exit code".to_owned())
                    ),
                );
                core_ref.toast(
                    "error",
                    format!(
                        "Game exited abnormally ({}) - check the logs",
                        code.map(|code| code.to_string())
                            .unwrap_or_else(|| "No exit code".to_owned())
                    ),
                );
            }
            Err(error) => {
                core_ref.log(&id, "error", format!("Failed to wait for the process: {error}"));
                core_ref.toast("error", format!("Failed to wait for the game process: {error}"));
            }
        }
        core_ref.notify_instances();
        core_ref.emit(crate::api::types::CoreEvent {
            kind: "state".to_owned(),
            instance_id: Some(id.clone()),
            message: "stopped".to_owned(),
            ..Default::default()
        });
    });
    Ok(())
}

fn stream_output(
    core: Arc<Core>,
    instance_id: &str,
    stream: impl std::io::Read + Send + 'static,
    level: &'static str,
    log_file: Arc<parking_lot::Mutex<std::fs::File>>,
) {
    let core_ref = core;
    let id = instance_id.to_owned();
    std::thread::spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            let clean = strip_ansi(&line);
            if clean.trim().is_empty() {
                continue;
            }
            let level = if level == "error" {
                detect_level(&clean, level)
            } else {
                detect_level(&clean, level)
            };
            {
                let mut file = log_file.lock();
                let _ = writeln!(file, "{clean}");
                let _ = file.flush();
            }
            core_ref.log(&id, level, clean);
        }
    });
}

fn detect_level(line: &str, fallback: &'static str) -> &'static str {
    let lower = line.to_ascii_lowercase();
    if lower.contains("/error") || lower.contains(" error ") || lower.contains("exception") {
        "error"
    } else if lower.contains("/warn") {
        "warning"
    } else {
        fallback
    }
}

fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            output.push(ch);
        }
    }
    output
}

pub fn stop(core: &Core, instance_id: &str) -> Result<()> {
    let handle = {
        let running = core.running.lock();
        running
            .get(instance_id)
            .map(|handle| handle.child.clone())
    };
    let Some(child) = handle else {
        bail!("The instance is not running");
    };
    core.task_update(
        &format!("stop-{instance_id}"),
        0,
        0,
        "Stopping process",
    );
    let result = {
        let mut child = child.lock();
        child.kill()
    };
    match result {
        Ok(()) => {
            core.log(instance_id, "warning", "Requested game process stop");
            core.toast("success", "Game stopped");
            Ok(())
        }
        Err(error) => Err(anyhow::anyhow!("Could not stop process: {error}")),
    }
}

pub fn is_running(core: &Core, instance_id: &str) -> bool {
    core.is_running(instance_id)
}

pub fn open_game_dir(core: &Core, instance_id: &str) -> Result<String> {
    let root = core.game_root();
    let dir = core.store.instance_dir(&root, instance_id)?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.to_string_lossy().to_string();
    let _ = open::that(&path);
    Ok(path)
}

pub fn running_started(core: &Core, instance_id: &str) -> Option<i64> {
    core.running
        .lock()
        .get(instance_id)
        .map(|handle| handle.started_at)
}
