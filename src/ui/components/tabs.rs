use gtk4::{self as gtk, prelude::*};

pub fn tabs(labels: [&str; 2], name: &str) -> (gtk::Box, gtk::ToggleButton) {
    let group = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .accessible_role(gtk::AccessibleRole::Group)
        .homogeneous(true)
        .build();
    group.add_css_class("linked");
    group.add_css_class("tabs");
    group.update_property(&[gtk::accessible::Property::Label(name)]);
    let [first, second] = labels.map(gtk::ToggleButton::with_label);
    second.set_group(Some(&first));
    first.set_active(true);
    group.append(&first);
    group.append(&second);
    (group, second)
}
