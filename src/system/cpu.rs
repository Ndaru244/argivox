use sysinfo::System;

use super::{Hardware, devices, number, text};
use crate::core::models::Detail;
use crate::i18n::tr;
use crate::utils::format::temperature;

impl Hardware {
    pub(super) fn cpu(&mut self, system: &System, ready: bool) -> Vec<Detail> {
        let Some(first) = system.cpus().first() else {
            return Vec::new();
        };
        self.physical_cores = self
            .physical_cores
            .or_else(|| System::physical_core_count().ok());
        let mut frequencies = system
            .cpus()
            .iter()
            .map(|cpu| cpu.frequency())
            .filter(|mhz| *mhz > 0)
            .peekable();
        let clock = if frequencies.peek().is_some() {
            let (total, count) =
                frequencies.fold((0_u64, 0_u64), |(sum, n), value| (sum + value, n + 1));
            format!("{:.2} GHz", total as f64 / count as f64 / 1000.0)
        } else {
            tr("Unavailable").into()
        };
        let model = first.brand().trim();
        let ready = ready && self.core_baseline;
        self.core_baseline = true;
        let series = system
            .cpus()
            .iter()
            .enumerate()
            .map(|(index, cpu)| {
                let usage = cpu.usage();
                (
                    format!("CPU {index}"),
                    (ready && usage.is_finite()).then_some(f64::from(usage) / 100.0),
                )
            })
            .collect();
        vec![Detail {
            summary: None,
            title: if model.is_empty() {
                tr("Processor").into()
            } else {
                model.into()
            },
            rows: vec![
                (
                    tr("Physical cores"),
                    self.physical_cores
                        .map_or_else(|| tr("Unavailable").into(), |cores| cores.to_string()),
                ),
                (tr("Logical CPUs"), system.cpus().len().to_string()),
                (tr("Average frequency"), clock),
                (tr("Temperature"), cpu_temperature()),
            ],
            series,
            level: None,
        }]
    }
}

fn cpu_temperature() -> String {
    temperature(devices("/sys/class/hwmon").iter().find_map(|path| {
        matches!(
            text(path, "name")?.as_str(),
            "k10temp" | "coretemp" | "zenpower"
        )
        .then(|| number(path, "temp1_input"))
        .flatten()
    }))
}
