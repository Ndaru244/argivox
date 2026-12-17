use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use super::history::SystemHistory;
use crate::i18n::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Cpu,
    Memory,
    Gpu,
    Disk,
    Internet,
    Battery,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::Cpu,
        Self::Memory,
        Self::Gpu,
        Self::Disk,
        Self::Internet,
        Self::Battery,
    ];

    pub fn title(self) -> &'static str {
        tr(self.key())
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Gpu => "GPU",
            Self::Disk => "Disk",
            Self::Internet => "Network",
            Self::Battery => "Battery",
        }
    }

    pub fn empty(self) -> &'static str {
        match self {
            Self::Cpu | Self::Memory => tr("Hardware details unavailable"),
            Self::Gpu => tr("No GPUs detected"),
            Self::Disk => tr("No mounted storage available"),
            Self::Internet => tr("No Wi-Fi or Ethernet interfaces detected"),
            Self::Battery => tr("No battery detected"),
        }
    }
}

pub struct Detail {
    pub title: String,
    pub summary: Option<String>,
    pub rows: Vec<(&'static str, String)>,
    pub series: Vec<(String, Option<f64>)>,
    pub level: Option<f64>,
}

pub struct Details {
    pub section: Section,
    pub groups: Vec<Detail>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Overview { cards: [bool; 6], compact: bool },
    Processes,
    Performance(Section),
}

pub enum Command {
    SetView { view: Option<View>, revision: u64 },
    SetInterval(Duration),
    Stop,
}

#[derive(Clone, Copy)]
pub enum CpuUsage {
    Collecting,
    Unavailable,
    Percent(f32),
}

#[derive(Clone, Copy)]
pub struct SystemSample {
    pub cpu: CpuUsage,
    pub memory: Option<(u64, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub start_ticks: u64,
}

pub struct ProcessSample {
    pub name: String,
    pub cpu: Option<f32>,
    pub rss: u64,
    pub owned: bool,
    pub app_id: Option<String>,
    pub executable: Option<String>,
    pub parent: Option<u32>,
}

pub type ProcessSamples = HashMap<ProcessIdentity, ProcessSample>;

pub struct Snapshot {
    pub history: SystemHistory,
    pub processes: Option<Arc<ProcessSamples>>,
    pub overview: Vec<Details>,
    pub details: Option<Details>,
}

pub fn ancestry(pid: u32, parents: &HashMap<u32, Option<u32>>) -> Vec<u32> {
    let mut path = vec![pid];
    while let Some(Some(parent)) = parents.get(path.last().unwrap()) {
        if !parents.contains_key(parent) || path.contains(parent) {
            break;
        }
        path.push(*parent);
    }
    path.reverse();
    path
}

pub struct AppGroup<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub members: Vec<(u32, &'a ProcessSample)>,
    pub cpu: Option<f32>,
    pub rss: u64,
}

impl<'a> AppGroup<'a> {
    pub fn add(&mut self, pid: u32, sample: &'a ProcessSample) {
        self.members.push((pid, sample));
        self.rss = self.rss.saturating_add(sample.rss);
        if let Some(cpu) = sample.cpu {
            self.cpu = Some(self.cpu.unwrap_or_default() + cpu);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_totals_and_parent_paths() {
        let mut group = AppGroup {
            id: "test",
            name: "Test",
            members: vec![],
            cpu: None,
            rss: 0,
        };
        let sample = ProcessSample {
            name: "test".into(),
            cpu: Some(67.0),
            rss: 42,
            owned: true,
            app_id: None,
            executable: None,
            parent: Some(1),
        };
        group.add(2, &sample);
        group.add(3, &sample);
        assert_eq!((group.cpu, group.rss), (Some(134.0), 84));
        let parents = HashMap::from([(1, None), (2, Some(1)), (3, Some(2)), (4, Some(4))]);
        assert_eq!(ancestry(3, &parents), vec![1, 2, 3]);
        assert_eq!(ancestry(4, &parents), vec![4]);
    }
}
