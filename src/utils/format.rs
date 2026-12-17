use crate::core::models::CpuUsage;
use crate::i18n::tr;

pub const GIB: f64 = (1_u64 << 30) as f64;

pub fn percent(value: f64) -> String {
    format!("{value:.1}%")
}

pub fn cpu_text(cpu: CpuUsage) -> String {
    match cpu {
        CpuUsage::Collecting => tr("Collecting samples…").to_owned(),
        CpuUsage::Unavailable => tr("Unavailable").to_owned(),
        CpuUsage::Percent(usage) => percent(usage.into()),
    }
}

pub fn memory_text(memory: Option<(u64, u64)>) -> String {
    match memory {
        Some((used, total)) => format!("{:.1} / {:.1} GiB", used as f64 / GIB, total as f64 / GIB),
        None => tr("Unavailable").to_owned(),
    }
}

pub fn temperature(value: Option<u64>) -> String {
    value.map_or_else(
        || tr("Unavailable").into(),
        |v| format!("{:.1} °C", v as f64 / 1000.0),
    )
}

pub fn power(value: Option<u64>) -> String {
    value.map_or_else(
        || tr("Unavailable").into(),
        |v| format!("{:.1} W", v as f64 / 1_000_000.0),
    )
}

pub(crate) fn speed(bytes: Option<f64>) -> String {
    bytes.map_or_else(
        || tr("Collecting samples…").into(),
        |bytes| format!("{}/s", size(bytes as u64)),
    )
}

pub(crate) fn size(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", units[unit])
    }
}
