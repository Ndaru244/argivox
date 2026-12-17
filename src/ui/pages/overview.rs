use std::cell::Cell;
use std::time::Instant;

use gtk4::{self as gtk, Orientation::Vertical, prelude::*};

use crate::core::models::{CpuUsage, Details, Section, SystemSample};
use crate::i18n::tr;
use crate::ui::components::card::Card;
use crate::ui::components::tabs::tabs;
use crate::utils::format::{cpu_text, percent, size, speed};

impl Section {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Cpu => "utilities-system-monitor-symbolic",
            Self::Memory => "media-flash-symbolic",
            Self::Gpu => "video-display-symbolic",
            Self::Disk => "drive-harddisk-symbolic",
            Self::Internet => "network-wireless-symbolic",
            Self::Battery => "battery-good-symbolic",
        }
    }
}

fn columns(count: usize, compact: bool, vertical: bool, width: f64, height: f64) -> u32 {
    if vertical {
        1
    } else if compact && (height < 260.0 || width >= count as f64 * height) {
        count.max(1) as u32
    } else if count == 4 {
        2
    } else {
        count.clamp(1, 3) as u32
    }
}

pub struct Dashboard {
    pub page: gtk::ScrolledWindow,
    flow: gtk::FlowBox,
    pub top: gtk::Box,
    pub ranking: gtk::ToggleButton,
    pub range: gtk::ToggleButton,
    pub range_tabs: gtk::Box,
    pub enabled: [gtk::CheckButton; 6],
    compact: Cell<bool>,
    pub status: gtk::Label,
    cards: [Card; 6],
}

impl Dashboard {
    pub fn new() -> Self {
        let body = gtk::Box::new(Vertical, 14);
        body.add_css_class("dashboard");
        let status = gtk::Label::new(Some(tr("Collecting samples…")));
        body.append(&status);
        let (range_tabs, range) = tabs([tr("60 seconds"), tr("5 minutes")], tr("Graph range"));
        let flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(1)
            .max_children_per_line(3)
            .row_spacing(10)
            .column_spacing(10)
            .build();
        body.append(&flow);
        let cards = Section::ALL.map(|section| {
            let card = Card::new(section, &range);
            flow.insert(&card.button, -1);
            card
        });
        let enabled = Section::ALL.map(|section| {
            let button = gtk::CheckButton::with_label(section.title());
            button.set_active(true);
            button
                .bind_property(
                    "active",
                    &flow.child_at_index(section as i32).unwrap(),
                    "visible",
                )
                .sync_create()
                .build();
            button
        });
        let top = gtk::Box::new(Vertical, 8);
        top.add_css_class("hardware-card");
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let label = gtk::Label::builder()
            .label(tr("Top apps"))
            .hexpand(true)
            .xalign(0.0)
            .build();
        label.add_css_class("heading");
        heading.append(&label);
        let (ranking_tabs, ranking) = tabs(["CPU", tr("Memory")], tr("Rank apps by"));
        heading.append(&ranking_tabs);
        top.append(&heading);
        body.append(&top);
        let page = gtk::ScrolledWindow::builder()
            .child(&body)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        Self {
            page,
            flow,
            top,
            ranking,
            range,
            range_tabs,
            enabled,
            compact: Cell::new(false),
            status,
            cards,
        }
    }
    pub fn card_button(&self, section: Section) -> &gtk::Button {
        &self.cards[section as usize].button
    }
    pub fn compact(&self) -> bool {
        self.compact.get()
    }
    pub fn reflow(&self, vertical: bool) {
        let count = self.enabled.iter().filter(|card| card.is_active()).count();
        let limit = columns(
            count,
            self.compact(),
            vertical,
            self.page.hadjustment().page_size(),
            self.page.vadjustment().page_size(),
        );
        if self.flow.max_children_per_line() != limit {
            self.flow.set_max_children_per_line(limit);
        }
        for card in &self.cards {
            card.spark.area.set_content_height(if self.compact() {
                24
            } else if count <= 2 {
                104
            } else if count == 3 {
                72
            } else {
                42
            });
        }
    }

