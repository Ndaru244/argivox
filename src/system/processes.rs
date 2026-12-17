use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::time::Instant;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use super::process_target::{ProcessTarget, TargetError, process_identity};
use crate::core::cache::{AppIds, cached_app_id};
use crate::core::models::{ProcessIdentity, ProcessSample, ProcessSamples};

pub fn sample(
    system: &mut System,
    overview: bool,
    uid: u32,
    sampled_at: Instant,
    previous_processes: Option<&ProcessSamples>,
    app_ids: &mut AppIds,
) -> ProcessSamples {
    let pids = if overview {
        overview_pids(system, uid)
    } else {
        None
    };
    system.refresh_processes_specifics(
        pids.as_deref()
            .map_or(ProcessesToUpdate::All, ProcessesToUpdate::Some),
        true,
        ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_user(UpdateKind::Always)
            .with_exe(UpdateKind::OnlyIfNotSet)
            .without_tasks(),
    );
    let processes: ProcessSamples = system
        .processes()
        .values()
        .filter_map(|process| {
            let owned = process.user_id().is_some_and(|owner| **owner == uid);
            if overview && !owned {
                return None;
            }
            let (identity, name) = process_identity(process.pid().as_u32()).ok()?;
            let cpu = previous_processes
                .filter(|rows| rows.contains_key(&identity))
                .map(|_| process.cpu_usage())
                .filter(|cpu| cpu.is_finite());
            let metrics = ProcessSample {
                name,
                cpu,
                rss: process.memory(),
                owned,
                app_id: None,
                executable: process
                    .exe()
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().into_owned()),
                parent: process.parent().map(|pid| pid.as_u32()),
            };
            let app_id = if metrics.owned {
                cached_app_id(app_ids, identity, sampled_at, || {
                    fs::read_to_string(format!("/proc/{}/cgroup", identity.pid))
                        .ok()
                        .and_then(|cgroup| app_id_from_scope(&cgroup))
                })
            } else {
                None
            };
            Some((identity, ProcessSample { app_id, ..metrics }))
        })
        .collect();
    app_ids.retain(|id, _| processes.get(id).is_some_and(|sample| sample.owned));
    processes
}

fn overview_pids(system: &System, uid: u32) -> Option<Vec<Pid>> {
    let mut missing: HashSet<_> = system.processes().keys().copied().collect();
    let mut pids = Vec::new();
    for entry in fs::read_dir("/proc").ok()? {
        let entry = entry.ok()?;
        let Ok(pid) = entry.file_name().to_str()?.parse::<u32>() else {
            continue;
        };
        let pid = Pid::from_u32(pid);
        missing.remove(&pid);
        if system
            .process(pid)
            .and_then(|process| process.user_id())
            .is_some_and(|id| **id == uid)
            || !entry.metadata().is_ok_and(|meta| meta.uid() != uid)
        {
            pids.push(pid);
        }
    }
    pids.extend(missing);
    Some(pids)
}

fn app_id_from_scope(cgroup: &str) -> Option<String> {
    cgroup.split(['/', '\n']).find_map(|component| {
        let scope = component.strip_prefix("app-")?.strip_suffix(".scope")?;
        let id = scope
            .rsplit_once('-')
            .filter(|(_, instance)| instance.bytes().all(|byte| byte.is_ascii_digit()))
            .map_or(scope, |(id, _)| id);
        let id = id
            .strip_prefix("gnome-")
            .or_else(|| id.strip_prefix("flatpak-"))
            .unwrap_or(id);
        Some(id.replace("\\x2d", "-"))
    })
}

pub struct AppMember {
    pub identity: ProcessIdentity,
    pub scope: Option<String>,
    pub executable: Option<String>,
}

impl AppMember {
    fn verify(&self) -> Result<(), TargetError> {
        let pid = self.identity.pid;
        let scope = fs::read_to_string(format!("/proc/{pid}/cgroup"))?;
        if app_id_from_scope(&scope) != self.scope {
            return Err(TargetError::AppChanged);
        }
        if let Some(expected) = &self.executable {
            let path = fs::read_link(format!("/proc/{pid}/exe"))?;
            if path.file_name().and_then(|name| name.to_str()) != Some(expected.as_str()) {
                return Err(TargetError::AppChanged);
            }
        } else if self.scope.is_none() {
            return Err(TargetError::Unavailable);
        }
        Ok(())
    }

