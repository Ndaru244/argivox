use gtk4::prelude::*;
use gtk4::{Align, ApplicationWindow, Label, gdk, glib};

use super::components::tabs::tabs;
use super::pages::overview::Dashboard;
use super::pages::processes::ProcessPage;
use crate::app::APP_VERSION;
use crate::i18n::tr;

pub(super) fn settings_menu(
    processes: &ProcessPage,
    dashboard: &Dashboard,
    overlay: &gtk4::Overlay,
) -> (gtk4::ToggleButton, gtk4::DropDown, gtk4::ToggleButton) {
    let content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(16)
        .width_request(300)
        .build();
    let title = Label::builder().label(tr("Settings")).xalign(0.0).build();
    title.add_css_class("heading");
    content.add_css_class("drawer");
    let heading = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    title.set_hexpand(true);
    heading.append(&title);
    let version = Label::new(Some(APP_VERSION));
    version.add_css_class("dim-label");
    heading.append(&version);
    let close = gtk4::Button::builder()
        .icon_name("window-close-symbolic")
        .tooltip_text(tr("Close settings"))
        .build();
    close.add_css_class("flat");
    close.update_property(&[gtk4::accessible::Property::Label(tr("Close settings"))]);
    heading.append(&close);
    content.append(&heading);
    content.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));

    let theme = gtk4::DropDown::from_strings(&[tr("System"), tr("Light"), tr("Dark")]);
    theme.update_property(&[gtk4::accessible::Property::Label(tr("Theme"))]);
    theme.set_tooltip_text(Some(tr(
        "System follows the active GTK theme and color scheme",
    )));
    theme.connect_selected_notify(|theme| {
        let settings = theme.settings();
        let key = "gtk-interface-color-scheme";
        if let Some(property) = settings.find_property(key) {
            if theme.selected() == 0 {
                settings.reset_property(key);
            } else if let Some(value) =
                glib::EnumClass::with_type(property.value_type()).and_then(|class| {
                    class.to_value_by_nick(if theme.selected() == 2 {
                        "dark"
                    } else {
                        "light"
                    })
                })
            {
                settings.set_property_from_value(key, &value);
            }
        } else if theme.selected() == 0 {
            settings.reset_property("gtk-application-prefer-dark-theme");
        } else {
            settings.set_gtk_application_prefer_dark_theme(theme.selected() == 2);
        }
    });
    let interval =
        gtk4::DropDown::from_strings(&[tr("1 second"), tr("2 seconds"), tr("5 seconds")]);
    let other_users = gtk4::Switch::builder()
        .active(true)
        .valign(Align::Center)
        .build();
    other_users.update_property(&[gtk4::accessible::Property::Label(tr(
        "Show processes from other users",
    ))]);
    let users = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    let users_label = Label::builder()
        .label(tr("Show processes from other users"))
        .wrap(true)
        .xalign(0.0)
        .hexpand(true)
        .build();
    users.append(&users_label);
    users.append(&other_users);

    let (density_tabs, density) =
        tabs([tr("Comfortable"), tr("Compact")], tr("Density"));
    let (layout_tabs, layout) =
        tabs(["Horizontal", tr("Vertical")], tr("Compact layout"));
    let controls = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);
    for (name, control) in [
        (tr("Theme"), theme.upcast_ref::<gtk4::Widget>()),
        (tr("Density"), density_tabs.upcast_ref()),
        (tr("Refresh interval"), interval.upcast_ref()),
        (tr("Graph range"), dashboard.range_tabs.upcast_ref()),
        (tr("Compact layout"), layout_tabs.upcast_ref()),
    ] {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        row.append(
            &Label::builder()
                .label(name)
                .xalign(0.0)
                .hexpand(true)
                .build(),
        );
        control.update_property(&[gtk4::accessible::Property::Label(name)]);
        controls.add_widget(control);
        row.append(control);
        content.append(&row);
    }
    content.append(&users);
    density.connect_toggled(|density| {
        if let Some(window) = density.root().and_downcast::<ApplicationWindow>() {
            if density.is_active() {
                window.add_css_class("dense");
            } else {
                window.remove_css_class("dense");
            }
        }
    });
    let cards = gtk4::Grid::builder()
        .column_homogeneous(true)
        .column_spacing(16)
        .row_spacing(8)
        .build();
    content.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    let cards_title = Label::builder()
        .label(tr("Overview cards"))
        .xalign(0.0)
        .build();
    cards_title.add_css_class("heading");
    content.append(&cards_title);
    for (index, button) in dashboard.enabled.iter().enumerate() {
        cards.attach(button, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    content.append(&cards);
    let scope = Label::builder()
        .label(tr("Applies to this session"))
        .xalign(0.0)
        .build();
    scope.add_css_class("dim-label");
    content.append(&scope);

    let processes = processes.downgrade();
    other_users.connect_active_notify(move |toggle| {
        if let Some(processes) = processes.upgrade() {
            processes.show_other_users(toggle.is_active());
        }
    });
    let settings = gtk4::ToggleButton::new();
    settings.add_css_class("flat");
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
    row.append(&gtk4::Image::from_icon_name("preferences-system-symbolic"));
    row.append(&Label::new(Some(tr("Settings"))));
    settings.set_child(Some(&row));
    settings.update_property(&[gtk4::accessible::Property::Label(tr("Settings"))]);
    let shade = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    shade.add_css_class("shade");
    shade.set_visible(false);
    overlay.add_overlay(&shade);
    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&content)
        .build();
    let drawer = gtk4::Revealer::builder()
        .transition_type(gtk4::RevealerTransitionType::SlideLeft)
        .transition_duration(210)
        .halign(Align::End)
        .child(&scroll)
        .build();
    overlay.add_overlay(&drawer);
    let dismiss = {
        let settings = settings.downgrade();
        move || {
            if let Some(settings) = settings.upgrade() {
                settings.set_active(false);
                settings.grab_focus();
            }
        }
    };
    let click = gtk4::GestureClick::new();
    click.connect_pressed({
        let dismiss = dismiss.clone();
        move |_, _, _, _| dismiss()
    });
    shade.add_controller(click);
    close.connect_clicked({
        let dismiss = dismiss.clone();
        move |_| dismiss()
    });
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            dismiss();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    drawer.add_controller(keys);
    let body = overlay.child().unwrap().downgrade();
    settings.connect_toggled(move |button| {
        let open = button.is_active();
        if let Some(body) = body.upgrade() {
            body.set_sensitive(!open);
        }
        shade.set_visible(open);
        drawer.set_reveal_child(open);
        if open {
            close.grab_focus();
        }
    });
    (settings, interval, layout)
}
