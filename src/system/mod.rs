mod battery;
mod cpu;
mod disk;
mod gpu;
mod memory;
mod network;
pub mod process_target;
pub mod processes;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use sysinfo::{Gpus, System};

use crate::core::models::{Details, Section};

#[derive(Default)]
pub struct Hardware {
    gpus: Option<Gpus>,
    physical_cores: Option<usize>,
    previous: HashMap<PathBuf, (Instant, [u64; 2])>,
    core_baseline: bool,
}

impl Hardware {
    pub fn reset_rates(&mut self) {
        self.previous.clear();
        self.core_baseline = false;
    }

    pub fn sample(
        &mut self,
        section: Section,
        system: &System,
        now: Instant,
        cpu_ready: bool,
        detailed: bool,
    ) -> Details {
        let groups = match section {
            Section::Cpu => self.cpu(system, cpu_ready),
            Section::Memory => memory::sample(system),
            Section::Gpu => self.gpu(detailed),
            Section::Disk => Self::disks(),
            Section::Internet => self.internet(now),
            Section::Battery => battery::batteries(detailed),
        };
        Details { section, groups }
    }
}

fn devices(root: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort_unstable();
    paths
}

fn text(path: &Path, attribute: &str) -> Option<String> {
    fs::read_to_string(path.join(attribute))
        .ok()
        .map(|value| value.trim().to_owned())
}

fn number(path: &Path, attribute: &str) -> Option<u64> {
    text(path, attribute)?.parse().ok()
}