    fn open(self) -> Result<AppTarget, TargetError> {
        let target = ProcessTarget::open(self.identity)?;
        self.verify()?;
        Ok(AppTarget(self, target))
    }
}

struct AppTarget(AppMember, ProcessTarget);

impl AppTarget {
    fn terminate(self) -> Result<(), TargetError> {
        self.0.verify()?;
        self.1.terminate()
    }
}

pub struct AppTargets(Vec<AppTarget>);

impl AppTargets {
    pub fn open(members: Vec<AppMember>) -> (Self, Vec<(u32, TargetError)>) {
        let mut targets = Vec::new();
        let mut skipped = Vec::new();
        for member in members {
            let pid = member.identity.pid;
            match member.open() {
                Ok(target) => targets.push(target),
                Err(error) => skipped.push((pid, error)),
            }
        }
        (Self(targets), skipped)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn terminate(self) -> Vec<(u32, TargetError)> {
        let mut failed = Vec::new();
        for target in self.0 {
            let pid = target.0.identity.pid;
            if let Err(error) = target.terminate()
                && error != TargetError::Exited
            {
                failed.push((pid, error));
            }
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::system::process_target::current_uid;

    #[test]
    fn closing_app_only_signals_verified_members() {
        use std::os::unix::process::ExitStatusExt;
        use std::process::Command;

        if current_uid() == 0 {
            return;
        }
        let mut children = [0, 1, 2].map(|_| Command::new("sleep").arg("10").spawn().unwrap());
        let member = |pid| AppMember {
            identity: process_identity(pid).unwrap().0,
            scope: app_id_from_scope(&fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap()),
            executable: Some("sleep".into()),
        };
        let mut stale = member(children[2].id());
        stale.executable = Some("changed".into());
        let (targets, skipped) = AppTargets::open(vec![
            member(children[0].id()),
            member(children[1].id()),
            stale,
            member(std::process::id()),
        ]);
        assert_eq!(
            skipped,
            vec![
                (children[2].id(), TargetError::AppChanged),
                (std::process::id(), TargetError::SelfProcess),
            ]
        );
        assert_eq!(targets.len(), 2);
        assert!(targets.terminate().is_empty());
        for child in &mut children[..2] {
            assert_eq!(child.wait().unwrap().signal(), Some(15));
        }
        assert!(children[2].try_wait().unwrap().is_none());
        children[2].kill().unwrap();
        children[2].wait().unwrap();
    }

    #[test]
    fn overview_selects_user_pids() {
        let system = System::new().unwrap();
        let pids = overview_pids(&system, current_uid()).unwrap();
        assert!(pids.contains(&Pid::from_u32(std::process::id())));
        if current_uid() != 0 && fs::metadata("/proc/1").is_ok_and(|meta| meta.uid() == 0) {
            assert!(!pids.contains(&Pid::from_u32(1)));
        }
    }

    #[test]
    fn overview_removes_exited_processes_from_sysinfo() {
        let mut system = System::new().unwrap();
        let mut child = std::process::Command::new("sleep")
            .arg("10")
            .spawn()
            .unwrap();
        let pid = Pid::from_u32(child.id());
        let kind = ProcessRefreshKind::nothing().without_tasks();
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, kind);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(system.process(pid).is_some());
        let pids = overview_pids(&system, current_uid()).unwrap();
        assert!(pids.contains(&pid));
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, kind);
        assert!(system.process(pid).is_none());
    }

    #[test]
    fn reads_desktop_app_ids_from_systemd_scopes() {
        assert_eq!(
            app_id_from_scope("0::/app.slice/app-gnome-org.example.My\\x2dApp-247.scope")
                .as_deref(),
            Some("org.example.My-App")
        );
        assert_eq!(
            app_id_from_scope("0::/session.slice/dbus-broker.service"),
            None
        );
    }
}
