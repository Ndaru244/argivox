use crate::i18n::tr;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, pango};
use gtk4 as gtk;

use super::apps::DesktopApps;
use crate::core::models::{ProcessIdentity, ProcessSample, ProcessSamples, ancestry};
use crate::system::process_target::{ProcessTarget, TargetError, check_target, display_text};
use crate::utils::format::{percent, size};

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::ProcessRow)]
    pub struct ProcessRow {
        pub(super) start_ticks: Cell<u64>,
        pub(super) raw_name: RefCell<String>,
        pub(super) path: RefCell<Vec<u32>>,
        pub(super) parent: Cell<Option<u32>>,
        pub(super) executable: RefCell<Option<String>>,
        pub(super) owned: Cell<bool>,
        #[property(get, set)]
        pinned: Cell<bool>,
        #[property(get, set)]
        pid: Cell<u32>,
        #[property(get, set, nullable)]
        icon: RefCell<Option<gio::Icon>>,
        #[property(get, set)]
        name: RefCell<String>,
        #[property(get, set)]
        cpu: Cell<f64>,
        #[property(get, set)]
        memory: Cell<u64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ProcessRow {
        const NAME: &'static str = "ArgivoxProcessRow";
        type Type = super::ProcessRow;
    }

    #[glib::derived_properties]
    impl ObjectImpl for ProcessRow {}

    #[derive(Default)]
    pub struct ProcessPage {
        pub(super) state: OnceCell<State>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ProcessPage {
        const NAME: &'static str = "ArgivoxProcessPage";
        type Type = super::ProcessPage;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for ProcessPage {}
    impl WidgetImpl for ProcessPage {}
    impl BoxImpl for ProcessPage {}
}

glib::wrapper! {
    pub struct ProcessRow(ObjectSubclass<imp::ProcessRow>);
}

glib::wrapper! {
    pub struct ProcessPage(ObjectSubclass<imp::ProcessPage>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl ProcessRow {
    fn new(identity: ProcessIdentity, sample: &ProcessSample) -> Self {
        let row: Self = glib::Object::builder()
            .property("pid", identity.pid)
            .build();
        row.imp().start_ticks.set(identity.start_ticks);
        row.update(sample);
        row
    }

    fn identity(&self) -> ProcessIdentity {
        ProcessIdentity {
            pid: self.pid(),
            start_ticks: self.imp().start_ticks.get(),
        }
    }

    fn update_name(&self, tree: bool) {
        let imp = self.imp();
        let depth = if tree {
            imp.path.borrow().len().saturating_sub(1).min(12)
        } else {
            0
        };
        let branch = if depth > 0 { "↳ " } else { "" };
        let label = format!("{}{branch}{}", "    ".repeat(depth), imp.raw_name.borrow());
        if self.name() != label {
            self.set_name(label);
        }
    }

    fn update(&self, sample: &ProcessSample) -> (bool, bool, bool) {
        let imp = self.imp();
        let name_changed = imp.raw_name.borrow().as_str() != sample.name;
        imp.parent.set(sample.parent);
        if *imp.executable.borrow() != sample.executable {
            imp.executable.replace(sample.executable.clone());
        }
        let ownership_changed = imp.owned.replace(sample.owned) != sample.owned;
        let cpu = sample.cpu.map_or(-1.0, f64::from);
        let cpu_changed = self.cpu() != cpu;
        let memory_changed = self.memory() != sample.rss;
        if name_changed {
            imp.raw_name.replace(sample.name.clone());
        }
        if cpu_changed {
            self.set_cpu(cpu);
        }
        if memory_changed {
            self.set_memory(sample.rss);
        }
        (
            name_changed || ownership_changed,
            cpu_changed,
            memory_changed,
        )
    }
}

struct State {
    store: gio::ListStore,
    filtered: gtk::FilterListModel,
    filter: gtk::CustomFilter,
    sorter: gtk::Sorter,
    columns: gtk::ColumnViewSorter,
    cpu_column: gtk::ColumnViewColumn,
    memory_column: gtk::ColumnViewColumn,
    selection: gtk::SingleSelection,
    count: gtk::Label,
    status: gtk::Label,
    tree: gtk::ToggleButton,
    drawer: gtk::Revealer,
    detail: gtk::Label,
    show_other_users: Rc<Cell<bool>>,
    desktop: Rc<DesktopApps>,
}

impl State {
    fn update_count(&self) {
        let total = self.store.n_items();
        let shown = self.filtered.n_items();
        let count = {
            match (shown, total) {
                (_, 0) => tr("Process metrics unavailable").to_owned(),
                (0, _) => tr("No matching processes").to_owned(),
                (1, 1) => tr("1 process").to_owned(),
                _ if shown == total => localized_format!("{total} processes", "{total} proses"),
                _ => localized_format!(
                    "{shown} of {total} processes",
                    "{shown} dari {total} proses"
                ),
            }
        };
        self.count.set_text(&count);
    }
}

impl ProcessPage {
    pub fn new(desktop: Rc<DesktopApps>) -> Self {
        let page: Self = glib::Object::builder()
            .property("orientation", gtk::Orientation::Vertical)
            .property("spacing", 12)
            .property("margin-start", 16)
            .property("margin-end", 16)
            .property("margin-top", 12)
            .property("margin-bottom", 12)
            .build();

        let search = gtk::SearchEntry::builder()
            .placeholder_text(tr("Search by name or PID"))
            .hexpand(true)
            .build();
        search.update_property(&[gtk::accessible::Property::Label(tr(
            "Search by name or PID",
        ))]);
        let query = Rc::new(RefCell::new(glib::GString::new()));

        let show_other_users = Rc::new(Cell::new(true));
        let filter = gtk::CustomFilter::new({
            let query = query.clone();

            let show_other_users = show_other_users.clone();
            move |object| {
                let row = object.downcast_ref::<ProcessRow>().unwrap();
                let imp = row.imp();
                if !show_other_users.get() && !imp.owned.get() {
                    return false;
                }
                let query = query.borrow();
                query.is_empty()
                    || glib::casefold(row.name()).contains(query.as_str())
                    || glib::casefold(imp.raw_name.borrow().as_str()).contains(query.as_str())
                    || row.pid().to_string().contains(query.as_str())
            }
        });

        let store = gio::ListStore::new::<ProcessRow>();
        let filtered = gtk::FilterListModel::new(Some(store.clone()), Some(filter.clone()));
        let sorted = gtk::SortListModel::new(Some(filtered.clone()), None::<gtk::Sorter>);
        let selection = gtk::SingleSelection::builder()
            .model(&sorted)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let view = gtk::ColumnView::builder()
            .model(&selection)
            .show_row_separators(true)
            .build();
        let name = column(tr("Name"), "name", false, |value| {
            value.get::<String>().unwrap()
        });
        let pid = column("PID", "pid", true, |value| {
            value.get::<u32>().unwrap().to_string()
        });
        let cpu = column("CPU", "cpu", true, |value| {
            let cpu = value.get::<f64>().unwrap();
            if cpu < 0.0 {
                "—".to_owned()
            } else {
                percent(cpu)
            }
        });
        let memory = column(tr("Memory"), "memory", true, |value| {
            let rss = value.get::<u64>().unwrap() as f64 / (1_u64 << 20) as f64;
            format!("{rss:.1} MiB")
        });
        name.set_expand(true);
        for column in [&name, &pid, &cpu, &memory] {
            view.append_column(column);
        }
        let tree = gtk::ToggleButton::with_label(tr("Tree"));
        tree.set_tooltip_text(Some(tr("Show parent and child processes in PID order")));
        let sorter = gtk::MultiSorter::new();
        let mode = tree.downgrade();
        sorter.append(gtk::CustomSorter::new(move |a, b| {
            let a = a.downcast_ref::<ProcessRow>().unwrap();
            let b = b.downcast_ref::<ProcessRow>().unwrap();
            let order = b.pinned().cmp(&a.pinned()).then_with(|| {
                if mode.upgrade().is_some_and(|t| t.is_active()) {
                    a.imp().path.borrow().cmp(&b.imp().path.borrow())
                } else {
                    std::cmp::Ordering::Equal
                }
            });
            match order {
                std::cmp::Ordering::Less => gtk::Ordering::Smaller,
                std::cmp::Ordering::Greater => gtk::Ordering::Larger,
                _ => gtk::Ordering::Equal,
            }
        }));
        sorter.append(view.sorter().unwrap());
        sorted.set_sorter(Some(&sorter));
        view.sort_by_column(Some(&cpu), gtk::SortType::Descending);
        let sort_keys = gtk::ShortcutController::new();
        sort_keys.set_scope(gtk::ShortcutScope::Managed);
        for (key, column) in [gdk::Key::_1, gdk::Key::_2, gdk::Key::_3, gdk::Key::_4]
            .into_iter()
            .zip([name, pid, cpu.clone(), memory.clone()])
        {
            let view = view.downgrade();
            let action = gtk::CallbackAction::new(move |_, _| {
                let Some(view) = view.upgrade().filter(gtk::ColumnView::is_mapped) else {
                    return glib::Propagation::Proceed;
                };
                let sorter = view
                    .sorter()
                    .and_downcast::<gtk::ColumnViewSorter>()
                    .unwrap();
                let descending = sorter.primary_sort_column().as_ref() == Some(&column)
                    && sorter.primary_sort_order() == gtk::SortType::Ascending;
                let direction = if descending {
                    gtk::SortType::Descending
                } else {
                    gtk::SortType::Ascending
                };
                view.sort_by_column(Some(&column), direction);
                glib::Propagation::Stop
            });
            let trigger = gtk::KeyvalTrigger::new(key, gdk::ModifierType::CONTROL_MASK);
            sort_keys.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(action)));
        }
        let focus_search = gtk::CallbackAction::new({
            let search = search.downgrade();
            move |_, _| {
                let Some(search) = search.upgrade().filter(gtk::SearchEntry::is_mapped) else {
                    return glib::Propagation::Proceed;
                };
                search.grab_focus();
                glib::Propagation::Stop
            }
        });
        sort_keys.add_shortcut(gtk::Shortcut::new(
            Some(gtk::KeyvalTrigger::new(
                gdk::Key::f,
                gdk::ModifierType::CONTROL_MASK,
            )),
            Some(focus_search),
        ));
        page.add_controller(sort_keys.clone());
        let scroll = gtk::ScrolledWindow::builder()
            .child(&view)
            .vexpand(true)
            .has_frame(true)
            .build();

        let count = gtk::Label::new(Some(tr("Collecting samples…")));
        count.set_xalign(0.0);
        count.add_css_class("dim-label");
        let status = gtk::Label::builder()
            .accessible_role(gtk::AccessibleRole::Status)
            .wrap(true)
            .hexpand(true)
            .xalign(0.0)
            .build();
        let end = gtk::Button::with_label(tr("End Process"));
        end.add_css_class("destructive-action");
        end.set_sensitive(false);
        let end_key = gtk::CallbackAction::new({
            let end = end.downgrade();
            move |_, _| {
                let Some(end) = end
                    .upgrade()
                    .filter(|end| end.is_mapped() && end.is_sensitive())
                else {
                    return glib::Propagation::Proceed;
                };
                end.emit_clicked();
                glib::Propagation::Stop
            }
        });
        sort_keys.add_shortcut(gtk::Shortcut::new(
            Some(gtk::KeyvalTrigger::new(
                gdk::Key::Delete,
                gdk::ModifierType::empty(),
            )),
            Some(end_key),
        ));
        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        footer.append(&status);
        footer.append(&end);
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let pin = gtk::Button::with_label(tr("Pin"));
        let details = gtk::Button::with_label(tr("Details"));
        pin.set_tooltip_text(Some(tr("Keep the selected process at the top")));
        toolbar.append(&search);
        toolbar.append(&tree);
        for button in [&pin, &details] {
            button.set_sensitive(false);
            toolbar.append(button);
        }
        page.append(&toolbar);
        page.append(&count);
        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        scroll.set_hexpand(true);
        body.append(&scroll);
        let detail = gtk::Label::builder()
            .xalign(0.0)
            .selectable(true)
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
            .max_width_chars(24)
            .build();
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 14);
        panel.add_css_class("drawer");
        let close = gtk::Button::with_label(tr("Close details"));
        panel.append(&close);
        panel.append(&detail);
        let drawer = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideLeft)
            .child(&panel)
            .build();
        let weak = drawer.downgrade();
        close.connect_clicked(move |_| {
            if let Some(d) = weak.upgrade() {
                d.set_reveal_child(false)
            }
        });
        body.append(&drawer);
        page.append(&body);
        page.append(&footer);
        page.imp().state.get_or_init(|| State {
            store,
            filtered,
            filter,
            sorter: sorter.upcast(),
            columns: view
                .sorter()
                .and_downcast::<gtk::ColumnViewSorter>()
                .unwrap(),
            cpu_column: cpu,
            memory_column: memory,
            selection: selection.clone(),
            count,
            status: status.clone(),
            tree: tree.clone(),
            drawer,
            detail,
            show_other_users,
            desktop,
        });

        let weak = page.downgrade();
        tree.connect_toggled(move |tree| {
            if let Some(page) = weak.upgrade() {
                let s = page.state();
                let parents = tree.is_active().then(|| {
                    s.store
                        .iter::<ProcessRow>()
                        .flatten()
                        .map(|row| (row.pid(), row.imp().parent.get()))
                        .collect()
                });
                for row in s.store.iter::<ProcessRow>().flatten() {
                    *row.imp().path.borrow_mut() = parents
                        .as_ref()
                        .map_or_else(Vec::new, |map| ancestry(row.pid(), map));
                    row.update_name(tree.is_active());
                }
                s.sorter.changed(gtk::SorterChange::Different);
            }
        });
        let weak = page.downgrade();
        pin.connect_clicked(move |button| {
            if let Some(page) = weak.upgrade() {
                let state = page.state();
                if let Some(row) = state.selection.selected_item().and_downcast::<ProcessRow>() {
                    row.set_pinned(!row.pinned());
                    button.set_label(if row.pinned() { tr("Unpin") } else { tr("Pin") });
                    row.update_name(state.tree.is_active());
                    state.sorter.changed(gtk::SorterChange::Different);
                }
            }
        });
        let weak = page.downgrade();
        details.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                page.state().drawer.set_reveal_child(true);
                page.refresh_details();
            }
        });
        let weak = page.downgrade();
        selection.connect_selected_item_notify(move |selection| {
            let row = selection.selected_item().and_downcast::<ProcessRow>();
            pin.set_sensitive(row.is_some());
            details.set_sensitive(row.is_some());
            pin.set_label(if row.is_some_and(|r| r.pinned()) {
                tr("Unpin")
            } else {
                tr("Pin")
            });
            if let Some(page) = weak.upgrade() {
                page.refresh_details();
            }
        });
        let weak_page = page.downgrade();
        search.connect_search_changed(move |search| {
            let Some(page) = weak_page.upgrade() else {
                return;
            };
            let state = page.state();
            query.replace(glib::casefold(search.text().trim()));
            state.filter.changed(gtk::FilterChange::Different);
            if state.store.n_items() > 0 {
                state.update_count();
            }
        });
        let weak_end = end.downgrade();
        let selection_status = status.downgrade();
        selection.connect_selected_item_notify(move |selection| {
            let (Some(end), Some(status)) = (weak_end.upgrade(), selection_status.upgrade()) else {
                return;
            };
            let row = selection.selected_item().and_downcast::<ProcessRow>();
            let error = row
                .as_ref()
                .and_then(|row| check_target(row.identity()).err());
            end.set_sensitive(row.is_some() && error.is_none());
            status.set_text(error.as_ref().map_or("", TargetError::message));
        });
        end.connect_clicked(move |button| {
            if let (Some(row), Some(window)) = (
                selection.selected_item().and_downcast::<ProcessRow>(),
                button.root().and_downcast::<gtk::Window>(),
            ) {
                confirm_end(&window, &row, &selection, &status);
            }
        });
        page
    }

    fn state(&self) -> &State {
        self.imp().state.get().unwrap()
    }

    pub fn show_other_users(&self, enabled: bool) {
        let state = self.state();
        state.show_other_users.set(enabled);
        state.filter.changed(gtk::FilterChange::Different);
        if state.store.n_items() > 0 {
            state.update_count();
        }
    }

    pub fn unavailable(&self) {
        let state = self.state();
        state.store.remove_all();
        state.update_count();
    }

    fn refresh_details(&self) {
        let state = self.state();
        if !state.drawer.reveals_child() {
            return;
        }
        let Some(row) = state.selection.selected_item().and_downcast::<ProcessRow>() else {
            state.drawer.set_reveal_child(false);
            return;
        };
        let imp = row.imp();
        state.detail.set_text(&localized_format!(
            "{}\n\nPID   {}\nParent   {}\nOwner   {}\n\nCPU   {}\nRSS   {}\n\nExecutable\n{}",
            "{}\n\nPID   {}\nInduk   {}\nPemilik   {}\n\nCPU   {}\nRSS   {}\n\nBerkas program\n{}",
            imp.raw_name.borrow(),
            row.pid(),
            imp.parent.get().map_or("—".into(), |p| p.to_string()),
            if imp.owned.get() {
                tr("You")
            } else {
                tr("Other or unknown")
            },
            if row.cpu() < 0.0 {
                "—".into()
            } else {
                percent(row.cpu())
            },
            size(row.memory()),
            display_text(
                imp.executable
                    .borrow()
                    .as_deref()
                    .unwrap_or(tr("Unavailable"))
            )
        ));
    }

    pub fn apply(&self, samples: &ProcessSamples) {
        let state = self.state();
        let selected = state.selection.selected_item().and_downcast::<ProcessRow>();
        let mut retained = HashSet::new();
        let mut names_changed = false;
        let mut metrics_changed = false;
        let tree = state.tree.is_active();
        let parents = tree.then(|| samples.iter().map(|(id, s)| (id.pid, s.parent)).collect());
        let mut sort_cpu = false;
        let mut sort_memory = false;
        if !tree {
            for i in 0..state.columns.n_sort_columns() {
                let (column, _) = state.columns.nth_sort_column(i);
                sort_cpu |= column.as_ref() == Some(&state.cpu_column);
                sort_memory |= column.as_ref() == Some(&state.memory_column);
            }
        }
        let mut paths_changed = false;
        let mut decorate = |row: &ProcessRow, sample: &ProcessSample| {
            if let Some(parents) = &parents
                && let path = ancestry(row.pid(), parents)
                && *row.imp().path.borrow() != path
            {
                row.imp().path.replace(path);
                paths_changed = true;
            }
            row.update_name(tree);
            let icon = state.desktop.icon(sample);
            if row.icon().as_ref() != Some(icon) {
                row.set_icon(Some(icon));
            }
        };
        for position in (0..state.store.n_items()).rev() {
            let row = state
                .store
                .item(position)
                .and_downcast::<ProcessRow>()
                .unwrap();
            let identity = row.identity();
            if let Some(sample) = samples.get(&identity) {
                let (name_changed, cpu_changed, memory_changed) = row.update(sample);
                decorate(&row, sample);
                names_changed |= name_changed;
                metrics_changed |= (sort_cpu && cpu_changed) || (sort_memory && memory_changed);
                retained.insert(identity);
            } else {
                state.store.remove(position);
            }
        }
        let mut additions: Vec<_> = samples
            .iter()
            .filter(|(identity, _)| !retained.contains(identity))
            .map(|(&identity, sample)| {
                let row = ProcessRow::new(identity, sample);
                decorate(&row, sample);
                row
            })
            .collect();
        additions.sort_by_key(ProcessRow::pid);
        if !additions.is_empty() {
            state.store.extend_from_slice(&additions);
        }
        if names_changed {
            state.filter.changed(gtk::FilterChange::Different);
        }
        if names_changed || metrics_changed || (tree && paths_changed) {
            state.sorter.changed(gtk::SorterChange::Different);
        }
        if selected.is_some_and(|row| !samples.contains_key(&row.identity())) {
            state.status.set_text(TargetError::Exited.message());
        }
        state.update_count();
        self.refresh_details();
    }
}

