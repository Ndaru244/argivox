use crate::core::models::ProcessIdentity;
use crate::i18n::tr;
use std::ffi::{c_int, c_uint, c_void};
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::ptr;

use gtk4::glib::ffi::{G_IO_IN, GPollFD, g_poll};

const ESRCH: i32 = 3;
const SIGTERM: i32 = 15;

unsafe extern "C" {
    fn pidfd_open(pid: c_int, flags: c_uint) -> c_int;
    fn pidfd_send_signal(fd: c_int, signal: c_int, info: *const c_void, flags: c_uint) -> c_int;
    fn geteuid() -> c_uint;
    fn getsid(pid: c_int) -> c_int;
}

#[derive(Debug, PartialEq, Eq)]
pub enum TargetError {
    Exited,
    PermissionDenied,
    SelfProcess,
    Root,
    ReservedPid,
    OtherUser,
    Ancestor,
    SessionLeader,
    SystemGroup,
    SessionGroup,
    AppChanged,
    Unavailable,
}

impl From<io::Error> for TargetError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::Exited,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            _ if error.raw_os_error() == Some(ESRCH) => Self::Exited,
            _ => Self::Unavailable,
        }
    }
}

impl TargetError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Exited => tr("Process already exited"),
            Self::PermissionDenied => tr("Permission denied"),
            Self::SelfProcess => {
                tr("Argivox protects its own process. Use the window close button.")
            }
            Self::Root => tr("Ending processes is disabled while Argivox runs as root."),
            Self::ReservedPid => tr("This PID is reserved for the system."),
            Self::OtherUser => tr("The process uses a different user ID."),
            Self::Ancestor => tr("This process is in the chain that launched Argivox."),
            Self::SessionLeader => {
                tr("This process leads a session. Ending it may disconnect other processes.")
            }
            Self::SystemGroup => tr("Argivox protects processes in system service groups."),
            Self::SessionGroup => tr("Argivox protects processes in login session groups."),
            Self::AppChanged => tr("The process no longer matches this app."),
            Self::Unavailable => tr("Could not verify or end the process"),
        }
    }
}

fn parse_stat(stat: &[u8]) -> Option<(&[u8], u64, bool)> {
    let name_start = stat.iter().position(|byte| *byte == b'(')?;
    let name_end = stat.iter().rposition(|byte| *byte == b')')?;
    let name = stat.get(name_start + 1..name_end)?;
    let mut fields = stat[name_end + 1..]
        .split(|byte| byte.is_ascii_whitespace())
        .filter(|field| !field.is_empty());
    let alive = !matches!(fields.next()?, b"Z" | b"X" | b"x");
    let start_ticks = std::str::from_utf8(fields.nth(18)?).ok()?.parse().ok()?;
    Some((name, start_ticks, alive))
}

pub fn process_identity(pid: u32) -> Result<(ProcessIdentity, String), TargetError> {
    let stat = fs::read(format!("/proc/{pid}/stat"))?;
    let (name, start_ticks, alive) = parse_stat(&stat).ok_or(TargetError::Unavailable)?;
    if !alive {
        return Err(TargetError::Exited);
    }
    Ok((
        ProcessIdentity { pid, start_ticks },
        display_text(&String::from_utf8_lossy(name)),
    ))
}

