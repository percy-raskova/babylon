//! The model lane (ADR096): the host owns one `llama-server` child on
//! loopback, started on the device the player's settings ask for, restarted
//! when that changes, stopped when the lane is dropped. A GPU that is not
//! there falls back to the CPU; the lane says so in [`LaneStatus`].

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::settings::{DecisionDevice, DecisionSettings, LaneRunning, LaneStatus};

/// How long a server may take to load its weights and answer `/health`.
const START_TIMEOUT: Duration = Duration::from_secs(180);

/// Starts a program that the kernel ends together with the thread that started it. It comes with util-linux, which
/// every Debian has.
const SETPRIV: &str = "/usr/bin/setpriv";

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
        let mut command = self.server();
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

    /// The server's program. A game that is stopped dead can't stop it, and it would go on holding gigabytes. It would
    /// also keep the port, so the next game would ask it and load a second one.
    fn server(&self) -> Command {
        let setpriv = Path::new(SETPRIV);
        let mut command = if setpriv.exists() {
            let mut wrapper = Command::new(setpriv);
            wrapper
                .args(["--pdeathsig", "KILL", "--"])
                .arg(&self.config.server_binary);
            wrapper
        } else {
            Command::new(&self.config.server_binary)
        };
        isolate(&mut command);
        // Packaged paths are absolute. ggml searches this directory for loadable libraries.
        if self.config.server_binary.is_absolute() && self.config.weights.is_absolute() {
            if let Some(root) = self.config.server_binary.parent() {
                command.current_dir(root);
            }
        }
        command
    }

    /// The first GPU the server can see (`--list-devices`), or why there is none.
    fn gpu_device(&self) -> Result<String, String> {
        let output = self
            .server()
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

/// Neither device discovery nor inference needs the writer's database credentials.
fn isolate(command: &mut Command) {
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .env("HOME", "/nonexistent")
        .env("__GL_SHADER_DISK_CACHE", "0");
    for key in [
        "VK_DRIVER_FILES",
        "VK_ICD_FILENAMES",
        "GGML_VK_VISIBLE_DEVICES",
        "CUDA_VISIBLE_DEVICES",
        "DRI_PRIME",
        "MESA_VK_DEVICE_SELECT",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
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

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Whether process `pid` still runs. One that has ended keeps its number until its parent asks for it.
    fn runs(pid: &str) -> bool {
        fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|stat| !stat.contains(") Z ") && !stat.contains(") X "))
    }

    #[test]
    fn a_model_child_receives_only_runtime_and_device_settings() {
        let mut command = Command::new("/usr/bin/env");
        command.env("BABYLON_RUNTIME_DSN", "sample-only");
        isolate(&mut command);
        let output = command.output().expect("read the child's environment");
        let text = String::from_utf8(output.stdout).expect("environment");
        assert!(text.contains("PATH=/usr/bin:/bin"));
        assert!(!text.contains("BABYLON_"));
        assert!(!text.contains("PGPASSWORD="));
        assert!(!text.contains("LD_PRELOAD="));
    }

    /// A game that is stopped dead can't stop its server, which holds gigabytes.
    #[test]
    fn a_server_ends_with_the_thread_that_started_it() {
        let folder = std::env::temp_dir().join(format!("babylon-lane-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("the test's folder");
        let server_binary = folder.join("llama-server");
        let own_number = folder.join("pid");
        fs::write(
            &server_binary,
            format!(
                "#!/bin/sh\necho $$ > {}\nexec sleep 60\n",
                own_number.display()
            ),
        )
        .expect("the stand-in program");
        fs::set_permissions(&server_binary, Permissions::from_mode(0o755))
            .expect("a program that runs");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a free port");
        let port = listener.local_addr().expect("the port").port();
        let answered = own_number.clone();
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut request = [0_u8; 512];
                let _ = stream.read(&mut request);
                let up = fs::read_to_string(&answered).is_ok_and(|pid| pid.ends_with('\n'));
                let status = if up { "200 OK" } else { "503 Loading" };
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
            }
        });
        let config = LaneConfig {
            server_binary,
            weights: folder.join("weights.gguf"),
            port,
            cpu_threads: 1,
            status_file: None,
        };
        let pid = thread::spawn(move || {
            let mut lane = Lane::new(config);
            let settings = DecisionSettings {
                device: DecisionDevice::Cpu,
                ..DecisionSettings::default()
            };
            assert_eq!(lane.ensure(&settings).running, LaneRunning::Cpu);
            let pid = fs::read_to_string(own_number).expect("the server wrote its number");
            assert!(runs(pid.trim()), "it runs as long as its thread does");
            // Whoever is stopped dead cleans nothing up.
            std::mem::forget(lane);
            pid.trim().to_owned()
        })
        .join()
        .expect("the thread that started the server");
        let deadline = Instant::now() + Duration::from_secs(10);
        while runs(&pid) {
            assert!(Instant::now() < deadline, "the server outlived its thread");
            thread::sleep(Duration::from_millis(20));
        }
        fs::remove_dir_all(&folder).expect("the test's folder goes");
    }
}
