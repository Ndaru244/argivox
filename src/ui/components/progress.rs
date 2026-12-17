use gtk4::{self as gtk, prelude::*};

use crate::core::models::Section;

pub fn level_bar(section: Section) -> gtk::LevelBar {
    let bar = gtk::LevelBar::for_interval(0.0, 1.0);
    bar.add_css_class(section.key());
    bar
}
