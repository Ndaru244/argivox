use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib, pango};
use gtk4 as gtk;

use super::overview::Dashboard;
use crate::core::models::{AppGroup, ProcessSample, ProcessSamples};
use crate::i18n::tr;
use crate::system::process_target::{TargetError, display_text};
use crate::system::processes::{AppMember, AppTargets};
use crate::utils::format::{percent, size};

fn skipped_details(skipped: Vec<(u32, TargetError)>) -> String {
    let mut groups = BTreeMap::new();
    for (pid, reason) in skipped {
        groups
            .entry(reason.message())
            .or_insert_with(Vec::new)
            .push(pid);
    }
    let mut lines = Vec::new();
    for (reason, mut pids) in groups {
        pids.sort_unstable();
        let mut ids = pids
            .iter()
            .take(4)
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        if pids.len() > 4 {
            let more = pids.len() - 4;
            ids.push_str(&localized_format!(
                " and {more} more",
                " dan {more} lainnya"
            ));
        }
        lines.push(format!("PID {ids} — {reason}"));
    }
    lines.join("\n")
}

pub struct DesktopApps {
    icons: HashMap<String, gio::Icon>,
    fallback: gio::ThemedIcon,
    names: HashMap<String, String>,
    executables: HashMap<String, Option<String>>,
}

impl DesktopApps {
    pub fn load() -> Self {
        let mut desktop = Self {
            names: HashMap::new(),
            icons: HashMap::new(),
            executables: HashMap::new(),
            fallback: gio::ThemedIcon::new("application-x-executable-symbolic"),
        };
        for app in gio::AppInfo::all()
            .into_iter()
            .filter(|app| app.should_show())
        {
            let Some(id) = app
                .id()
                .and_then(|id| id.strip_suffix(".desktop").map(str::to_owned))
            else {
                continue;
            };
            if let Some(icon) = app.icon() {
                desktop.icons.insert(id.clone(), icon);
            }
            desktop
                .names
                .insert(id.clone(), display_text(&app.display_name()));
            if let Some(path) = app.executable()
                && let Some(executable) = path.file_name().and_then(|path| path.to_str())
            {
                desktop
                    .executables
                    .entry(executable.to_owned())
                    .and_modify(|existing| {
                        if existing.as_deref() != Some(&id) {
                            *existing = None;
                        }
                    })
                    .or_insert(Some(id));
            }
        }
        desktop
    }

    fn matching<'a>(&'a self, sample: &'a ProcessSample) -> Option<(&'a str, &'a str)> {
        if !sample.owned {
            return None;
        }
        if let Some(id) = sample.app_id.as_deref()
            && let Some(name) = self.names.get(id)
        {
            return Some((id, name));
        }
        let id = self
            .executables
            .get(sample.executable.as_deref()?)?
            .as_deref()?;
        Some((id, self.names.get(id)?))
    }

    pub fn icon(&self, sample: &ProcessSample) -> &gio::Icon {
        self.matching(sample)
            .and_then(|(id, _)| self.icons.get(id))
            .unwrap_or_else(|| self.fallback.upcast_ref())
    }
}

struct AppReading {
    cpu: gtk::Label,
    memory: gtk::Label,
}

impl AppReading {
    fn append_to(row: &gtk::Box) -> Self {
        let column = || {
            let label = gtk::Label::builder().xalign(1.0).width_chars(12).build();
            row.append(&label);
            label
        };
        Self {
            cpu: column(),
            memory: column(),
        }
    }

    fn update(&self, usage: Option<f32>, rss: u64) {
        let cpu = usage.map_or_else(|| "—".into(), |c| percent(c.into()));
        let cpu = format!("{cpu} CPU");
        let memory = format!("{} RSS", size(rss));
        if self.cpu.text() != cpu {
            self.cpu.set_text(&cpu);
        }
        if self.memory.text() != memory {
            self.memory.set_text(&memory);
        }
    }
}

struct AppWidget {
    container: gtk::Box,
    expander: gtk::Expander,
    count: gtk::Label,
    totals: AppReading,
    children: gtk::Box,
    rows: Vec<(gtk::Label, gtk::Label, AppReading)>,
}

