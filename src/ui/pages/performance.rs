use crate::i18n::tr;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{cairo, glib, pango};
use gtk4 as gtk;

use crate::core::history::{Metric, PlotData, SystemHistory, TimeRange, first_point, plot_points};
use crate::core::models::{CpuUsage, Detail, Details, Section};
use crate::ui::components::chart::{Spark, draw_series};
use crate::ui::components::progress::level_bar;
use crate::ui::components::tabs::tabs;
use crate::utils::format::{GIB, cpu_text, memory_text, percent, speed};

impl TimeRange {
    fn label(self) -> &'static str {
        match self {
            Self::Minute => tr("60 sec"),
            Self::FiveMinutes => tr("5 min"),
        }
    }
}

#[derive(Clone, Copy)]
enum Sampling {
    Starting,
    Active,
    Paused,
    Unavailable,
}

struct Chart {
    plot: gtk::DrawingArea,
    value: gtk::Label,
    start_time: gtk::Label,
    top: gtk::Label,
    middle: gtk::Label,
}

struct State {
    data: Rc<RefCell<PlotData>>,
    sampling: Cell<Sampling>,
    status: gtk::Label,
    cpu: Chart,
    memory: Chart,
    sections: gtk::Stack,
    toolbar: gtk::Box,
    ranges: gtk::Box,
    details: [(Section, DetailPanel); 6],
}

struct DetailPanel {
    content: gtk::Box,
    empty: gtk::Label,
    range: gtk::ToggleButton,
    cards: gtk::FlowBox,
    groups: RefCell<Vec<DetailGroup>>,
}

struct DetailGroup {
    widget: gtk::Box,
    title: gtk::Label,
    level: Option<gtk::LevelBar>,
    graphs: Vec<(Spark, gtk::Label)>,
    values: Vec<(&'static str, gtk::Label)>,
}

impl DetailPanel {
    fn new(range: &gtk::ToggleButton) -> Self {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let empty = gtk::Label::builder()
            .label(tr("Collecting samples…"))
            .wrap(true)
            .xalign(0.0)
            .build();
        empty.add_css_class("dim-label");
        let cards = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .min_children_per_line(1)
            .max_children_per_line(2)
            .homogeneous(true)
            .column_spacing(12)
            .row_spacing(12)
            .build();
        cards.add_css_class("devices");
        content.append(&empty);
        content.append(&cards);
        Self {
            content,
            empty,
            range: range.clone(),
            cards,
            groups: RefCell::new(Vec::new()),
        }
    }

    fn update(&self, details: &Details, now: std::time::Instant) {
        let mut groups = self.groups.borrow_mut();
        self.empty.set_text(details.section.empty());
        self.empty.set_visible(details.groups.is_empty());
        if groups.len() != details.groups.len()
            || groups.iter().zip(&details.groups).any(|(group, detail)| {
                group.graphs.len() != detail.series.len()
                    || group.title.text() != detail.title
                    || !group
                        .values
                        .iter()
                        .map(|(key, _)| *key)
                        .eq(detail.rows.iter().map(|(key, _)| *key))
            })
        {
            groups.clear();
            while let Some(child) = self.cards.first_child() {
                self.cards.remove(&child);
            }
            let columns = match details.section {
                Section::Disk => 3,
                Section::Gpu | Section::Internet => 2,
                _ => 1,
            };
            self.cards
                .set_max_children_per_line(columns.min(details.groups.len().max(1) as u32));
            let titles = gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical);
            for detail in &details.groups {
                let group = DetailGroup::new(detail, details.section, &self.range);
                titles.add_widget(&group.title);
                self.cards.insert(&group.widget, -1);
                groups.push(group);
            }
        }
        for (group, detail) in groups.iter().zip(&details.groups) {
            group.update(detail);
            for ((spark, label), (name, value)) in group.graphs.iter().zip(&detail.series) {
                spark.push(now, *value);
                let reading = if details.section == Section::Internet {
                    speed(*value)
                } else if matches!(details.section, Section::Gpu | Section::Battery)
                    && value.is_none()
                {
                    tr("Unavailable").into()
                } else {
                    value.map_or_else(|| "—".into(), |v| percent(v * 100.0))
                };
                label.set_text(&format!("{name}   {reading}"));
            }
        }
    }
}

