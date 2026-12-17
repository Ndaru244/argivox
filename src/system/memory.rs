use sysinfo::System;

use super::{devices, text};
use crate::core::models::Detail;
use crate::i18n::tr;
use crate::utils::format::{memory_text, size};

pub(super) fn sample(system: &System) -> Vec<Detail> {
    if system.total_memory() == 0 {
        return Vec::new();
    }
    vec![Detail {
        title: tr("Memory breakdown").into(),
        summary: None,
        rows: vec![
            (tr("Installed"), size(system.total_memory())),
            (tr("Available"), size(system.available_memory())),
            (tr("Free"), size(system.free_memory())),
            (
                tr("Swap used"),
                if system.total_swap() == 0 {
                    tr("Disabled").into()
                } else {
                    memory_text(Some((system.used_swap(), system.total_swap())))
                },
            ),
            (tr("zRAM stored / physical"), zram()),
        ],
        series: vec![],
        level: None,
    }]
}

fn zram() -> String {
    let mut stored = 0;
    let mut physical = 0;
    for path in devices("/sys/block") {
        if !path
            .file_name()
            .is_some_and(|n| n.as_encoded_bytes().starts_with(b"zram"))
        {
            continue;
        }
        if let Some(stat) = text(&path, "mm_stat") {
            let mut fields = stat.split_whitespace();
            if let (Some(a), Some(b)) = (
                fields.next().and_then(|n| n.parse::<u64>().ok()),
                fields.nth(1).and_then(|n| n.parse::<u64>().ok()),
            ) {
                stored += a;
                physical += b;
            }
        }
    }
    if physical == 0 && stored == 0 {
        tr("Inactive or unavailable").into()
    } else {
        format!("{} / {}", size(stored), size(physical))
    }
}
