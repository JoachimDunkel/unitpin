use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// Which views a refresh has to update. Ordered so that merging two requests
/// keeps the wider one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum RefreshTarget {
    Tray,
    TrayAndWindow,
}

impl RefreshTarget {
    pub fn includes_window(self) -> bool {
        self == Self::TrayAndWindow
    }
}

/// Coalesces refresh requests until the scheduled refresh runs.
#[derive(Debug, Default)]
struct PendingRefresh {
    target: Option<RefreshTarget>,
}

impl PendingRefresh {
    /// Records a request; returns `true` when no refresh was pending yet, so
    /// the caller has to schedule one.
    fn request(&mut self, target: RefreshTarget) -> bool {
        let was_idle = self.target.is_none();
        self.target = self.target.max(Some(target));
        was_idle
    }

    fn take(&mut self) -> Option<RefreshTarget> {
        self.target.take()
    }
}

/// Debounces refresh requests on the GLib main loop: a burst of requests within
/// `delay` results in a single call of `on_refresh` with the merged target.
pub struct RefreshScheduler {
    pending: Rc<RefCell<PendingRefresh>>,
    delay: Duration,
    on_refresh: Rc<dyn Fn(RefreshTarget)>,
}

impl RefreshScheduler {
    pub fn new(delay: Duration, on_refresh: impl Fn(RefreshTarget) + 'static) -> Self {
        Self {
            pending: Rc::default(),
            delay,
            on_refresh: Rc::new(on_refresh),
        }
    }

    pub fn request(&self, target: RefreshTarget) {
        if !self.pending.borrow_mut().request(target) {
            return;
        }

        let pending = Rc::clone(&self.pending);
        let on_refresh = Rc::clone(&self.on_refresh);

        glib::timeout_add_local_once(self.delay, move || {
            let target = pending.borrow_mut().take();

            if let Some(target) = target {
                on_refresh(target);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{PendingRefresh, RefreshScheduler, RefreshTarget};
    use gtk::glib;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    #[test]
    fn scheduler_runs_one_merged_refresh_per_burst() {
        // `timeout_add_local_once` attaches to the global default context, as
        // in the app; this is the only test that touches it.
        let context = glib::MainContext::default();
        let _owner = context.acquire().unwrap();
        let calls = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&calls);
        let scheduler = RefreshScheduler::new(Duration::from_millis(10), move |target| {
            recorded.borrow_mut().push(target)
        });

        scheduler.request(RefreshTarget::Tray);
        scheduler.request(RefreshTarget::TrayAndWindow);
        scheduler.request(RefreshTarget::Tray);
        iterate_until(&context, || !calls.borrow().is_empty());

        scheduler.request(RefreshTarget::Tray);
        iterate_until(&context, || calls.borrow().len() == 2);

        assert_eq!(
            *calls.borrow(),
            vec![RefreshTarget::TrayAndWindow, RefreshTarget::Tray]
        );
    }

    fn iterate_until(context: &glib::MainContext, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);

        while !done() {
            assert!(Instant::now() < deadline, "refresh did not run in time");
            context.iteration(false);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn first_request_needs_scheduling() {
        let mut pending = PendingRefresh::default();

        assert!(pending.request(RefreshTarget::Tray));
    }

    #[test]
    fn requests_while_pending_are_coalesced() {
        let mut pending = PendingRefresh::default();

        pending.request(RefreshTarget::Tray);

        assert!(!pending.request(RefreshTarget::Tray));
        assert_eq!(pending.take(), Some(RefreshTarget::Tray));
    }

    #[test]
    fn merged_request_keeps_the_wider_target() {
        let mut pending = PendingRefresh::default();

        pending.request(RefreshTarget::TrayAndWindow);
        pending.request(RefreshTarget::Tray);

        assert_eq!(pending.take(), Some(RefreshTarget::TrayAndWindow));
    }

    #[test]
    fn take_resets_so_the_next_request_schedules_again() {
        let mut pending = PendingRefresh::default();

        pending.request(RefreshTarget::Tray);
        pending.take();

        assert_eq!(pending.take(), None);
        assert!(pending.request(RefreshTarget::Tray));
    }

    #[test]
    fn only_tray_and_window_includes_window() {
        assert!(RefreshTarget::TrayAndWindow.includes_window());
        assert!(!RefreshTarget::Tray.includes_window());
    }
}
