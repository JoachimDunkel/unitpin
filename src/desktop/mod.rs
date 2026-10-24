mod command_bus;
mod pins_monitor;
mod refresh;

pub use command_bus::{command_bus, DesktopCommand, DesktopSender};

use command_bus::DesktopReceiver;
use pins_monitor::watch_pins_file;
use refresh::{RefreshScheduler, RefreshTarget};

use crate::app::pinned_statuses;
use crate::config::FilePinStore;
use crate::gui::{self, GuiController};
use crate::indicator::{self, IndicatorController, TrayStatuses};
use crate::systemd::{spawn_unit_watchers, SystemctlUnitSource};
use gtk::prelude::*;
use gtk::{gio, glib, Application};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

const APP_ID: &str = "io.github.joachimdunkel.UnitPin";

/// Long enough to fold the state transitions of one `systemctl restart` into a
/// single refresh, short enough to feel immediate.
const REFRESH_DEBOUNCE: Duration = Duration::from_millis(200);

/// Safety net for changes the push notifications miss, e.g. while a bus
/// connection is down.
const FALLBACK_CHECK_INTERVAL_SECS: u32 = 60;

pub fn run() -> Result<(), String> {
    let (sender, receiver) = command_bus().map_err(|error| error.to_string())?;
    let pins = FilePinStore::default().unwrap_or_else(|_| FilePinStore::new("pins"));
    let source = SystemctlUnitSource::default();
    let indicator = indicator::spawn(sender.clone(), load_tray_statuses(&pins, &source))?;
    let watcher_sender = sender.clone();

    spawn_unit_watchers(move || watcher_sender.send(DesktopCommand::ExternalUnitsChanged));

    let app = Application::builder().application_id(APP_ID).build();
    let startup = RefCell::new(Some(Startup {
        sender,
        receiver,
        indicator,
        pins,
        source,
    }));

    app.connect_activate(move |app| {
        // Later activations (e.g. launching `unitpin` again) reach the running
        // instance; the desktop is already wired up by then.
        if let Some(startup) = startup.borrow_mut().take() {
            startup.attach(app);
        }
    });

    app.run_with_args(&["unitpin"]);

    Ok(())
}

struct Startup {
    sender: DesktopSender,
    receiver: DesktopReceiver,
    indicator: IndicatorController,
    pins: FilePinStore,
    source: SystemctlUnitSource,
}

impl Startup {
    fn attach(self, app: &Application) {
        let gui = Rc::new(gui::build(app, self.sender.clone()));
        let pins_sender = self.sender.clone();
        let pins_monitor = watch_pins_file(self.pins.path(), move || {
            pins_sender.send(DesktopCommand::PinsChanged)
        })
        .inspect_err(|error| eprintln!("cannot watch pins file: {error}"))
        .ok();
        let views = Views {
            indicator: self.indicator,
            gui: Rc::clone(&gui),
            pins: self.pins,
            source: self.source,
            _pins_monitor: pins_monitor,
        };
        let scheduler =
            RefreshScheduler::new(REFRESH_DEBOUNCE, move |target| views.refresh(target));
        let app = app.clone();
        let timer_sender = self.sender.clone();

        glib::timeout_add_seconds_local(FALLBACK_CHECK_INTERVAL_SECS, move || {
            timer_sender.send(DesktopCommand::ExternalUnitsChanged);
            glib::ControlFlow::Continue
        });

        self.receiver.attach(move |command| match command {
            DesktopCommand::ShowWindow => gui.show(),
            DesktopCommand::PinsChanged | DesktopCommand::UnitsChanged => {
                scheduler.request(RefreshTarget::Tray)
            }
            DesktopCommand::ExternalUnitsChanged => scheduler.request(RefreshTarget::TrayAndWindow),
            DesktopCommand::Quit => app.quit(),
        });
    }
}

/// Everything a refresh updates, plus what it needs to load fresh state.
struct Views {
    indicator: IndicatorController,
    gui: Rc<GuiController>,
    pins: FilePinStore,
    source: SystemctlUnitSource,
    /// Never read; owning it keeps the pins file notifications alive.
    _pins_monitor: Option<gio::FileMonitor>,
}

impl Views {
    fn refresh(&self, target: RefreshTarget) {
        self.indicator
            .show(load_tray_statuses(&self.pins, &self.source));

        if target.includes_window() {
            self.gui.refresh_pinned_view();
        }
    }
}

fn load_tray_statuses(pins: &FilePinStore, source: &SystemctlUnitSource) -> TrayStatuses {
    let pins = pins.load().map_err(|error| error.to_string())?;

    pinned_statuses(&pins, source).map_err(|error| error.to_string())
}
