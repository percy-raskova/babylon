//! The model lane (ADR096): the host owns one `llama-server` child on
//! loopback, started on the device the player's settings ask for, restarted
//! when that changes, stopped when the lane is dropped. A GPU that is not
//! there falls back to the CPU; the lane says so in [`LaneStatus`].

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::settings::{DecisionDevice, DecisionSettings, LaneRunning, LaneStatus};

/// How long a server may take to load its weights and answer `/health`.
const START_TIMEOUT: Duration = Duration::from_secs(180);

/// Where the server and weights are, and how to run them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneConfig {
    /// A llama.cpp `llama-server` built with the Vulkan backend: it serves
    /// the CPU with `-ngl 0` and the GPU with `-ngl 99`.
    pub server_binary: PathBuf,
    pub weights: PathBuf,
    pub port: u16,
    pub cpu_threads: u32,
    /// Where the lane reports to the settings row; `None` reports nowhere.
    pub status_file: Option<PathBuf>,
}

/// The running lane.
#[derive(Debug)]
pub struct Lane {
    config: LaneConfig,
    child: Option<Child>,
    running: LaneRunning,
}

impl Lane {
    /// A lane with nothing running yet.
    #[must_use]
    pub fn new(config: LaneConfig) -> Self {
        Self {
            config,
            child: None,
            running: LaneRunning::Off,
        }
    }

    /// The device the server is running on now.
    #[must_use]
    pub const fn running(&self) -> LaneRunning {
        self.running
    }

    /// The loopback port.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.config.port
    }

    /// Bring the lane to what `settings` ask: off when disabled, else the
    /// asked device, else the CPU. Writes and returns the status.
    pub fn ensure(&mut self, settings: &DecisionSettings) -> LaneStatus {
        let status = self.reconcile(settings);
        self.report(&status);
        status
    }

    /// Write `status` for the settings row. It is a report for the menu, so a failed write never
    /// stops play.
    pub fn report(&self, status: &LaneStatus) {
        if let Some(path) = &self.config.status_file {
            let _ = status.write_to(path);
        }
    }

    fn reconcile(&mut self, settings: &DecisionSettings) -> LaneStatus {
        let asked = settings.device;
        if !settings.enabled {
            self.stop();
            return LaneStatus::now(
                asked,
                LaneRunning::Off,
                "the decision model is off".to_owned(),
            );
        }
        let want = match asked {
            DecisionDevice::Cpu => LaneRunning::Cpu,
            DecisionDevice::Gpu => LaneRunning::Gpu,
        };
        if self.running == want && self.child_alive() {
            return LaneStatus::now(asked, want, format!("running on {}", name(want)));
        }
        self.stop();
        match self.start(want) {
            Ok(()) => LaneStatus::now(asked, want, format!("running on {}", name(want))),
            Err(why) if want == LaneRunning::Gpu => match self.start(LaneRunning::Cpu) {
                Ok(()) => LaneStatus::now(
                    asked,
                    LaneRunning::Cpu,
                    format!("GPU unavailable, using CPU: {why}"),
                ),
                Err(cpu_why) => LaneStatus::now(
                    asked,
                    LaneRunning::Off,
                    format!("could not start the model: {why}; on CPU: {cpu_why}"),
                ),
            },
            Err(why) => LaneStatus::now(
                asked,
                LaneRunning::Off,
                format!("could not start the model: {why}"),
            ),
        }
    }

    fn child_alive(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    fn start(&mut self, device: LaneRunning) -> Result<(), String> {
        let (layers, placement) = match device {
            LaneRunning::Gpu => ("99", self.gpu_device()?),
            // Keep the CPU lane off the GPU entirely.
            LaneRunning::Cpu
            | LaneRunning::Off
            | LaneRunning::NotInstalled
            | LaneRunning::TooSlow => ("0", "none".to_owned()),
        };
        let mut command = Command::new(&self.config.server_binary);
        command
            .arg("-m")
            .arg(&self.config.weights)
            .args(["--host", "127.0.0.1", "--port"])
            .arg(self.config.port.to_string())
            .args(["-t", &self.config.cpu_threads.to_string()])
            .args(["-ngl", layers, "--device", &placement])
            // Flash attention changes d1's answers on the Vulkan backend (measured 2026-12-14:
            // up to 25 points, the top act different for 5 of 8 panel actors); off, the GPU
            // matches the reference within 0.7 points.
            .args(["-fa", "off"])
            .args(["-b", "2048", "-ub", "2048", "-c", "4096", "--no-webui"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("spawn: {e}"))?;
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            if let Ok(Some(exit)) = child.try_wait() {
                let mut log = String::new();
                if let Some(mut err) = child.stderr.take() {
                    let _ = err.read_to_string(&mut log);
                }
                let tail: String = log.lines().rev().take(3).collect::<Vec<_>>().join(" | ");
                return Err(format!("server exited ({exit}): {tail}"));
            }
            if healthy(self.config.port) {
                break;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err("server did not become healthy in time".to_owned());
            }
            thread::sleep(Duration::from_millis(250));
        }
        // Drain stderr so a chatty server never blocks on a full pipe.
        if let Some(mut err) = child.stderr.take() {
            thread::spawn(move || {
                let mut sink = [0_u8; 8192];
                while matches!(err.read(&mut sink), Ok(n) if n > 0) {}
            });
        }
        self.child = Some(child);
        self.running = device;
        Ok(())
    }

    /// The first GPU the server can see (`--list-devices`), or why there is none.
    fn gpu_device(&self) -> Result<String, String> {
        let output = Command::new(&self.config.server_binary)
            .arg("--list-devices")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("list devices: {e}"))?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        text.lines()
            .filter_map(|line| line.trim().split_once(':'))
            .map(|(name, _)| name.trim())
            .find(|name| name.starts_with("Vulkan") || name.starts_with("CUDA"))
            .map(str::to_owned)
            .ok_or_else(|| "no Vulkan or CUDA device found".to_owned())
    }

    /// Stop the server, if one runs.
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.running = LaneRunning::Off;
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        self.stop();
    }
}

const fn name(device: LaneRunning) -> &'static str {
    match device {
        LaneRunning::Cpu => "CPU",
        LaneRunning::Gpu => "GPU",
        LaneRunning::Off | LaneRunning::NotInstalled | LaneRunning::TooSlow => "nothing",
    }
}

fn get(port: u16, path: &str) -> Option<String> {
    let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    let mut stream = TcpStream::connect_timeout(&addr.into(), Duration::from_secs(2)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).ok()?;
    reply.starts_with("HTTP/1.1 200").then_some(reply)
}

fn healthy(port: u16) -> bool {
    get(port, "/health").is_some()
}
