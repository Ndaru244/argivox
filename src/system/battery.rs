use super::{devices, number, text};
use crate::utils::format::power;
use crate::core::models::Detail;
use crate::i18n::tr;

pub(super) fn batteries(detailed: bool) -> Vec<Detail> {
    devices("/sys/class/power_supply")
        .into_iter()
        .filter_map(|path| {
            if text(&path, "type").as_deref() != Some("Battery")
                || number(&path, "present") == Some(0)
            {
                return None;
            }
            let charge = number(&path, "capacity").filter(|charge| *charge <= 100);
            let status = text(&path, "status").unwrap_or_else(|| "Unknown".into());
            if !detailed {
                return Some(Detail {
                    summary: Some(tr(&status).to_owned()),
                    title: String::new(),
                    rows: vec![],
                    series: vec![],
                    level: charge.map(|value| value as f64 / 100.0),
                });
            }
            let model = text(&path, "model_name").filter(|model| !model.is_empty());
            let name = path.file_name()?.to_string_lossy();
            let health = number(&path, "energy_full")
                .zip(number(&path, "energy_full_design"))
                .or_else(|| number(&path, "charge_full").zip(number(&path, "charge_full_design")))
                .filter(|(_, design)| *design > 0);
            let mut rows = vec![("Status", tr(&status).to_owned())];
            if let Some((full, design)) = health {
                rows.push((
                    tr("Full capacity vs. design"),
                    format!("{:.1}%", full as f64 * 100.0 / design as f64),
                ));
            } else {
                rows.push((tr("Full capacity vs. design"), tr("Unavailable").into()));
            }
            let watts = number(&path, "power_now").or_else(|| {
                Some(
                    number(&path, "current_now")?.checked_mul(number(&path, "voltage_now")?)?
                        / 1_000_000,
                )
            });
            rows.push((tr("Power"), power(watts)));
            let estimate = number(&path, "energy_now")
                .zip(watts)
                .map(|(now, rate)| (now, rate, "energy_full"))
                .or_else(|| {
                    number(&path, "charge_now")
                        .zip(number(&path, "current_now"))
                        .map(|(now, rate)| (now, rate, "charge_full"))
                })
                .and_then(|(now, rate, full)| {
                    let remaining = match status.as_str() {
                        "Charging" => number(&path, full)?.checked_sub(now)?,
                        "Discharging" => now,
                        _ => return None,
                    };
                    let minutes = remaining.checked_mul(60)?.checked_div(rate)?;
                    Some(localized_format!(
                        "{} h {} min",
                        "{} jam {} mnt",
                        minutes / 60,
                        minutes % 60
                    ))
                });
            rows.push((
                tr("Estimated time left"),
                estimate.unwrap_or_else(|| tr("Unavailable").into()),
            ));
            if let Some(cycles) = number(&path, "cycle_count") {
                rows.push((tr("Charge cycles"), cycles.to_string()));
            }
            Some(Detail {
                summary: Some(tr(&status).to_owned()),
                title: model.map_or_else(
                    || format!("{} ({name})", tr("Battery")),
                    |model| format!("{model} ({name})"),
                ),
                rows,
                series: vec![(tr("Charge").into(), charge.map(|c| c as f64 / 100.0))],
                level: charge.map(|charge| charge as f64 / 100.0),
            })
        })
        .collect()
}