impl DetailGroup {
    fn new(detail: &Detail, section: Section, range: &gtk::ToggleButton) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 9);
        widget.add_css_class("hardware-card");
        let title = gtk::Label::builder()
            .accessible_role(gtk::AccessibleRole::Heading)
            .wrap(true)
            .xalign(0.0)
            .build();
        title.set_wrap_mode(pango::WrapMode::WordChar);
        title.set_max_width_chars(27);
        title.add_css_class("heading");
        widget.append(&title);
        let level = matches!(section, Section::Battery | Section::Disk).then(|| {
            let bar = level_bar(section);
            widget.append(&bar);
            bar
        });
        let grid = gtk::Grid::builder()
            .row_spacing(7)
            .column_spacing(14)
            .build();
        let values = detail
            .rows
            .iter()
            .enumerate()
            .map(|(position, (name, _))| {
                let key = gtk::Label::new(Some(name));
                key.set_xalign(0.0);
                key.add_css_class("dim-label");
                let value = gtk::Label::builder()
                    .xalign(0.0)
                    .wrap(true)
                    .wrap_mode(pango::WrapMode::WordChar)
                    .hexpand(true)
                    .max_width_chars(20)
                    .selectable(true)
                    .build();
                grid.attach(&key, 0, position as i32, 1, 1);
                grid.attach(&value, 1, position as i32, 1, 1);
                (*name, value)
            })
            .collect();
        let flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(1)
            .max_children_per_line(if section == Section::Cpu { 6 } else { 1 })
            .column_spacing(10)
            .row_spacing(8)
            .build();
        let graphs = detail
            .series
            .iter()
            .map(|(name, _)| {
                let panel = gtk::Box::new(gtk::Orientation::Vertical, 4);
                let label = gtk::Label::new(None);
                let spark = Spark::new(section, range, name);
                if section == Section::Cpu {
                    spark.area.set_content_height(32);
                } else if section == Section::Internet {
                    spark.area.set_content_height(64);
                }
                panel.append(&label);
                if matches!(section, Section::Gpu | Section::Battery) {
                    label.add_css_class("heading");
                    label.set_xalign(0.0);
                    spark
                        .area
                        .set_content_height(if section == Section::Battery {
                            120
                        } else {
                            156
                        });
                    let scale = gtk::CenterBox::builder()
                        .orientation(gtk::Orientation::Vertical)
                        .build();
                    scale.add_css_class("dim-label");
                    scale.set_start_widget(Some(&gtk::Label::new(Some("100%"))));
                    scale.set_center_widget(Some(&gtk::Label::new(Some("50%"))));
                    scale.set_end_widget(Some(&gtk::Label::new(Some("0%"))));
                    let plot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    plot.append(&scale);
                    plot.append(&spark.area);
                    panel.append(&plot);
                    let time = gtk::CenterBox::new();
                    time.add_css_class("dim-label");
                    let start = gtk::Label::new(None);
                    range
                        .bind_property("active", &start, "label")
                        .transform_to(|_, long: bool| {
                            Some(if !long {
                                tr("−60 sec")
                            } else {
                                tr("−5 min")
                            })
                        })
                        .sync_create()
                        .build();
                    time.set_start_widget(Some(&start));
                    time.set_end_widget(Some(&gtk::Label::new(Some(tr("Now")))));
                    panel.append(&time);
                } else {
                    panel.append(&spark.area);
                }
                flow.insert(&panel, -1);
                (spark, label)
            })
            .collect();
        widget.append(&grid);
        if section == Section::Gpu {
            widget.insert_child_after(&flow, Some(&title));
        } else if !detail.series.is_empty() {
            widget.append(&flow);
        }
        Self {
            widget,
            graphs,
            title,
            level,
            values,
        }
    }

    fn update(&self, detail: &Detail) {
        if self.title.text() != detail.title {
            self.title.set_text(&detail.title);
        }
        if let Some(bar) = &self.level {
            bar.set_visible(detail.level.is_some());
            if let Some(level) = detail.level {
                bar.set_value(level.clamp(0.0, 1.0));
            }
        }
        for ((_, label), (_, value)) in self.values.iter().zip(&detail.rows) {
            if label.text() != *value {
                label.set_text(value);
            }
        }
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PerformancePage {
        pub(super) state: OnceCell<State>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PerformancePage {
        const NAME: &'static str = "ArgivoxPerformancePage";
        type Type = super::PerformancePage;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for PerformancePage {}
    impl WidgetImpl for PerformancePage {}
    impl BoxImpl for PerformancePage {}
}

glib::wrapper! {
    pub struct PerformancePage(ObjectSubclass<imp::PerformancePage>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl PerformancePage {
    pub fn new(range: &gtk::ToggleButton) -> Self {
        let page: Self = glib::Object::builder()
            .property("orientation", gtk::Orientation::Horizontal)
            .build();
        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_start(16)
            .margin_end(16)
            .margin_top(12)
            .margin_bottom(12)
            .build();
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let (ranges, selector) = tabs([tr("60 seconds"), tr("5 minutes")], tr("Time range"));
        for (source, target) in [(range, &selector), (&selector, range)] {
            let target = target.downgrade();
            source.connect_toggled(move |source| {
                if let Some(target) = target.upgrade() {
                    if source.is_active() {
                        target.set_active(true);
                    } else if let Some(first) =
                        target.prev_sibling().and_downcast::<gtk::ToggleButton>()
                    {
                        first.set_active(true);
                    }
                }
            });
        }
        let status = gtk::Label::builder()
            .accessible_role(gtk::AccessibleRole::Status)
            .label(tr("Collecting samples…"))
            .wrap(true)
            .xalign(0.0)
            .build();
        toolbar.append(&ranges);
        toolbar.append(&status);
        body.append(&toolbar);

        let data = Rc::new(RefCell::new(PlotData::default()));
        let axes = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        let sections = gtk::Stack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .vexpand(true)
            .build();
        let cpu_content = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let memory_content = gtk::Box::new(gtk::Orientation::Vertical, 16);
        let cpu = Chart::append_to(&cpu_content, &axes, Metric::Cpu, data.clone());
        let memory = Chart::append_to(&memory_content, &axes, Metric::Memory, data.clone());
        let details = Section::ALL.map(|section| {
            let panel = DetailPanel::new(range);
            let content = match section {
                Section::Cpu => {
                    cpu_content.append(&panel.content);
                    &cpu_content
                }
                Section::Memory => {
                    memory_content.append(&panel.content);
                    &memory_content
                }
                _ => &panel.content,
            };
            let scroll = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(content)
                .build();
            sections.add_titled(&scroll, Some(section.key()), section.title());
            (section, panel)
        });
        body.set_hexpand(true);
        body.append(&sections);
        page.append(&body);
        page.imp().state.get_or_init(|| State {
            data,
            sampling: Cell::new(Sampling::Starting),
            status,
            cpu,
            memory,
            sections,
            toolbar,
            ranges,
            details,
        });

        let weak = page.downgrade();
        selector.connect_toggled(move |selector| {
            if let Some(page) = weak.upgrade() {
                page.state().data.borrow_mut().range = if !selector.is_active() {
                    TimeRange::Minute
                } else {
                    TimeRange::FiveMinutes
                };
                page.refresh();
            }
        });
        let weak = page.downgrade();
        page.state()
            .sections
            .connect_visible_child_name_notify(move |_| {
                if let Some(page) = weak.upgrade() {
                    page.refresh();
                }
            });
        page.connect_map(Self::refresh);
        page
    }

    fn state(&self) -> &State {
        self.imp().state.get().unwrap()
    }

    pub fn select(&self, section: Section) {
        self.state().sections.set_visible_child_name(section.key());
    }

    pub fn section(&self) -> Section {
        let name = self.state().sections.visible_child_name();
        Section::ALL
            .into_iter()
            .find(|section| name.as_deref() == Some(section.key()))
            .unwrap_or(Section::Cpu)
    }

    pub fn connect_section_changed(&self, change: impl Fn() + 'static) {
        self.state()
            .sections
            .connect_visible_child_name_notify(move |_| change());
    }

    pub fn apply(&self, history: SystemHistory, details: Option<Details>) {
        self.state().data.borrow_mut().history = history;
        self.state().sampling.set(Sampling::Active);
        if self.is_mapped() {
            if let Some(details) = details
                && let Some((_, panel)) = self
                    .state()
                    .details
                    .iter()
                    .find(|(section, _)| *section == details.section)
                && let Some(&(time, _)) = self.state().data.borrow().history.back()
            {
                panel.update(&details, time);
            }
            self.refresh();
        }
    }

    pub fn set_paused(&self, paused: bool) {
        if paused {
            for (_, panel) in &self.state().details {
                for group in panel.groups.borrow().iter() {
                    for (spark, _) in &group.graphs {
                        spark.gap();
                    }
                }
            }
        }
        let sampling = if paused {
            Sampling::Paused
        } else {
            Sampling::Starting
        };
        self.state().sampling.set(sampling);
        if self.is_mapped() {
            self.refresh();
        }
    }

    pub fn unavailable(&self) {
        self.state().sampling.set(Sampling::Unavailable);
        if self.is_mapped() {
            self.refresh();
        }
    }

    fn refresh(&self) {
        let state = self.state();
        let (range, memory_top, latest) = {
            let mut data = state.data.borrow_mut();
            let start = first_point(&data.history, data.range);
            data.memory_top = data
                .history
                .iter()
                .skip(start)
                .filter_map(|(_, sample)| sample.as_ref()?.memory)
                .map(|(used, total)| used.max(total))
                .max()
                .unwrap_or(0);
            (
                data.range,
                data.memory_top,
                data.history.back().and_then(|(_, sample)| *sample),
            )
        };

        let sampling = state.sampling.get();
        let (status, sample) = match sampling {
            Sampling::Starting => (tr("Collecting samples…"), None),
            Sampling::Active
                if latest.is_none_or(|sample| matches!(sample.cpu, CpuUsage::Collecting)) =>
            {
                (tr("Collecting samples…"), latest)
            }
            Sampling::Active => ("", latest),
            Sampling::Paused => (tr("Updates paused"), latest),
            Sampling::Unavailable => (tr("Could not read system information"), None),
        };
        if state.status.text() != status {
            state.status.set_text(status);
        }
        let show_range = matches!(
            self.section(),
            Section::Cpu | Section::Memory | Section::Gpu | Section::Internet | Section::Battery
        );
        state.ranges.set_visible(show_range);
        state.toolbar.set_visible(show_range || !status.is_empty());
        if let Some(sample) = sample {
            if matches!(sample.cpu, CpuUsage::Collecting) {
                state.cpu.value.set_text("—");
            } else {
                state.cpu.value.set_text(&cpu_text(sample.cpu));
            }
            state.memory.value.set_text(&memory_text(sample.memory));
        } else {
            let value = if matches!(sampling, Sampling::Unavailable) {
                tr("Unavailable")
            } else {
                "—"
            };
            state.cpu.value.set_text(value);
            state.memory.value.set_text(value);
        }

        if memory_top > 0 {
            let gib = memory_top as f64 / GIB;
            state.memory.top.set_text(&format!("{gib:.1} GiB"));
            state
                .memory
                .middle
                .set_text(&format!("{:.1} GiB", gib / 2.0));
        } else {
            state.memory.top.set_text("—");
            state.memory.middle.set_text("—");
        }
        let start_time = format!("−{}", range.label());
        for chart in [&state.cpu, &state.memory] {
            chart.start_time.set_text(&start_time);
            if chart.plot.is_mapped() {
                chart.plot.queue_draw();
            }
        }
    }
}

impl Chart {
    fn append_to(
        body: &gtk::Box,
        axes: &gtk::SizeGroup,
        metric: Metric,
        data: Rc<RefCell<PlotData>>,
    ) -> Self {
        let (title, accessible_name, top_label, middle_label, bottom_label) = match metric {
            Metric::Cpu => (
                tr("Total CPU"),
                tr("Total CPU history"),
                "100%",
                "50%",
                "0%",
            ),
            Metric::Memory => (
                tr("Memory Used"),
                tr("Memory usage history"),
                "—",
                "—",
                "0 GiB",
            ),
        };
        let title = gtk::Label::builder()
            .accessible_role(gtk::AccessibleRole::Heading)
            .label(title)
            .xalign(0.0)
            .hexpand(true)
            .build();
        title.add_css_class("heading");
        let value = gtk::Label::new(Some("—"));
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        header.append(&title);
        header.append(&value);

        let plot = gtk::DrawingArea::builder()
            .accessible_role(gtk::AccessibleRole::Img)
            .content_width(100)
            .content_height(92)
            .hexpand(true)
            .vexpand(true)
            .build();
        plot.add_css_class("monitor-chart");
        plot.add_css_class(match metric {
            Metric::Cpu => Section::Cpu.key(),
            Metric::Memory => Section::Memory.key(),
        });
        plot.update_property(&[gtk::accessible::Property::Label(accessible_name)]);
        plot.set_draw_func(move |area, context, width, height| {
            if let Err(error) = draw_chart(area, context, width, height, &data.borrow(), metric) {
                eprintln!("Could not draw performance chart: {error}");
            }
        });

        let axis = gtk::CenterBox::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        let top = gtk::Label::new(Some(top_label));
        let middle = gtk::Label::new(Some(middle_label));
        let bottom = gtk::Label::new(Some(bottom_label));
        for label in [&top, &middle, &bottom] {
            label.set_xalign(1.0);
        }
        axis.set_start_widget(Some(&top));
        axis.set_center_widget(Some(&middle));
        axis.set_end_widget(Some(&bottom));
        axes.add_widget(&axis);
        let time = gtk::CenterBox::new();
        let start_time = gtk::Label::new(Some(tr("−60 sec")));
        time.set_start_widget(Some(&start_time));
        time.set_end_widget(Some(&gtk::Label::new(Some(tr("Now")))));

        let grid = gtk::Grid::builder().column_spacing(8).build();
        grid.attach(&axis, 0, 0, 1, 1);
        grid.attach(&plot, 1, 0, 1, 1);
        grid.attach(&time, 1, 1, 1, 1);
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 4);
        panel.append(&header);
        panel.append(&grid);
        body.append(&panel);
        Self {
            plot,
            value,
            start_time,
            top,
            middle,
        }
    }
}

fn draw_chart(
    area: &gtk::DrawingArea,
    context: &cairo::Context,
    width: i32,
    height: i32,
    data: &PlotData,
    metric: Metric,
) -> Result<(), cairo::Error> {
    let font = area.pango_context().metrics(None, None);
    let top = f64::from(font.ascent() + font.descent()) / f64::from(pango::SCALE) / 2.0;
    let left = 2.0;
    let width = f64::from(width) - left * 2.0;
    let height = f64::from(height) - top * 2.0;
    if width <= 0.0 || height <= 0.0 {
        return Ok(());
    }

    context.translate(left, top);
    draw_series(
        context,
        area.color(),
        width,
        height,
        plot_points(data, metric),
    )
}
