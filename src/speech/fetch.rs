use super::store::Failure;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ureq::{Agent, AgentBuilder};

const CHUNK: usize = 64 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(60);
const TRANSFERS: usize = 4;

pub(super) fn agent(purpose: &str) -> Agent {
    AgentBuilder::new()
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout_read(TRANSFER_TIMEOUT)
        .max_idle_connections_per_host(TRANSFERS)
        .user_agent(&format!("Vibecodium/{} (local-first notes; {purpose})", env!("CARGO_PKG_VERSION")))
        .build()
}

pub(super) fn part(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

pub(super) fn fetch(agent: &Agent, url: &str, target: &Path, sha256: &str, step: &mut dyn FnMut(u64), cancel: &AtomicBool) -> Result<(), Failure> {
    let part = part(target);
    let result = write(agent, url, &part, sha256, step, cancel).and_then(|()| fs::rename(&part, target).map_err(Failure::Disk));
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn write(agent: &Agent, url: &str, part: &Path, sha256: &str, step: &mut dyn FnMut(u64), cancel: &AtomicBool) -> Result<(), Failure> {
    let response = agent.get(url).call().map_err(|error| Failure::Network(error.to_string()))?;
    let mut reader = response.into_reader();
    let mut file = File::create(part).map_err(Failure::Disk)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        let read = reader.read(&mut buffer).map_err(|error| Failure::Network(error.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read]).map_err(Failure::Disk)?;
        step(read as u64);
    }
    file.sync_all().map_err(Failure::Disk)?;
    let digest: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if digest == sha256 { Ok(()) } else { Err(Failure::Corrupt(url.to_owned())) }
}
