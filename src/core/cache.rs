use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::models::ProcessIdentity;

pub type AppIds = HashMap<ProcessIdentity, (Instant, Option<String>)>;

pub fn cached_app_id(
    cache: &mut AppIds,
    identity: ProcessIdentity,
    now: Instant,
    read: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let entry = cache.entry(identity).or_insert((now, None));
    if now >= entry.0 {
        *entry = (now + Duration::from_secs(5), read());
    }
    entry.1.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_cache_expires_and_separates_reused_pids() {
        let mut cache = HashMap::new();
        let now = Instant::now();
        let id = ProcessIdentity {
            pid: 42,
            start_ticks: 1,
        };
        let reused = ProcessIdentity {
            start_ticks: 2,
            ..id
        };
        let first = cached_app_id(&mut cache, id, now, || Some("app".into()));
        assert_eq!(first.as_deref(), Some("app"));
        assert_eq!(cached_app_id(&mut cache, id, now, || unreachable!()), first);
        assert_eq!(cached_app_id(&mut cache, reused, now, || None), None);
        let later = now + Duration::from_secs(5);
        assert_eq!(cached_app_id(&mut cache, id, later, || None), None);
    }
}
