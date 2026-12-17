use sysinfo::Gpus;

use super::{Hardware, devices, number};
use crate::utils::format::{memory_text, power, size, temperature};
use crate::core::models::Detail;
use crate::i18n::tr;

impl Hardware {
    pub(super) fn gpu(&mut self, detailed: bool) -> Vec<Detail> {
        if self.gpus.is_none() {
            self.gpus = Gpus::new().ok();
        }
        let Some(gpus) = &mut self.gpus else {
            return Vec::new();
        };
        gpus.refresh(true);
        gpus.iter()
            .map(|gpu| {
                let usage = gpu
                    .usage()
                    .filter(|usage| usage.is_finite())
                    .map(|load| f64::from(load.clamp(0.0, 100.0)) / 100.0);
                let vram = match gpu.used_memory().zip(gpu.total_memory()) {
                    Some(vram) => memory_text(Some(vram)),
                    None => gpu
                        .total_memory()
                        .map_or_else(|| tr("Unavailable").into(), size),
                };
                if !detailed {
                    return Detail {
                        summary: Some(format!("VRAM {vram}")),
                        title: String::new(),
                        rows: vec![],
                        series: vec![],
                        level: usage,
                    };
                }
                let sensors = devices(&format!("/sys/bus/pci/devices/{}/hwmon", gpu.pci()));
                let sensor = |attr| sensors.iter().find_map(|path| number(path, attr));
                Detail {
                    summary: Some(format!("VRAM {vram}")),
                    title: gpu
                        .model()
                        .unwrap_or_else(|| gpu.vendor().unwrap_or(tr("Graphics adapter")))
                        .into(),
                    rows: vec![
                        (tr("Temperature"), temperature(sensor("temp1_input"))),
                        (
                            tr("Power"),
                            power(sensor("power1_average").or_else(|| sensor("power1_input"))),
                        ),
                        (tr("PCI address"), gpu.pci().to_string()),
                        (tr("Dedicated memory"), vram),
                    ],
                    series: vec![(tr("Utilization").into(), usage)],
                    level: usage,
                }
            })
            .collect()
    }
}