fn column(
    title: &str,
    property: &'static str,
    numeric: bool,
    format: impl Fn(&glib::Value) -> String + Clone + 'static,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, object| {
        let item = object.downcast_ref::<gtk::ListItem>().unwrap();
        let label = gtk::Label::builder()
            .xalign(if numeric { 1.0 } else { 0.0 })
            .ellipsize(if numeric {
                pango::EllipsizeMode::None
            } else {
                pango::EllipsizeMode::End
            })
            .build();
        if property == "memory" {
            label.set_margin_end(12);
            label.set_tooltip_text(Some(tr("Resident memory may include shared memory.")));
        }
        let row = gtk::PropertyExpression::new(
            gtk::ListItem::static_type(),
            gtk::Expression::NONE,
            "item",
        );
        if property == "name" {
            let cell = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let image = gtk::Image::builder().pixel_size(22).build();
            gtk::PropertyExpression::new(ProcessRow::static_type(), Some(row.clone()), "icon")
                .bind(&image, "gicon", Some(item));
            let star = gtk::Label::new(Some("★"));
            star.update_property(&[gtk::accessible::Property::Label(tr("Pinned"))]);
            gtk::PropertyExpression::new(ProcessRow::static_type(), Some(row.clone()), "pinned")
                .bind(&star, "visible", Some(item));
            cell.append(&star);
            cell.append(&image);
            cell.append(&label);
            item.set_child(Some(&cell));
        } else {
            item.set_child(Some(&label));
        }
        let value = gtk::PropertyExpression::new(ProcessRow::static_type(), Some(row), property);
        let format = format.clone();
        gtk::ClosureExpression::with_callback([value], move |values| format(&values[1])).bind(
            &label,
            "label",
            Some(item),
        );
    });
    let sort_key =
        gtk::PropertyExpression::new(ProcessRow::static_type(), gtk::Expression::NONE, property);
    let sorter: gtk::Sorter = if numeric {
        gtk::NumericSorter::new(Some(sort_key)).upcast()
    } else {
        gtk::StringSorter::new(Some(sort_key)).upcast()
    };
    let column = gtk::ColumnViewColumn::new(Some(title), Some(factory));
    column.set_sorter(Some(&sorter));
    column
}

