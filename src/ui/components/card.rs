use gtk4::{self as gtk, Orientation::Vertical, prelude::*};

use super::chart::Spark;
use super::progress::level_bar;
use crate::core::models::Section;

pub struct Card {
    pub button: gtk::Button,
    title: gtk::Box,
    panel: gtk::Box,
    pub value: gtk::Label,
    pub note: gtk::Label,
    pub spark: Spark,
    pub level: gtk::LevelBar,
}

impl Card {
    pub fn new(section: Section, range: &gtk::ToggleButton) -> Self {
        let panel = gtk::Box::new(Vertical, 7);
        let button = gtk::Button::builder().child(&panel).build();
        button.add_css_class("flat");
        button.add_css_class("hardware-card");
        button.set_cursor_from_name(Some("pointer"));
        button.update_property(&[gtk::accessible::Property::Label(&localized_format!(
            "Open {} details",
            "Buka detail {}",
            section.title()
        ))]);
        let title = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        title.append(&gtk::Image::from_icon_name(section.icon()));
        let label = gtk::Label::new(Some(section.title()));
        label.add_css_class("heading");
        label.set_hexpand(true);
        label.set_xalign(0.0);
        title.append(&label);
        panel.append(&title);
        let value = gtk::Label::builder().xalign(0.0).label("—").build();
        value.add_css_class("reading");
        panel.append(&value);
        let spark = Spark::new(section, range, section.title());
        spark.area.set_vexpand(true);
        panel.append(&spark.area);
        let level = level_bar(section);
        level.set_visible(matches!(
            section,
            Section::Disk | Section::Memory | Section::Battery
        ));
        panel.append(&level);
        let note = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .margin_top(if level.is_visible() { 0 } else { 15 })
            .valign(gtk::Align::End)
            .width_chars(15)
            .max_width_chars(17)
            .build();
        note.add_css_class("dim-label");
        panel.append(&note);
        Card {
            button,
            title,
            panel,
            value,
            note,
            spark,
            level,
        }
    }

    pub fn set_compact(&self, section: Section, active: bool) {
        self.panel.set_spacing(if active { 3 } else { 7 });
        self.note.set_visible(!active);
        self.level.set_visible(
            !active && matches!(section, Section::Disk | Section::Memory | Section::Battery),
        );
        if active {
            self.panel.remove(&self.value);
            self.title.append(&self.value);
        } else {
            self.title.remove(&self.value);
            self.panel
                .insert_child_after(&self.value, Some(&self.title));
        }
    }
}