    pub fn set_compact(&self, active: bool, vertical: bool) {
        self.compact.set(active);
        self.top.set_visible(!active);
        self.reflow(vertical);
        let gap = if active { 5 } else { 10 };
        self.flow.set_row_spacing(gap);
        self.flow.set_column_spacing(gap);
        for (card, section) in self.cards.iter().zip(Section::ALL) {
            card.set_compact(section, active);
        }
    }
    pub fn pause(&self) {
        for card in &self.cards {
            card.spark.gap();
        }
    }
    pub fn update(&self, now: Instant, sample: SystemSample, details: &[Details]) {
        self.status.set_visible(false);
        for (index, section) in Section::ALL.into_iter().enumerate() {
            if !self.enabled[index].is_active() {
                continue;
            }
            let card = &self.cards[index];
            let groups = details
                .iter()
                .find(|d| d.section == section)
                .map_or(&[][..], |d| d.groups.as_slice());
            let first = groups.first();
            let (value, note, level) = match section {
                Section::Cpu => (
                    if matches!(sample.cpu, CpuUsage::Collecting) {
                        "—".into()
                    } else {
                        cpu_text(sample.cpu)
                    },
                    tr("Total utilization").into(),
                    match sample.cpu {
                        CpuUsage::Percent(p) => Some(p as f64 / 100.0),
                        _ => None,
                    },
                ),
                Section::Memory => sample
                    .memory
                    .map(|(used, total)| {
                        (
                            size(used),
                            localized_format!("of {}", "dari {}", size(total)),
                            Some(used as f64 / total as f64),
                        )
                    })
                    .unwrap_or_default(),
                Section::Internet if first.is_some() => {
                    let sum = |i: usize| {
                        groups
                            .iter()
                            .filter_map(|g| g.series.get(i)?.1)
                            .reduce(|a, b| a + b)
                    };
                    let (rx, tx) = (sum(0), sum(1));
                    (
                        rx.map_or("—".into(), |v| format!("↓ {}", speed(Some(v)))),
                        format!("↑ {}", speed(tx)),
                        rx.zip(tx).map(|(a, b)| a + b),
                    )
                }
                _ => {
                    let group = if section == Section::Gpu {
                        groups
                            .iter()
                            .max_by(|a, b| a.level.partial_cmp(&b.level).unwrap())
                    } else {
                        groups.iter().find(|g| g.summary.is_some())
                    };
                    group
                        .map(|g| {
                            let note = g.summary.clone().unwrap_or_default();
                            (
                                g.level.map_or(tr("Unavailable").into(), |v| {
                                    percent(v * 100.0)
                                }),
                                note,
                                g.level,
                            )
                        })
                        .unwrap_or_default()
                }
            };
            let value = if value.is_empty() {
                tr("Unavailable")
            } else {
                &value
            };
            if card.value.text() != value {
                card.value.set_text(value);
            }
            if card.note.text() != note {
                card.note.set_text(&note);
                card.note.set_tooltip_text(Some(&note));
            }
            card.level.set_value(level.unwrap_or_default());
            card.spark.push(now, level);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn balances_visible_cards() {
        let normal = [1, 2, 3, 4, 5, 6].map(|count| columns(count, false, false, 1772.0, 1000.0));
        assert_eq!(normal, [1, 2, 3, 2, 3, 3]);
        assert_eq!(columns(6, true, false, 1920.0, 1000.0), 3);
        assert_eq!(columns(6, true, false, 1290.0, 80.0), 6);
        assert_eq!(columns(4, true, false, 1280.0, 720.0), 2);
        assert_eq!(columns(5, true, false, 1100.0, 84.0), 5);
        assert_eq!(columns(2, true, true, 360.0, 150.0), 1);
    }
}