fn confirm_end(
    window: &gtk::Window,
    row: &ProcessRow,
    selection: &gtk::SingleSelection,
    status: &gtk::Label,
) {
    let target = match ProcessTarget::open(row.identity()) {
        Ok(target) => target,
        Err(error) => {
            if error == TargetError::Exited {
                selection.set_selected(gtk::INVALID_LIST_POSITION);
            }
            status.set_text(error.message());
            return;
        }
    };

    status.set_text("");
    let dialog = gtk::AlertDialog::builder()
        .message(tr("End process?"))
        .detail(localized_format!(
            "{}\nPID: {}\n\nUnsaved work may be lost.",
            "{}\nPID: {}\n\nPerubahan yang belum disimpan bisa hilang.",
            row.imp().raw_name.borrow(),
            row.pid()
        ))
        .modal(true)
        .build();
    dialog.set_buttons(&[tr("Cancel"), tr("End Process")]);
    dialog.set_cancel_button(0);
    dialog.set_default_button(0);
    let status = status.downgrade();
    let selection = selection.downgrade();
    let row = row.downgrade();
    dialog.choose(Some(window), gio::Cancellable::NONE, move |response| {
        if response != Ok(1) {
            return;
        }
        let result = target.terminate();
        if let Some(status) = status.upgrade() {
            match result {
                Ok(()) => status.set_text(tr("Termination requested")),
                Err(error) => {
                    if error == TargetError::Exited
                        && let (Some(selection), Some(row)) = (selection.upgrade(), row.upgrade())
                        && selection.selected_item().as_ref() == Some(row.upcast_ref())
                    {
                        selection.set_selected(gtk::INVALID_LIST_POSITION);
                    }
                    status.set_text(error.message());
                }
            }
        }
    });
}
