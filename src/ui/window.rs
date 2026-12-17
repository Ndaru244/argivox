use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, HeaderBar, Label, Stack, gdk, glib};

use super::pages::apps::{AppsPage, DesktopApps};
use super::pages::performance::PerformancePage;
use super::pages::processes::ProcessPage;
use super::settings::settings_menu;
use super::sidebar;
use crate::app::connect_metrics;
use crate::i18n::tr;

pub fn present(app: &Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }

    let summary = Label::builder()
        .label(tr("Collecting samples…"))
        .wrap(true)
        .margin_start(16)
        .margin_end(16)
        .margin_top(12)
        .build();
    summary.add_css_class("overview");
    let desktop = Rc::new(DesktopApps::load());
    let processes = ProcessPage::new(desktop.clone());
    let apps = AppsPage::new(desktop);
    processes.set_vexpand(true);
    let processes_content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    processes_content.append(&summary);
    processes_content.append(&processes);
    let performance = PerformancePage::new(&apps.dashboard().range);

    let dashboard = apps.dashboard();
    let pages = Stack::builder()
        .hhomogeneous(false)
        .vhomogeneous(false)
        .hexpand(true)
        .vexpand(true)
        .build();
    pages.add_named(&dashboard.page, Some("overview"));
    let apps_scroll = gtk4::ScrolledWindow::builder()
        .child(&apps)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .build();
    pages.add_named(&apps_scroll, Some("apps"));
    pages.add_named(&processes_content, Some("processes"));
    pages.add_named(&performance, Some("performance"));
    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    content.append(&pages);

    let overlay = gtk4::Overlay::new();
    overlay.set_child(Some(&content));
    let window = ApplicationWindow::builder()
        .application(app)
        .title("Argivox")
        .default_width(960)
        .default_height(660)
        .child(&overlay)
        .build();

    let header = HeaderBar::new();
    let heading = Label::new(Some(tr("Overview")));
    heading.add_css_class("heading");
    let title = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let bytes = glib::Bytes::from_static(include_bytes!(
        "../../assets/io.github.Ndaru244.Argivox.png"
    ));
    match gdk::Texture::from_bytes(&bytes) {
        Ok(texture) => {
            let icon = gtk4::Image::from_paintable(Some(&texture));
            icon.set_pixel_size(26);
            title.append(&icon);
            window.connect_realize(move |window| {
                if let Some(surface) = window.surface().and_downcast::<gdk::Toplevel>() {
                    surface.set_icon_list(std::slice::from_ref(&texture));
                }
            });
        }
        Err(error) => eprintln!("Could not load Argivox icon: {error}"),
    }
    title.append(&heading);
    header.set_title_widget(Some(&title));
    let compact = gtk4::ToggleButton::with_label(tr("Compact Mode"));
    header.pack_start(&compact);
    let (settings, interval, layout) = settings_menu(&processes, dashboard, &overlay);
    let sidebar = sidebar::build(
        &pages,
        dashboard,
        &performance,
        &heading,
        &compact,
        &settings,
    );
    content.prepend(&sidebar);
    settings
        .bind_property("active", &compact, "sensitive")
        .invert_boolean()
        .sync_create()
        .build();
    let weak = window.downgrade();
    let weak_page = apps.downgrade();
    for adjustment in [dashboard.page.hadjustment(), dashboard.page.vadjustment()] {
        let page = apps.downgrade();
        let layout = layout.downgrade();
        adjustment.connect_page_size_notify(move |_| {
            if let (Some(page), Some(layout)) = (page.upgrade(), layout.upgrade())
                && page.dashboard().compact()
            {
                page.dashboard().reflow(layout.is_active());
            }
        });
    }
    let previous_size = Cell::new((960, 660));
    compact.connect_toggled(move |button| {
        let (Some(window), Some(page)) = (weak.upgrade(), weak_page.upgrade()) else {
            return;
        };
        let dash = page.dashboard();
        let active = button.is_active();

        sidebar.set_visible(!active);

        button.set_label(if active {
            tr("Exit Compact")
        } else {
            tr("Compact Mode")
        });
        let vertical = active && layout.is_active();
        dash.set_compact(active, vertical);
        if active {
            previous_size.set((window.width(), window.height()));
            window.add_css_class("mini");
            let count = dash.enabled.iter().filter(|card| card.is_active()).count() as i32;
            if vertical {
                window.set_default_size(360, 62 + 64 * count);
            } else {
                window.set_default_size((212 * count + 18).max(400), 126);
            }
        } else {
            window.remove_css_class("mini");
            let (w, h) = previous_size.get();
            window.set_default_size(w, h);
        }
    });
    window.set_titlebar(Some(&header));
    connect_metrics(
        &window,
        &pages,
        &summary,
        &processes,
        &apps,
        &performance,
        (&interval, &compact),
    );
    window.present();
}
