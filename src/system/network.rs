use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{Hardware, devices, number, text};
use crate::core::models::Detail;
use crate::i18n::tr;
use crate::utils::format::{size, speed};

impl Hardware {
    pub(super) fn internet(&mut self, now: Instant) -> Vec<Detail> {
        let mut previous = std::mem::take(&mut self.previous);
        devices("/sys/class/net")
            .into_iter()
            .filter_map(|path| {
                let wifi = path.join("wireless").exists() || path.join("phy80211").exists();
                if !wifi && (!path.join("device").exists() || number(&path, "type") != Some(1)) {
                    return None;
                }
                let rx = number(&path, "statistics/rx_bytes")?;
                let tx = number(&path, "statistics/tx_bytes")?;
                let rates = self.rates(&mut previous, &path, now, [rx, tx]);
                let connection = match number(&path, "carrier") {
                    Some(1) => tr("Connected"),
                    Some(0) => tr("Disconnected"),
                    _ if text(&path, "operstate").as_deref() == Some("down") => tr("Disconnected"),
                    _ => tr("Unknown"),
                };
                let name = path.file_name()?.to_string_lossy();
                Some(Detail {
                    summary: None,
                    title: format!("{} ({name})", if wifi { "Wi-Fi" } else { "Ethernet" }),
                    rows: vec![
                        (tr("Link"), connection.into()),
                        (
                            tr("Link speed"),
                            number(&path, "speed")
                                .filter(|speed| *speed > 0)
                                .map_or_else(
                                    || tr("Unavailable").into(),
                                    |speed| format!("{speed} Mb/s"),
                                ),
                        ),
                        (tr("Receive"), speed(rates[0])),
                        (tr("Send"), speed(rates[1])),
                        (tr("Received"), size(rx)),
                        (tr("Sent"), size(tx)),
                    ],
                    series: vec![
                        (tr("Download").into(), rates[0]),
                        (tr("Upload").into(), rates[1]),
                    ],
                    level: None,
                })
            })
            .collect()
    }

    fn rates(
        &mut self,
        previous: &mut HashMap<PathBuf, (Instant, [u64; 2])>,
        path: &Path,
        now: Instant,
        counters: [u64; 2],
    ) -> [Option<f64>; 2] {
        let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let rates = previous.remove(&key).map_or([None; 2], |(then, old)| {
            let elapsed = now.duration_since(then);
            std::array::from_fn(|index| per_second(old[index], counters[index], elapsed))
        });
        self.previous.insert(key, (now, counters));
        rates
    }
}

fn per_second(before: u64, after: u64, elapsed: Duration) -> Option<f64> {
    (!elapsed.is_zero()).then_some(after.checked_sub(before)? as f64 / elapsed.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_use_elapsed_time_without_wrapping() {
        assert_eq!(per_second(4, 17, Duration::from_millis(500)), Some(26.0));
        assert_eq!(per_second(17, 4, Duration::from_secs(1)), None);
        assert_eq!(per_second(4, 17, Duration::ZERO), None);
    }
}