pub fn display_text(text: &str) -> String {
    text
        .chars()
        .map(|ch| {
            if ch.is_control()
                || matches!(
                    ch,
                    '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                )
            {
                '\u{fffd}'
            } else {
                ch
            }
        })
        .collect()
}

pub fn current_uid() -> u32 {
    unsafe { geteuid() }
}

fn group_protection(cgroup: &str) -> Option<TargetError> {
    cgroup.split(['/', '\n']).find_map(|part| match part {
        "init.scope" | "system.slice" => Some(TargetError::SystemGroup),
        "session.slice" => Some(TargetError::SessionGroup),
        part if part.starts_with("session-") && part.ends_with(".scope") => {
            Some(TargetError::SessionGroup)
        }
        _ => None,
    })
}

pub fn check_target(expected: ProcessIdentity) -> Result<(), TargetError> {
    let uid = current_uid();
    if expected.pid == std::process::id() {
        return Err(TargetError::SelfProcess);
    }
    if expected.pid <= 1 {
        return Err(TargetError::ReservedPid);
    }
    if uid == 0 {
        return Err(TargetError::Root);
    }
    if process_identity(expected.pid)?.0 != expected {
        return Err(TargetError::Exited);
    }
    let status = fs::read_to_string(format!("/proc/{}/status", expected.pid))?;
    let owners = status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .ok_or(TargetError::Unavailable)?;
    let owners: Vec<_> = owners
        .split_whitespace()
        .map(str::parse::<u32>)
        .collect::<Result<_, _>>()
        .map_err(|_| TargetError::Unavailable)?;
    if owners.as_slice() != [uid; 4] {
        return Err(TargetError::OtherUser);
    }
    let mut ancestor = std::process::id();
    while ancestor > 1 {
        let status = fs::read_to_string(format!("/proc/{ancestor}/status"))?;
        ancestor = status
            .lines()
            .find_map(|line| line.strip_prefix("PPid:"))
            .and_then(|pid| pid.trim().parse().ok())
            .ok_or(TargetError::Unavailable)?;
        if ancestor == expected.pid {
            return Err(TargetError::Ancestor);
        }
    }
    let pid = c_int::try_from(expected.pid).map_err(|_| TargetError::Unavailable)?;
    let session = unsafe { getsid(pid) };
    if session < 0 {
        return Err(io::Error::last_os_error().into());
    }
    let cgroup = fs::read_to_string(format!("/proc/{pid}/cgroup"))?;
    if session == pid {
        return Err(TargetError::SessionLeader);
    }
    if let Some(reason) = group_protection(&cgroup) {
        return Err(reason);
    }
    Ok(())
}

pub struct ProcessTarget(OwnedFd, ProcessIdentity);

impl ProcessTarget {
    pub fn open(expected: ProcessIdentity) -> Result<Self, TargetError> {
        let pid = c_int::try_from(expected.pid).map_err(|_| TargetError::Unavailable)?;
        let fd = unsafe { pidfd_open(pid, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        let target = Self(unsafe { OwnedFd::from_raw_fd(fd) }, expected);
        check_target(expected)?;
        target.signal(0)?;
        Ok(target)
    }

    pub fn terminate(&self) -> Result<(), TargetError> {
        check_target(self.1)?;
        self.signal(SIGTERM)
    }

    fn signal(&self, signal: c_int) -> Result<(), TargetError> {
        let fd = self.0.as_raw_fd();
        let mut poll = GPollFD {
            fd,
            events: G_IO_IN as u16,
            revents: 0,
        };
        match unsafe { g_poll(&mut poll, 1, 0) } {
            0 => {}
            1 => return Err(TargetError::Exited),
            _ => return Err(io::Error::last_os_error().into()),
        }
        if unsafe { pidfd_send_signal(fd, signal, ptr::null(), 0) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error().into())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;
    use std::process::Command;

    use super::*;

    #[test]
    fn sanitizes_display_text() {
        assert_eq!(display_text("a\n\u{202e}b"), "a��b");
    }

    #[test]
    fn uses_kernel_start_ticks_and_signals_only_the_verified_child() {
        let stat = b"42 (<a>)\nname) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 890 0";
        assert_eq!(parse_stat(stat), Some((&b"<a>)\nname"[..], 890, true)));
        assert_eq!(
            TargetError::from(io::Error::from_raw_os_error(1)),
            TargetError::PermissionDenied
        );
        let (own_identity, _) = process_identity(std::process::id()).unwrap();
        assert_eq!(check_target(own_identity), Err(TargetError::SelfProcess));
        assert_eq!(
            check_target(ProcessIdentity {
                pid: 1,
                start_ticks: 0
            }),
            Err(TargetError::ReservedPid)
        );
        assert_eq!(
            group_protection(
                "0::/user.slice/user-1000.slice/user@1000.service/session.slice/dbus-broker.service"
            ),
            Some(TargetError::SessionGroup)
        );
        assert_eq!(
            group_protection("0::/session-3.scope"),
            Some(TargetError::SessionGroup)
        );
        assert_eq!(
            group_protection("0::/system.slice/test.service"),
            Some(TargetError::SystemGroup)
        );
        assert_eq!(
            group_protection("0::/init.scope"),
            Some(TargetError::SystemGroup)
        );
        assert_eq!(
            group_protection(
                "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-org.gnome.TextEditor.scope"
            ),
            None
        );
        if current_uid() == 0 {
            return;
        }

        let mut child = Command::new("sleep").arg("10").spawn().unwrap();
        let mut other = Command::new("sleep").arg("10").spawn().unwrap();
        let (identity, _) = process_identity(child.id()).unwrap();
        let reused = ProcessIdentity {
            start_ticks: identity.start_ticks + 1,
            ..identity
        };
        assert!(matches!(
            ProcessTarget::open(reused),
            Err(TargetError::Exited)
        ));
        drop(ProcessTarget::open(identity).unwrap());
        assert!(child.try_wait().unwrap().is_none());

        let target = ProcessTarget::open(identity).unwrap();
        target.terminate().unwrap();
        assert_eq!(child.wait().unwrap().signal(), Some(SIGTERM));
        assert_eq!(target.terminate(), Err(TargetError::Exited));
        assert!(other.try_wait().unwrap().is_none());
        other.kill().unwrap();
        other.wait().unwrap();
    }
}
