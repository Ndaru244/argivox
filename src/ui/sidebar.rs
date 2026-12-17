use gtk4::prelude::*;
use gtk4::{Label, Stack};

use super::pages::overview::Dashboard;
use super::pages::performance::PerformancePage;
use crate::core::models::Section;
use crate::i18n::tr;

pub(super) fn build(
    pages: &Stack,
    dashboard: &Dashboard,
    performance: &PerformancePage,
    heading: &Label,
    compact: &gtk4::ToggleButton,
    settings: &gtk4::ToggleButton,
) -> gtk4::Box {
    let sidebar = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    sidebar.add_css_class("sidebar");
    let links = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    let list = gtk4::ScrolledWindow::builder()
        .child(&links)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vexpand(true)
        .build();
    sidebar.append(&list);
    sidebar.append(settings);
    let mut first = None;
    let entries = [
        (tr("Overview"), "view-grid-symbolic", "overview"),
        (tr("Apps"), "view-app-grid-symbolic", "apps"),
        (tr("Processes"), "view-list-symbolic", "processes"),
    ];
    for (title, icon, target) in entries
        .into_iter()
        .chain(Section::ALL.map(|section| (section.title(), section.icon(), "performance")))
    {
        if title == "CPU" {
            links.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
        }
        let button = gtk4::ToggleButton::new();
        button.add_css_class("flat");
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        row.append(&gtk4::Image::from_icon_name(icon));
        row.append(&Label::new(Some(title)));
        button.set_child(Some(&row));
        button.update_property(&[gtk4::accessible::Property::Label(title)]);
        if let Some(group) = &first {
            button.set_group(Some(group));
        } else {
            first = Some(button.clone());
            button.set_active(true);
        }
        links.append(&button);
        let section = Section::ALL.into_iter().find(|s| s.title() == title);
        if let Some(section) = section {
            let link = button.downgrade();
            let mode = compact.downgrade();
            dashboard.card_button(section).connect_clicked(move |_| {
                if let (Some(link), Some(mode)) = (link.upgrade(), mode.upgrade()) {
                    mode.set_active(false);
                    link.set_active(true);
                    link.grab_focus();
                }
            });
        }
        let pages = pages.clone();
        let heading = heading.clone();
        let performance = performance.clone();
        let compact = compact.downgrade();
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            if let Some(section) = section {
                performance.select(section);
            }
            pages.set_visible_child_name(target);
            heading.set_text(title);
            if let Some(compact) = compact.upgrade() {
                compact.set_visible(target == "overview");
            }
        });
    }
    sidebar
}
