use std::path::Path;

use super::Hardware;
use crate::utils::format::size;
use crate::core::models::Detail;
use crate::i18n::tr;

impl Hardware {
    pub(super) fn disks() -> Vec<Detail> {
        let Ok(disks) = sysinfo::Disks::new_with_refreshed_list_specifics(
            sysinfo::DiskRefreshKind::nothing().with_storage(),
        ) else {
            return Vec::new();
        };
        let mut groups = Vec::new();
        for disk in &disks {
            let total = disk.total_space();
            let available = disk.available_space();
            let Some(level) = storage_level(total, available) else {
                continue;
            };
            groups.push(Detail {
                summary: (disk.mount_point() == Path::new("/")).then(|| {
                    localized_format!("/  ·  {} available", "/  ·  {} tersedia", size(available))
                }),
                title: format!(
                    "{}   ·   {}",
                    disk.mount_point().display(),
                    disk.name().to_string_lossy()
                ),
                rows: vec![
                    (
                        tr("Space used"),
                        localized_format!(
                            "{} of {}  ({:.1}%)",
                            "{} dari {}  ({:.1}%)",
                            size(total - available),
                            size(total),
                            level * 100.0
                        ),
                    ),
                    (tr("Available"), size(available)),
                    (
                        tr("File system"),
                        disk.file_system().to_string_lossy().into_owned(),
                    ),
                ],
                series: vec![],
                level: Some(level),
            });
        }
        groups.sort_by(|a, b| a.title.cmp(&b.title));
        groups
    }
}

fn storage_level(total: u64, available: u64) -> Option<f64> {
    (total > 0).then_some(total.checked_sub(available)? as f64 / total as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_uses_capacity_and_available_space() {
        assert_eq!(storage_level(400, 100), Some(0.75));
        assert_eq!(storage_level(0, 0), None);
        assert_eq!(storage_level(100, 101), None);
    }

}
