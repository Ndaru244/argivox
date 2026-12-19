use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Label, Stack, gdk, glib};

use crate::core::models::{Command, Snapshot, View};
use crate::core::sampler;
use crate::i18n::tr;
use crate::ui::pages::apps::AppsPage;
use crate::ui::pages::performance::PerformancePage;
use crate::ui::pages::processes::ProcessPage;
use crate::ui::window;
use crate::utils::format::{cpu_text, memory_text};

pub const APP_VERSION: &str = concat!("Argivox ", env!("CARGO_PKG_VERSION"));
const INTERVALS: [u64; 3] = [1, 2, 5];

pub fn run() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("{APP_VERSION}");
        return;
    }
    let app = Application::builder()
        .application_id("io.github.Ndaru244.Argivox")
        .build();

    app.connect_startup(|_| {
        let css = gtk4::CssProvider::new();
        css.load_from_string(include_str!("ui/style.css"));
        gtk4::style_context_add_provider_for_display(
            &gdk::Display::default().unwrap(),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });

    app.connect_activate(window::present);
    app.run();
}

pub fn connect_metrics(
    window: &ApplicationWindow,
    pages: &Stack,
    summary: &Label,
    processes: &ProcessPage,
    apps: &AppsPage,
    performance: &PerformancePage,
    (interval, compact): (&gtk4::DropDown, &gtk4::ToggleButton),
) {
    let (commands, receiver) = mpsc::channel();
    let latest = Arc::new(Mutex::new(None));
    let revision = Arc::new(AtomicU64::new(0));
    let summary_ref = glib::SendWeakRef::from(summary.downgrade());
    let apps_ref = glib::SendWeakRef::from(apps.downgrade());
    let processes_ref = glib::SendWeakRef::from(processes.downgrade());
    let performance_ref = glib::SendWeakRef::from(performance.downgrade());
    let failed = {
        let (summary, apps) = (summary_ref.clone(), apps_ref.clone());
        let (processes, performance) = (processes_ref.clone(), performance_ref.clone());
        move || {
            if let (Some(summary), Some(processes), Some(apps), Some(performance)) = (
                summary.upgrade(),
                processes.upgrade(),
                apps.upgrade(),
                performance.upgrade(),
            ) {
                show_unavailable(
                    &summary,
                    &processes,
                    &apps,
                    &performance,
                    tr("Could not read system information"),
                );
            }
        }
    };
    let display = {
        let (summary, apps) = (summary_ref, apps_ref);
        let (processes, performance) = (processes_ref, performance_ref);
        let revision = revision.clone();
        move |sample_revision, snapshot| {
            if revision.load(Ordering::Relaxed) == sample_revision
                && let (Some(summary), Some(processes), Some(apps), Some(performance)) = (
                    summary.upgrade(),
                    processes.upgrade(),
                    apps.upgrade(),
                    performance.upgrade(),
                )
            {
                display_metrics(&summary, &processes, &apps, &performance, snapshot);
            }
        }
    };
    let worker = thread::Builder::new()
        .name("argivox-metrics".into())
        .spawn(move || {
            let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                sampler::run(receiver, |revision, snapshot| {
                    if latest
                        .lock()
                        .unwrap()
                        .replace((revision, snapshot))
                        .is_none()
                    {
                        let latest = latest.clone();
                        let display = display.clone();
                        glib::idle_add_once(move || {
                            let prepared = latest.lock().unwrap().take();
                            if let Some((revision, snapshot)) = prepared {
                                display(revision, snapshot);
                            }
                        });
                    }
                });
            }));
            if stopped.is_err() {
                glib::idle_add_once(failed);
            }
        });
    if let Err(error) = worker {
        eprintln!("Could not start metrics worker: {error}");
        show_unavailable(
            summary,
            processes,
            apps,
            performance,
            tr("Could not start system monitoring"),
        );
        return;
    }

    let update_view = Rc::new({
        let window = window.downgrade();
        let pages = pages.downgrade();
        let apps_page = apps.downgrade();
        let summary = summary.downgrade();
        let performance = performance.downgrade();
        let commands = commands.clone();
        let previous_view = Cell::new(None);
        move || {
            let (Some(window), Some(pages), Some(performance)) =
                (window.upgrade(), pages.upgrade(), performance.upgrade())
            else {
                return;
            };
            let suspended = window
                .surface()
                .and_downcast::<gdk::Toplevel>()
                .is_some_and(|surface| {
                    surface
                        .state()
                        .intersects(gdk::ToplevelState::MINIMIZED | gdk::ToplevelState::SUSPENDED)
                });
            let Some(apps_page) = apps_page.upgrade() else {
                return;
            };
            let dashboard = apps_page.dashboard();
            let view = if !window.is_mapped() || suspended {
                None
            } else if pages.visible_child_name().as_deref() == Some("overview") {
                Some(View::Overview {
                    cards: std::array::from_fn(|i| dashboard.enabled[i].is_active()),
                    compact: dashboard.compact(),
                })
            } else if matches!(
                pages.visible_child_name().as_deref(),
                Some("processes" | "apps")
            ) {
                Some(View::Processes)
            } else {
                Some(View::Performance(performance.section()))
            };
            let previous = previous_view.replace(view);
            if previous == view {
                return;
            }

            if view.is_none() {
                dashboard.pause();
                dashboard.status.set_text(tr("Updates paused"));
                dashboard.status.set_visible(true);
            }
            let revision = revision.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = commands.send(Command::SetView { view, revision });
            if let Some(summary) = summary.upgrade() {
                if view.is_none() {
                    summary.set_text(tr("Updates paused"));
                } else if previous.is_none() {
                    summary.set_text(tr("Collecting samples…"));
                }
            }
            if previous.is_none() != view.is_none() {
                performance.set_paused(view.is_none());
            }
        }
    });

    let update = update_view.clone();
    window.connect_realize(move |window| {
        if let Some(surface) = window.surface().and_downcast::<gdk::Toplevel>() {
            let update = update.clone();
            surface.connect_state_notify(move |_| update());
        }
    });
    let update = update_view.clone();
    window.connect_map(move |_| update());
    let update = update_view.clone();
    window.connect_unmap(move |_| update());
    let update = update_view.clone();
    pages.connect_visible_child_name_notify(move |_| update());
    let update = update_view.clone();
    compact.connect_toggled(move |_| update());
    for button in &apps.dashboard().enabled {
        let update = update_view.clone();
        let weak = apps.downgrade();
        button.connect_toggled(move |_| {
            if let Some(page) = weak.upgrade() {
                page.dashboard().reflow(false);
                let cards = &page.dashboard().enabled;
                let count = cards.iter().filter(|c| c.is_active()).count();
                for card in cards {
                    card.set_sensitive(count > 1 || !card.is_active());
                }
            }
            update();
        });
    }
    performance.connect_section_changed(move || update_view());
    let update_interval = commands.clone();
    interval.connect_selected_notify(move |interval| {
        if let Some(&seconds) = INTERVALS.get(interval.selected() as usize) {
            let _ = update_interval.send(Command::SetInterval(Duration::from_secs(seconds)));
        }
    });
    window.connect_destroy(move |_| {
        let _ = commands.send(Command::Stop);
    });
}