impl AppWidget {
    fn update_members(&mut self, members: &[(u32, &ProcessSample)]) {
        if !self.expander.is_expanded() {
            return;
        }
        while self.rows.len() > members.len() {
            self.children.remove(&self.children.last_child().unwrap());
            self.rows.pop();
        }
        for (index, (pid, sample)) in members.iter().enumerate() {
            if index == self.rows.len() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                let name = gtk::Label::builder()
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(pango::EllipsizeMode::End)
                    .selectable(true)
                    .build();
                let id = gtk::Label::builder().selectable(true).build();
                id.add_css_class("dim-label");
                row.append(&name);
                row.append(&id);
                let usage = AppReading::append_to(&row);
                usage.cpu.set_selectable(true);
                usage.memory.set_selectable(true);
                self.children.append(&row);
                self.rows.push((name, id, usage));
            }
            let (name, id, usage) = &self.rows[index];
            if name.text() != sample.name {
                name.set_text(&sample.name);
            }
            let pid = format!("PID {pid}");
            if id.text() != pid {
                id.set_text(&pid);
            }
            usage.update(sample.cpu, sample.rss);
        }
    }
}

struct State {
    dashboard: Dashboard,
    app_search: gtk::SearchEntry,
    app_status: gtk::Label,
    latest_apps: RefCell<Option<Arc<ProcessSamples>>>,
    groups: RefCell<HashMap<String, AppWidget>>,
    top_rows: Vec<(gtk::Box, gtk::Image, gtk::Label, AppReading)>,
    desktop: Rc<DesktopApps>,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct AppsPage {
        pub(super) state: OnceCell<State>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AppsPage {
        const NAME: &'static str = "ArgivoxAppsPage";
        type Type = super::AppsPage;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for AppsPage {}
    impl WidgetImpl for AppsPage {}
    impl BoxImpl for AppsPage {}
}

glib::wrapper! {
    pub struct AppsPage(ObjectSubclass<imp::AppsPage>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl AppsPage {
    pub fn new(desktop: Rc<DesktopApps>) -> Self {
        let page: Self = glib::Object::builder()
            .property("orientation", gtk::Orientation::Vertical)
            .property("spacing", 10)
            .build();
        let dashboard = Dashboard::new();
        let top_rows = (0..5)
            .map(|_| {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                let image = gtk::Image::new();
                let name = gtk::Label::builder()
                    .xalign(0.0)
                    .ellipsize(pango::EllipsizeMode::End)
                    .hexpand(true)
                    .build();
                row.append(&image);
                row.append(&name);
                let value = AppReading::append_to(&row);
                dashboard.top.append(&row);
                (row, image, name, value)
            })
            .collect();
        page.add_css_class("dashboard");
        let app_search = gtk::SearchEntry::builder()
            .placeholder_text(tr("Search apps by name or PID"))
            .build();
        page.append(&app_search);
        let search_keys = gtk::ShortcutController::new();
        search_keys.set_scope(gtk::ShortcutScope::Managed);
        search_keys.add_shortcut(gtk::Shortcut::new(
            Some(gtk::KeyvalTrigger::new(
                gtk::gdk::Key::f,
                gtk::gdk::ModifierType::CONTROL_MASK,
            )),
            Some(gtk::CallbackAction::new({
                let search = app_search.downgrade();
                move |_, _| {
                    let Some(search) = search.upgrade().filter(gtk::SearchEntry::is_mapped) else {
                        return glib::Propagation::Proceed;
                    };
                    search.grab_focus();
                    glib::Propagation::Stop
                }
            })),
        ));
        page.add_controller(search_keys);
        let note = gtk::Label::builder()
            .label(tr("App totals include all matched processes. Shared memory may be counted more than once."))
            .wrap(true)
            .xalign(0.0)
            .build();
        note.add_css_class("dim-label");
        page.append(&note);
        let app_status = gtk::Label::new(Some(tr("Collecting samples…")));
        page.append(&app_status);
        let weak = page.downgrade();
        app_search.connect_search_changed(move |_| {
            if let Some(page) = weak.upgrade() {
                page.render_apps()
            }
        });
        let weak = page.downgrade();
        dashboard.ranking.connect_toggled(move |_| {
            if let Some(page) = weak.upgrade() {
                page.render_apps()
            }
        });
        page.imp().state.get_or_init(|| State {
            desktop,
            dashboard,
            app_search,
            app_status,
            latest_apps: RefCell::default(),
            groups: RefCell::default(),
            top_rows,
        });
        page
    }

    fn state(&self) -> &State {
        self.imp().state.get().unwrap()
    }

    pub fn dashboard(&self) -> &Dashboard {
        &self.state().dashboard
    }

    pub fn unavailable(&self) {
        let state = self.state();
        state.app_status.set_text(tr("App metrics unavailable"));
        state.app_status.set_visible(true);
    }

    pub fn apply_apps(&self, samples: Arc<ProcessSamples>) {
        self.state().latest_apps.replace(Some(samples));
        self.render_apps();
    }

    fn close_app(&self, id: &str, button: &gtk::Button) {
        let state = self.state();
        let latest = state.latest_apps.borrow();
        let Some(samples) = latest.as_deref() else {
            return;
        };
        let members: Vec<_> = samples
            .iter()
            .filter_map(|(&identity, sample)| {
                let (matched, _) = state.desktop.matching(sample)?;
                (matched == id).then(|| AppMember {
                    identity,
                    scope: sample.app_id.clone(),
                    executable: if sample.app_id.as_deref() == Some(id) {
                        None
                    } else {
                        sample.executable.clone()
                    },
                })
            })
            .collect();
        let name = state.desktop.names[id].clone();
        button.set_sensitive(false);
        let weak = button.downgrade();
        glib::spawn_future_local(async move {
            let total = members.len();
            let prepared = gio::spawn_blocking(move || AppTargets::open(members)).await;
            let Some(button) = weak.upgrade() else {
                return;
            };
            button.set_sensitive(true);
            let Some(window) = button.root().and_downcast::<gtk::Window>() else {
                return;
            };
            let (targets, skipped) = match prepared {
                Ok((targets, skipped)) => (Some(targets), skipped_details(skipped)),
                Err(_) => (None, TargetError::Unavailable.message().to_owned()),
            };
            let Some(targets) = targets.filter(|targets| targets.len() > 0) else {
                gtk::AlertDialog::builder()
                    .message(localized_format!(
                        "Cannot close {name}",
                        "Tidak dapat menutup {name}"
                    ))
                    .detail(skipped)
                    .build()
                    .show(Some(&window));
                return;
            };
            let count = targets.len();
            let mut detail = localized_format!(
                "Processes to end: {count} of {total}.",
                "Proses yang akan dihentikan: {count} dari {total}."
            );
            if !skipped.is_empty() {
                detail.push_str(&localized_format!(
                    "\n\nSkipped processes\n{skipped}",
                    "\n\nProses yang dilewati\n{skipped}"
                ));
            }
            detail.push_str(&localized_format!(
                "\n\nUnsaved work may be lost.",
                "\n\nPerubahan yang belum disimpan bisa hilang."
            ));
            let dialog = gtk::AlertDialog::builder()
                .message(localized_format!("Close {name}?", "Tutup {name}?"))
                .detail(detail)
                .modal(true)
                .build();
            dialog.set_buttons(&[tr("Cancel"), tr("Close App")]);
            dialog.set_cancel_button(0);
            dialog.set_default_button(0);
            if dialog.choose_future(Some(&window)).await != Ok(1) {
                return;
            }
            let failed = gio::spawn_blocking(move || targets.terminate())
                .await
                .map(skipped_details)
                .unwrap_or_else(|_| TargetError::Unavailable.message().to_owned());
            if !failed.is_empty() && window.is_visible() {
                gtk::AlertDialog::builder()
                    .message(tr("Could not close app"))
                    .detail(format!("{name}\n\n{failed}"))
                    .build()
                    .show(Some(&window));
            }
        });
    }

    fn render_apps(&self) {
        let s = self.state();
        let latest = s.latest_apps.borrow();
        let Some(samples) = latest.as_deref() else {
            return;
        };
        let mut groups = HashMap::new();
        for (identity, sample) in samples {
            if let Some((id, name)) = s.desktop.matching(sample) {
                groups
                    .entry(id)
                    .or_insert_with(|| AppGroup {
                        id,
                        name,
                        members: vec![],
                        cpu: None,
                        rss: 0,
                    })
                    .add(identity.pid, sample);
            }
        }
        let mut widgets = s.groups.borrow_mut();
        widgets.retain(|id, widget| {
            if groups.contains_key(id.as_str()) {
                true
            } else {
                self.remove(&widget.container);
                false
            }
        });
        let mut groups = groups.into_values().collect::<Vec<_>>();
        let icon = |id: &str| {
            s.desktop
                .icons
                .get(id)
                .unwrap_or_else(|| s.desktop.fallback.upcast_ref())
        };
        if s.dashboard.page.is_mapped() {
            groups.sort_by(|a, b| {
                if s.dashboard.ranking.is_active() {
                    b.rss.cmp(&a.rss)
                } else {
                    b.cpu.partial_cmp(&a.cpu).unwrap()
                }
                .then_with(|| a.name.cmp(b.name))
            });
            for (i, (row, image, name, value)) in s.top_rows.iter().enumerate() {
                row.set_visible(i < groups.len() || i == 0);
                if let Some(app) = groups.get(i) {
                    let icon = icon(app.id);
                    if image.gicon().as_ref() != Some(icon) {
                        image.set_from_gicon(icon);
                    }
                    if name.text() != app.name {
                        name.set_text(app.name);
                    }
                    value.update(app.cpu, app.rss);
                } else if i == 0 {
                    image.clear();
                    name.set_text(tr("No matching apps"));
                    value.cpu.set_text("");
                    value.memory.set_text("");
                }
            }
            return;
        }
        let query = glib::casefold(s.app_search.text().trim());
        groups.sort_by_key(|app| app.name);
        let mut shown = 0;
        for mut app in groups {
            let widget = widgets.entry(app.id.to_owned()).or_insert_with(|| {
                let expander = gtk::Expander::new(None);
                let container = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                container.add_css_class("hardware-card");
                expander.set_hexpand(true);
                container.append(&expander);
                let close = gtk::Button::with_label(tr("Close App"));
                close.set_valign(gtk::Align::Start);
                close.update_property(&[gtk::accessible::Property::Label(&localized_format!(
                    "Close {}", "Tutup {}", app.name
                ))]);
                let weak = self.downgrade();
                let id = app.id.to_owned();
                close.connect_clicked(move |button| {
                    if let Some(page) = weak.upgrade() {
                        page.close_app(&id, button);
                    }
                });
                container.append(&close);
                let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                header.append(&gtk::Image::from_gicon(icon(app.id)));
                let name = gtk::Label::builder()
                    .label(app.name)
                    .ellipsize(pango::EllipsizeMode::End)
                    .xalign(0.0)
                    .hexpand(true)
                    .build();
                header.append(&name);
                let count = gtk::Label::new(None);
                count.add_css_class("dim-label");
                header.append(&count);
                let totals = AppReading::append_to(&header);
                expander.set_label_widget(Some(&header));
                let children = gtk::Box::new(gtk::Orientation::Vertical, 7);
                children.set_margin_start(20);
                children.set_margin_top(10);
                children.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                let weak = self.downgrade();
                expander.connect_expanded_notify(move |expander| {
                    if expander.is_expanded()
                        && let Some(page) = weak.upgrade()
                    {
                        page.render_apps();
                    }
                });
                expander.set_child(Some(&children));
                self.append(&container);
                AppWidget {
                    container,
                    expander,
                    count,
                    totals,
                    children,
                    rows: Vec::new(),
                }
            });
            widget.container.set_visible(
                query.is_empty()
                    || glib::casefold(app.name).contains(query.as_str())
                    || app.members.iter().any(|(pid, p)| {
                        pid.to_string().contains(query.as_str())
                            || glib::casefold(&p.name).contains(query.as_str())
                    }),
            );
            if !widget.container.is_visible() {
                continue;
            }
            shown += 1;
            let count = app.members.len();
            let unit = if count == 1 { "PID" } else { tr("PIDs") };
            widget.count.set_text(&format!("{count} {unit}"));
            widget.totals.update(app.cpu, app.rss);
            app.members.sort_by_key(|(pid, _)| *pid);
            widget.update_members(&app.members);
        }
        s.app_status.set_visible(shown == 0);
        s.app_status.set_text(tr("No matching apps"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_each_reason_and_groups_matching_pids() {
        let details = skipped_details(vec![
            (42, TargetError::SessionGroup),
            (8, TargetError::SessionGroup),
            (65, TargetError::Ancestor),
        ]);
        assert_eq!(details.lines().count(), 2);
        assert!(details.contains(&format!(
            "PID 8, 42 — {}",
            TargetError::SessionGroup.message()
        )));
        assert!(details.contains(&format!("PID 65 — {}", TargetError::Ancestor.message())));
        assert!(skipped_details(Vec::new()).is_empty());
    }
}
