//! The verified local model and its one private, fully offloaded inference process.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::Builder;

use babylon_kernel::content_digest::{self, Sha256Stream};

use super::protocol::{self, Patterns};
use super::worker::{Deadline, Failure};

// The packaged helper checks the same release. A standalone client has no helper to trust.
const SERVER_MEMBERS: &str = include_str!("../../../../../tools/release/narrator_server.json");
const WEIGHTS: &str = "LFM3-1.7B-Q4_K_M.gguf";
const BYTES: u64 = 1_099_627_808;
pub(crate) const SHA256: &str = "3793e1e6e2266919d6e015287221b41100175a98eddaba92e111aed3b05c93c4";

/// A running child. Every early return after spawn goes through its destructor.
pub(super) struct Server {
    child: Child,
    port: u16,
    key: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn model_directory() -> Result<PathBuf, Failure> {
    // The packaged launcher preserves the player's original root before versioning XDG_DATA_HOME.
    let data = env::var_os("BABYLON_NARRATOR_DATA_HOME")
        .or_else(|| env::var_os("XDG_DATA_HOME").filter(|root| !root.is_empty()))
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .filter(|root| root.is_absolute())
        .ok_or(Failure::Unavailable)?;
    Ok(data.join("babylon/models"))
}

/// A settings read never starts a download or launches a process. File presence
/// alone cannot establish that the model is authentic or the GPU is suitable.
pub(crate) fn progress() -> String {
    let Ok(directory) = model_directory() else {
        return "Local narration unavailable. Check Babylon Setup.".into();
    };
    file_progress(&directory)
}

fn file_progress(directory: &Path) -> String {
    if directory.join(WEIGHTS).is_file() && directory.join("llama-b13171/llama-server").is_file() {
        return "Local narration on. Babylon verifies the files before use.".into();
    }
    let received = directory
        .join(format!("{WEIGHTS}.part"))
        .metadata()
        .ok()
        .filter(|file| file.is_file() && file.len() <= BYTES)
        .map_or(0, |file| file.len());
    format!(
        "Narration files incomplete ({} of {} MB). Factual reports available.",
        received / 1_000_000,
        BYTES.div_ceil(1_000_000)
    )
}

fn verify(model: &Path, deadline: &Deadline<'_>) -> Result<(), Failure> {
    let metadata = model.metadata().map_err(|_| Failure::Unavailable)?;
    if !metadata.is_file() || metadata.len() != BYTES {
        return Err(Failure::Integrity);
    }
    let file = File::open(model).map_err(|_| Failure::Unavailable)?;
    verify_bytes(file, BYTES, SHA256, deadline)
}

fn verify_bytes(
    mut file: impl Read,
    bytes: u64,
    expected: &str,
    deadline: &Deadline<'_>,
) -> Result<(), Failure> {
    use std::fmt::Write as _;
    let mut hash = Sha256Stream::new();
    let mut block = vec![0_u8; 256 * 1024];
    let mut left = bytes;
    loop {
        deadline.slice()?;
        let count = file.read(&mut block).map_err(|_| Failure::Integrity)?;
        if count == 0 {
            break;
        }
        left = left
            .checked_sub(u64::try_from(count).map_err(|_| Failure::Integrity)?)
            .ok_or(Failure::Integrity)?;
        hash.update(&block[..count]);
    }
    let mut digest = String::new();
    for byte in hash.finish() {
        write!(digest, "{byte:02x}").expect("writing to a string cannot fail");
    }
    if left != 0 || digest != expected {
        return Err(Failure::Integrity);
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct ServerMembers {
    files: BTreeMap<String, (u64, String)>,
    links: BTreeMap<String, String>,
}

/// Check every file the loader can see, including dynamically discovered GPU backends.
fn verify_server(root: &Path, manifest: &str, deadline: &Deadline<'_>) -> Result<(), Failure> {
    let mut expected: ServerMembers =
        serde_json::from_str(manifest).map_err(|_| Failure::Integrity)?;
    let metadata = root.symlink_metadata().map_err(|_| Failure::Unavailable)?;
    if !metadata.is_dir() || !expected.files.contains_key("llama-server") {
        return Err(Failure::Integrity);
    }
    for entry in root.read_dir().map_err(|_| Failure::Integrity)? {
        deadline.slice()?;
        let entry = entry.map_err(|_| Failure::Integrity)?;
        let name = entry.file_name();
        let name = name.to_str().ok_or(Failure::Integrity)?;
        if let Some(target) = expected.links.remove(name) {
            let link = fs::read_link(entry.path()).map_err(|_| Failure::Integrity)?;
            if link.as_os_str() != OsStr::new(&target) {
                return Err(Failure::Integrity);
            }
            continue;
        }
        let (bytes, digest) = expected.files.remove(name).ok_or(Failure::Integrity)?;
        // DirEntry::metadata does not follow symlinks.
        let info = entry.metadata().map_err(|_| Failure::Integrity)?;
        if !info.is_file() || info.len() != bytes {
            return Err(Failure::Integrity);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if info.nlink() != 1 || (name == "llama-server" && info.mode() & 0o100 == 0) {
                return Err(Failure::Integrity);
            }
        }
        let file = File::open(entry.path()).map_err(|_| Failure::Integrity)?;
        verify_bytes(file, bytes, &digest, deadline)?;
    }
    if !expected.files.is_empty() || !expected.links.is_empty() {
        return Err(Failure::Integrity);
    }
    Ok(())
}

fn command(root: &Path, model: &Path) -> Command {
    // As in the decision lane, leave no child behind even if the parent process dies.
    let mut command = Command::new("/usr/bin/setpriv");
    command
        // ggml also searches its working directory for loadable backends.
        .current_dir(root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .env("HOME", "/nonexistent")
        .env("__GL_SHADER_DISK_CACHE", "0")
        .args(["--pdeathsig", "KILL", "--"])
        .arg(root.join("llama-server"))
        .args([
            "--offline",
            "--host",
            "127.0.0.1",
            "--port",
            "0",
            "--alias",
            protocol::MODEL,
        ])
        .arg("--model")
        .arg(model)
        .args(["--device", "Vulkan0", "--gpu-layers", "99", "--fit", "off"])
        .args(["--ctx-size", "2048", "--threads", "2", "--parallel", "1"])
        .args([
            "--no-webui",
            "--no-agent",
            "--no-ui-mcp-proxy",
            "--no-slots",
        ])
        .args([
            "--no-cache-prompt",
            "--cache-ram",
            "0",
            "--reasoning",
            "off",
        ])
        .args([
            "--reasoning-budget",
            "0",
            "--no-reasoning-preserve",
            "-lv",
            "4",
        ])
        .args(["--api-key-file", "/dev/stdin"])
        .stdin(Stdio::piped());
    let nvidia = Path::new("/usr/share/vulkan/icd.d/nvidia_icd.json");
    if nvidia.is_file() {
        command.env("VK_DRIVER_FILES", nvidia);
    }
    command
}

impl Server {
    pub(super) fn start(deadline: &Deadline<'_>) -> Result<Self, Failure> {
        let directory = model_directory()?;
        let root = directory.join("llama-b13171");
        if !root.join("llama-server").is_file() {
            return Err(Failure::Unavailable);
        }
        let model = directory
            .join(WEIGHTS)
            .canonicalize()
            .map_err(|_| Failure::Unavailable)?;
        verify(&model, deadline)?;
        let mut secret = [0_u8; 32];
        File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(&mut secret))
            .map_err(|_| Failure::Launch)?;
        let key = content_digest::base32(&secret);
        let (reader, writer) = io::pipe().map_err(|_| Failure::Launch)?;
        deadline.slice()?;
        verify_server(&root, SERVER_MEMBERS, deadline)?;
        let child = command(&root, &model)
            .stdout(writer.try_clone().map_err(|_| Failure::Launch)?)
            .stderr(writer)
            .spawn()
            .map_err(|_| Failure::Launch)?;
        let mut server = Self {
            child,
            key,
            port: 0,
        };
        // Pass the key over a private pipe, never in argv, the environment or a file on disk.
        let mut input = server.child.stdin.take().ok_or(Failure::Launch)?;
        writeln!(input, "{}", server.key).map_err(|_| Failure::Launch)?;
        drop(input);

        let (ready, report) = mpsc::sync_channel(1);
        Builder::new()
            .name("narrator-startup".into())
            .spawn(move || {
                let mut log = BufReader::new(reader);
                let _ = ready.send(listening(&mut log));
                // Drain both server streams without retaining prompts or output.
                let _ = io::copy(&mut log, &mut io::sink());
            })
            .map_err(|_| Failure::Worker)?;
        loop {
            match report.recv_timeout(deadline.slice()?) {
                Ok(outcome) => {
                    server.port = outcome?;
                    return Ok(server);
                }
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Launch),
            }
        }
    }

    pub(super) fn generate(
        &mut self,
        system: &str,
        evidence: &str,
        pattern: Patterns,
        deadline: &Deadline<'_>,
    ) -> Result<String, Failure> {
        if self
            .child
            .try_wait()
            .map_err(|_| Failure::Launch)?
            .is_some()
        {
            return Err(Failure::Launch);
        }
        protocol::ask(self.port, &self.key, system, evidence, pattern, deadline)
    }
}

/// Accept the port assigned by the OS only after this child reports authentication and GPU placement.
fn listening(log: impl BufRead) -> Result<u16, Failure> {
    let mut authenticated = false;
    let mut hardware = false;
    let mut offloaded = false;
    for line in log.take(256 * 1024).split(b'\n') {
        let bytes = line.map_err(|_| Failure::Launch)?;
        // llama.cpp can truncate a token preview in the middle of a UTF-8 character.
        // A damaged log line supplies no evidence of authentication or GPU placement.
        let Ok(line) = std::str::from_utf8(&bytes) else {
            continue;
        };
        authenticated |= line.contains("api_keys: ****");
        if line.contains("using device Vulkan0 (") {
            let device = line.to_ascii_lowercase();
            hardware = !["llvmpipe", "lavapipe", "swiftshader", "software"]
                .iter()
                .any(|name| device.contains(name));
        }
        offloaded |= line.contains("offloaded 25/25 layers to GPU");
        if let Some((_, address)) = line.split_once("listening on ") {
            if !hardware || !offloaded {
                return Err(Failure::Gpu);
            }
            if !authenticated {
                return Err(Failure::Launch);
            }
            return address
                .trim()
                .strip_prefix("http://127.0.0.1:")
                .and_then(|port| port.parse().ok())
                .filter(|port| *port != 0)
                .ok_or(Failure::Launch);
        }
    }
    Err(Failure::Launch)
}

#[cfg(test)]
mod tests {
    use super::{Deadline, Failure, Server, ServerMembers};
    use std::path::Path;
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn progress_never_promises_inference_from_an_incomplete_download() {
        use std::fs::{self, File};
        use uuid::Uuid;
        let directory = std::env::temp_dir().join(format!("babylon-progress-{}", Uuid::new_v4()));
        fs::create_dir(&directory).expect("scratch folder");
        assert!(super::file_progress(&directory).contains("0 of 1100 MB"));
        let partial = directory.join(format!("{}.part", super::WEIGHTS));
        File::create_new(&partial)
            .expect("scratch file")
            .set_len(5_100_000)
            .expect("partial data");
        assert!(super::file_progress(&directory).contains("5 of 1100 MB"));
        fs::remove_file(partial).expect("discard scratch file");
        fs::remove_dir(directory).expect("discard scratch folder");
    }

    #[test]
    fn wrong_size_or_digest_fails_before_launch() {
        let (_send, stop) = mpsc::sync_channel(1);
        let deadline = Deadline::after(&stop, Duration::from_secs(5));
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let verify = |bytes: &[u8]| super::verify_bytes(bytes, 3, digest, &deadline);
        assert_eq!(verify(b"abc"), Ok(()));
        assert_eq!(verify(b"abd"), Err(Failure::Integrity));
        assert_eq!(verify(b"ab"), Err(Failure::Integrity));
        assert_eq!(verify(b"abcd"), Err(Failure::Integrity));
    }

    #[cfg(unix)]
    #[test]
    fn a_standalone_client_checks_all_server_files_and_links_before_execution() {
        use std::fs;
        use std::fs::Permissions;
        use std::os::unix::fs::{self as unix, PermissionsExt};
        use uuid::Uuid;

        let (_send, stop) = mpsc::sync_channel(1);
        let deadline = Deadline::after(&stop, Duration::from_secs(5));
        let release: ServerMembers =
            serde_json::from_str(super::SERVER_MEMBERS).expect("bundled server manifest");
        assert!(release.files.contains_key("llama-server"));
        assert!(release.files.contains_key("libggml-vulkan.so"));
        let root = std::env::temp_dir().join(format!("babylon-server-{}", Uuid::new_v4()));
        fs::create_dir(&root).expect("scratch folder");
        let binary = root.join("llama-server");
        let library = root.join("libstub.so.1");
        let link = root.join("libstub.so");
        fs::write(&binary, b"abc").expect("server");
        fs::set_permissions(&binary, Permissions::from_mode(0o700)).expect("executable");
        fs::write(&library, b"abc").expect("library");
        unix::symlink("libstub.so.1", &link).expect("alias");
        let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let manifest = serde_json::json!({
            "files": {"llama-server": [3, sha], "libstub.so.1": [3, sha]},
            "links": {"libstub.so": "libstub.so.1"},
        })
        .to_string();
        let verify = || super::verify_server(&root, &manifest, &deadline);
        assert_eq!(verify(), Ok(()));
        let cmd = super::command(&root, Path::new("unused"));
        assert_eq!(cmd.get_current_dir(), Some(root.as_path()));
        for path in [&binary, &library] {
            fs::write(path, b"abd").expect("change");
            assert_eq!(verify(), Err(Failure::Integrity));
            fs::write(path, b"abc").expect("restore");
        }
        let extra = root.join("libggml-cpu-extra.so");
        fs::write(&extra, b"abc").expect("extra backend");
        assert_eq!(verify(), Err(Failure::Integrity));
        fs::remove_file(extra).expect("discard extra");
        fs::remove_file(&link).expect("remove alias");
        assert_eq!(verify(), Err(Failure::Integrity));
        unix::symlink("llama-server", &link).expect("redirect alias");
        assert_eq!(verify(), Err(Failure::Integrity));
        for path in [&link, &library, &binary] {
            fs::remove_file(path).expect("discard scratch file");
        }
        fs::remove_dir(root).expect("discard scratch folder");
    }

    const BOOT: &str = "init: api_keys: ****abcd\nusing device Vulkan0 (NVIDIA GeForce RTX 3060)\noffloaded 25/25 layers to GPU\nlistening on http://127.0.0.1:39085\n";

    #[test]
    fn only_an_authenticated_loopback_listener_on_the_full_gpu_can_receive_a_prompt() {
        assert_eq!(super::listening(BOOT.as_bytes()), Ok(39085));
        for (before, after, expected) in [
            ("127.0.0.1", "0.0.0.0", Failure::Launch),
            ("39085", "0", Failure::Launch),
            ("api_keys", "missing", Failure::Launch),
            ("25/25", "24/25", Failure::Gpu),
            ("Vulkan0", "CPU", Failure::Gpu),
            ("NVIDIA", "llvmpipe", Failure::Gpu),
        ] {
            assert_eq!(
                super::listening(BOOT.replace(before, after).as_bytes()),
                Err(expected)
            );
        }
    }

    #[test]
    fn truncated_token_preview_cannot_attest_or_prevent_startup() {
        let mut log = b"tokenizer.ggml.tokens = ...\xe2\x80\n".to_vec();
        log.extend_from_slice(BOOT.as_bytes());
        assert_eq!(super::listening(log.as_slice()), Ok(39085));
        let mut damaged = b"init: api_keys: ****abcd\xe2\n".to_vec();
        damaged.extend_from_slice(BOOT.split_once('\n').expect("first line").1.as_bytes());
        assert_eq!(super::listening(damaged.as_slice()), Err(Failure::Launch));
    }

    #[test]
    fn process_drop_stops_and_reaps_the_owned_child() {
        let child = Command::new("/usr/bin/sleep")
            .arg("15")
            .spawn()
            .expect("a sleeping child");
        let process = format!("/proc/{}", child.id());
        let owned = Server {
            child,
            key: String::new(),
            port: 0,
        };
        assert!(Path::new(&process).is_dir());
        drop(owned);
        assert!(!Path::new(&process).exists());
    }
}