fn show_unavailable(
    summary: &Label,
    processes: &ProcessPage,
    apps: &AppsPage,
    performance: &PerformancePage,
    message: &str,
) {
    summary.set_text(message);
    apps.dashboard()
        .status
        .set_text(tr("Monitoring unavailable"));
    apps.dashboard().status.set_visible(true);
    processes.unavailable();
    apps.unavailable();
    performance.unavailable();
}

fn display_metrics(
    summary: &Label,
    processes: &ProcessPage,
    apps: &AppsPage,
    performance: &PerformancePage,
    snapshot: Result<Snapshot, sysinfo::Error>,
) {
    let snapshot = match snapshot {
        Ok(snapshot) => snapshot,
        Err(error) => {
            show_unavailable(
                summary,
                processes,
                apps,
                performance,
                tr("Could not read system information"),
            );
            eprintln!("Could not initialize system monitoring: {error:?}");
            return;
        }
    };
    if let Some((_, Some(sample))) = snapshot.history.back() {
        summary.set_text(&localized_format!(
            "Total CPU: {}       ·       Memory Used: {}",
            "Total CPU: {}       ·       Memori terpakai: {}",
            cpu_text(sample.cpu),
            memory_text(sample.memory)
        ));
    }
    if apps.dashboard().page.is_mapped()
        && let Some(&(time, Some(sample))) = snapshot.history.back()
    {
        apps.dashboard().update(time, sample, &snapshot.overview);
    }
    if let Some(rows) = snapshot.processes {
        if processes.is_mapped() {
            processes.apply(&rows);
        } else {
            apps.apply_apps(rows);
        }
    }
    performance.apply(snapshot.history, snapshot.details);
}
