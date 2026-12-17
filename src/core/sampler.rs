use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use sysinfo::{CpuRefreshKind, MemoryRefreshKind, System};

use super::cache::AppIds;
use super::history::{SystemHistory, record};
use super::models::{Command, CpuUsage, ProcessSamples, Section, Snapshot, SystemSample, View};
use crate::system::process_target::current_uid;
use crate::system::{Hardware, processes};

const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);

pub fn run(commands: Receiver<Command>, publish: impl Fn(u64, Result<Snapshot, sysinfo::Error>)) {
    let mut view = None;
    let mut revision = 0;
    let mut system = None;
    let mut next_sample = Instant::now();
    let mut last_sample = next_sample;
    let mut interval = SAMPLE_INTERVAL;
    let mut previous_cpu = false;
    let mut previous_processes: Option<Arc<ProcessSamples>> = None;
    let mut app_ids = AppIds::new();
    let mut history = SystemHistory::new();
    let uid = current_uid();
    let mut hardware = Hardware::default();

    loop {
        let command = if view.is_some() {
            commands.recv_timeout(next_sample.saturating_duration_since(Instant::now()))
        } else {
            commands.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };

        match command {
            Ok(Command::SetView {
                view: new_view,
                revision: new_revision,
            }) => {
                if new_view.is_none() {
                    previous_cpu = false;
                    hardware.reset_rates();
                    if history.back().is_some_and(|(_, sample)| sample.is_some()) {
                        history.push_back((Instant::now(), None));
                    }
                }
                if !matches!(
                    new_view,
                    Some(View::Processes | View::Overview { compact: false, .. })
                ) {
                    previous_processes = None;
                    app_ids.clear();
                }
                if view != new_view {
                    next_sample =
                        next_sample.min(last_sample + sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
                }
                view = new_view;
                revision = new_revision;
                continue;
            }
            Ok(Command::SetInterval(new_interval)) => {
                interval = new_interval.max(SAMPLE_INTERVAL);
                next_sample = last_sample + interval;
                continue;
            }
            Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }

        let sampled_at = Instant::now();
        if system.is_none() {
            match System::new() {
                Ok(detected) => system = Some(detected),
                Err(error) => {
                    publish(revision, Err(error));
                    last_sample = Instant::now();
                    next_sample = last_sample + interval;
                    continue;
                }
            }
        }
        let system = system.as_mut().unwrap();

        if matches!(
            view,
            Some(View::Processes | View::Overview { compact: false, .. })
        ) {
            let overview = matches!(view, Some(View::Overview { .. }));
            previous_processes = Some(Arc::new(processes::sample(
                system,
                overview,
                uid,
                sampled_at,
                previous_processes.as_deref(),
                &mut app_ids,
            )));
        } else if view == Some(View::Performance(Section::Cpu)) {
            system.refresh_cpu_specifics(CpuRefreshKind::nothing().with_usage().with_frequency());
        } else {
            system.refresh_cpu_usage();
        }
        let mut memory_kind = MemoryRefreshKind::nothing().with_ram();
        if view == Some(View::Performance(Section::Memory)) {
            memory_kind = memory_kind.with_swap();
        }
        system.refresh_memory_specifics(memory_kind);

        let usage = system.global_cpu_usage();
        let cpu_available = !system.cpus().is_empty() && usage.is_finite();
        let cpu = match (cpu_available, previous_cpu) {
            (false, _) => CpuUsage::Unavailable,
            (true, false) => CpuUsage::Collecting,
            (true, true) => CpuUsage::Percent(usage.clamp(0.0, 100.0)),
        };
        previous_cpu = cpu_available;
        let total_memory = system.total_memory();
        let memory = (total_memory > 0).then(|| (system.used_memory(), total_memory));

        record(&mut history, sampled_at, SystemSample { cpu, memory });
        let mut overview = Vec::new();
        if let Some(View::Overview { cards, .. }) = view {
            for (section, enabled) in Section::ALL.into_iter().zip(cards).skip(2) {
                if enabled {
                    overview.push(hardware.sample(
                        section,
                        system,
                        sampled_at,
                        previous_cpu,
                        false,
                    ));
                }
            }
        }
        let details = match view {
            Some(View::Performance(section)) => Some(hardware.sample(
                section,
                system,
                sampled_at,
                matches!(cpu, CpuUsage::Percent(_)),
                true,
            )),
            _ => None,
        };
        publish(
            revision,
            Ok(Snapshot {
                overview,
                history: history.clone(),
                processes: previous_processes.clone(),
                details,
            }),
        );
        last_sample = Instant::now();
        next_sample = last_sample + interval;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;

    use super::*;
    use crate::system::process_target::process_identity;

    #[test]
    fn samples_only_the_active_view_and_restarts_cpu_after_pause() {
        let (commands, receiver) = mpsc::channel();
        let (samples, updates) = mpsc::channel();
        let worker = thread::spawn(move || {
            run(receiver, |revision, sample| {
                let _ = samples.send((revision, sample));
            });
        });
        let set_view = |view, revision| commands.send(Command::SetView { view, revision }).unwrap();
        let receive = |expected_revision| {
            let (revision, sample) = updates.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(revision, expected_revision);
            sample.unwrap()
        };
        let cpu = |snapshot: &Snapshot| snapshot.history.back().unwrap().1.unwrap().cpu;

        set_view(Some(View::Processes), 1);
        let first = receive(1);
        assert!(matches!(cpu(&first), CpuUsage::Collecting));
        assert!(first.history.back().unwrap().1.unwrap().memory.is_some());
        let (identity, _) = process_identity(std::process::id()).unwrap();
        let rows = first.processes.unwrap();
        let row = &rows[&identity];
        assert!(!row.name.is_empty() && row.cpu.is_none() && row.rss > 0);
        let second = receive(1);
        assert!(matches!(cpu(&second), CpuUsage::Percent(_)));

        set_view(Some(View::Performance(Section::Cpu)), 2);
        let performance = receive(2);
        assert!(performance.processes.is_none());
        assert_eq!(performance.details.as_ref().unwrap().section, Section::Cpu);
        assert!(matches!(cpu(&performance), CpuUsage::Percent(_)));

        set_view(None, 3);
        assert!(matches!(
            updates.recv_timeout(SAMPLE_INTERVAL + Duration::from_millis(100)),
            Err(RecvTimeoutError::Timeout)
        ));

        set_view(Some(View::Processes), 4);
        let resumed = receive(4);
        assert!(resumed.history.iter().any(|(_, sample)| sample.is_none()));
        assert!(matches!(cpu(&resumed), CpuUsage::Collecting));
        assert!(matches!(cpu(&receive(4)), CpuUsage::Percent(_)));

        set_view(
            Some(View::Overview {
                cards: [true, false, false, false, true, false],
                compact: true,
            }),
            5,
        );
        let mini = receive(5);
        assert!(mini.processes.is_none());
        assert_eq!(mini.overview.len(), 1);
        assert_eq!(mini.overview[0].section, Section::Internet);
        set_view(
            Some(View::Overview {
                cards: [true; 6],
                compact: false,
            }),
            6,
        );
        let dashboard = receive(6);
        let apps = dashboard.processes.unwrap();
        assert!(apps.contains_key(&identity));
        assert!(apps.values().all(|sample| sample.owned));
        assert_eq!(dashboard.overview.len(), 4);
        commands.send(Command::Stop).unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn switching_sections_preserves_cpu_baseline() {
        let (commands, receiver) = mpsc::channel();
        let (samples, updates) = mpsc::channel();
        let worker = thread::spawn(move || {
            run(receiver, |revision, sample| {
                let _ = samples.send((revision, sample));
            })
        });
        let mut last = None;
        for (revision, section) in [(1, Section::Cpu), (2, Section::Memory), (3, Section::Cpu)] {
            commands
                .send(Command::SetView {
                    view: Some(View::Performance(section)),
                    revision,
                })
                .unwrap();
            let (current, sample) = updates.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(current, revision);
            last = sample.unwrap().details;
        }
        commands.send(Command::Stop).unwrap();
        worker.join().unwrap();
        let details = last.unwrap();
        assert!(
            details.groups[0]
                .series
                .iter()
                .any(|(_, value)| value.is_some())
        );
    }
}
