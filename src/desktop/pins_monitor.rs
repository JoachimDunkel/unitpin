use gtk::gio;
use gtk::gio::prelude::*;
use gtk::glib;
use std::path::Path;

/// Calls `on_change` whenever the pins file is written, replaced, or removed,
/// e.g. by `unitpin pin` in a terminal. The returned monitor must be kept
/// alive for as long as notifications are wanted.
pub fn watch_pins_file(
    path: &Path,
    on_change: impl Fn() + 'static,
) -> Result<gio::FileMonitor, glib::Error> {
    // GIO watches the file through its directory, which has to exist even
    // before the first pin is saved.
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let monitor = gio::File::for_path(path)
        .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)?;

    monitor.connect_changed(move |_, _, _, event| {
        if is_pins_change(event) {
            on_change();
        }
    });

    Ok(monitor)
}

/// `Changed` fires repeatedly during a write; `ChangesDoneHint` follows once
/// the writer is done, so only the latter counts.
fn is_pins_change(event: gio::FileMonitorEvent) -> bool {
    matches!(
        event,
        gio::FileMonitorEvent::ChangesDoneHint
            | gio::FileMonitorEvent::Created
            | gio::FileMonitorEvent::Deleted
            | gio::FileMonitorEvent::Renamed
            | gio::FileMonitorEvent::MovedIn
            | gio::FileMonitorEvent::MovedOut
    )
}

#[cfg(test)]
mod tests {
    use super::{is_pins_change, watch_pins_file};
    use gtk::gio::FileMonitorEvent;
    use gtk::glib;
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    #[test]
    fn completed_writes_and_replacements_count_as_changes() {
        for event in [
            FileMonitorEvent::ChangesDoneHint,
            FileMonitorEvent::Created,
            FileMonitorEvent::Deleted,
            FileMonitorEvent::Renamed,
            FileMonitorEvent::MovedIn,
            FileMonitorEvent::MovedOut,
        ] {
            assert!(is_pins_change(event), "{event:?}");
        }
    }

    #[test]
    fn partial_writes_and_metadata_changes_are_ignored() {
        for event in [
            FileMonitorEvent::Changed,
            FileMonitorEvent::AttributeChanged,
            FileMonitorEvent::PreUnmount,
            FileMonitorEvent::Unmounted,
        ] {
            assert!(!is_pins_change(event), "{event:?}");
        }
    }

    #[test]
    fn writing_the_pins_file_notifies() {
        let dir = std::env::temp_dir().join(format!("unitpin-pins-monitor-{}", std::process::id()));
        let path = dir.join("nested").join("pins");
        let context = glib::MainContext::new();

        context
            .with_thread_default(|| {
                let changes = Rc::new(Cell::new(0));
                let counted = Rc::clone(&changes);
                let _monitor =
                    watch_pins_file(&path, move || counted.set(counted.get() + 1)).unwrap();

                std::fs::write(&path, "user onedrive.service active\n").unwrap();

                let deadline = Instant::now() + Duration::from_secs(5);
                while changes.get() == 0 {
                    assert!(Instant::now() < deadline, "no change notification");
                    context.iteration(false);
                    std::thread::sleep(Duration::from_millis(5));
                }
            })
            .unwrap();

        let _ = std::fs::remove_dir_all(dir);
    }
}
