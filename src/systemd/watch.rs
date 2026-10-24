//! Push notifications for unit state changes via the systemd D-Bus API.
//!
//! The watcher only tells the caller *that* a service changed. It never reads
//! unit state from D-Bus: `systemctl` stays the single source of truth, which
//! keeps this module a small, replaceable trigger.

use crate::domain::UnitScope;
use std::thread;
use std::time::{Duration, Instant};
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::MatchRule;

const SYSTEMD_NAME: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const SYSTEMD_MANAGER: &str = "org.freedesktop.systemd1.Manager";
const SYSTEMD_UNIT: &str = "org.freedesktop.systemd1.Unit";
const UNIT_PATH_PREFIX: &str = "/org/freedesktop/systemd1/unit";
/// Object paths escape every non-alphanumeric byte, so `.service` becomes this.
const ESCAPED_SERVICE_SUFFIX: &str = "_2eservice";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const PROPERTIES_CHANGED: &str = "PropertiesChanged";
const BUS_NAME: &str = "org.freedesktop.DBus";
const NAME_OWNER_CHANGED: &str = "NameOwnerChanged";

/// A connection that stayed up this long counts as healthy and resets the
/// reconnect backoff.
const HEALTHY_CONNECTION: Duration = Duration::from_secs(30);

/// Starts one background watcher per scope. `on_change` runs on a watcher
/// thread whenever a service's state may have changed, including after every
/// (re)connect, because changes during a disconnect would otherwise be missed.
pub fn spawn_unit_watchers<F>(on_change: F)
where
    F: Fn() + Clone + Send + 'static,
{
    for scope in [UnitScope::User, UnitScope::System] {
        let on_change = on_change.clone();
        let spawned = thread::Builder::new()
            .name(format!("unitpin-watch-{scope}"))
            .spawn(move || watch_forever(scope, &on_change));

        if let Err(error) = spawned {
            eprintln!("cannot start {scope} unit watcher: {error}");
        }
    }
}

fn watch_forever(scope: UnitScope, on_change: &dyn Fn()) {
    let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));

    loop {
        let connected_at = Instant::now();
        let result = watch(scope, on_change);

        if connected_at.elapsed() >= HEALTHY_CONNECTION {
            backoff.reset();
        }

        if backoff.is_first_failure() {
            match result {
                Ok(()) => eprintln!("{scope} unit watcher: bus connection closed, reconnecting"),
                Err(error) => eprintln!("{scope} unit watcher: {error}, retrying in background"),
            }
        }

        thread::sleep(backoff.next_delay());
    }
}

/// Watches until the connection ends. Returns `Ok` when the bus closed it.
fn watch(scope: UnitScope, on_change: &dyn Fn()) -> zbus::Result<()> {
    let connection = match scope {
        UnitScope::User => Connection::session()?,
        UnitScope::System => Connection::system()?,
    };
    // Created before adding the match rules so that no signal can slip through.
    let messages = MessageIterator::from(&connection);
    let bus = DBusProxy::new(&connection)?;

    bus.add_match_rule(unit_properties_rule()?)?;
    bus.add_match_rule(manager_owner_rule()?)?;
    subscribe(&connection)?;
    on_change();

    for message in messages {
        let message = message?;
        let header = message.header();
        let event = classify(
            header.message_type(),
            header.interface().map(|name| name.as_str()),
            header.member().map(|name| name.as_str()),
            header.path().map(|path| path.as_str()),
        );

        match event {
            Some(WatchEvent::ServiceChanged) => on_change(),
            Some(WatchEvent::OwnerChanged) => {
                let (name, _old_owner, new_owner) =
                    message.body().deserialize::<(String, String, String)>()?;

                // A restarted manager forgets its subscribers; subscribe again
                // and catch up on whatever changed in between.
                if manager_restarted(&name, &new_owner) {
                    subscribe(&connection)?;
                    on_change();
                }
            }
            None => {}
        }
    }

    Ok(())
}

/// systemd only emits unit signals while at least one client is subscribed.
fn subscribe(connection: &Connection) -> zbus::Result<()> {
    connection.call_method(
        Some(SYSTEMD_NAME),
        SYSTEMD_PATH,
        Some(SYSTEMD_MANAGER),
        "Subscribe",
        &(),
    )?;

    Ok(())
}

fn unit_properties_rule() -> zbus::Result<MatchRule<'static>> {
    Ok(MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SYSTEMD_NAME)?
        .interface(PROPERTIES)?
        .member(PROPERTIES_CHANGED)?
        .path_namespace(UNIT_PATH_PREFIX)?
        .arg(0, SYSTEMD_UNIT)?
        .build())
}

fn manager_owner_rule() -> zbus::Result<MatchRule<'static>> {
    Ok(MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(BUS_NAME)?
        .interface(BUS_NAME)?
        .member(NAME_OWNER_CHANGED)?
        .arg(0, SYSTEMD_NAME)?
        .build())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WatchEvent {
    ServiceChanged,
    OwnerChanged,
}

/// Maps an incoming message to a watch event. The connection's message stream
/// also carries method replies and any signal other rules let through, so this
/// re-checks what the match rules already narrowed down.
fn classify(
    message_type: Type,
    interface: Option<&str>,
    member: Option<&str>,
    path: Option<&str>,
) -> Option<WatchEvent> {
    if message_type != Type::Signal {
        return None;
    }

    match (interface?, member?) {
        (PROPERTIES, PROPERTIES_CHANGED) if path.is_some_and(is_service_object_path) => {
            Some(WatchEvent::ServiceChanged)
        }
        (BUS_NAME, NAME_OWNER_CHANGED) => Some(WatchEvent::OwnerChanged),
        _ => None,
    }
}

fn is_service_object_path(path: &str) -> bool {
    path.strip_prefix(UNIT_PATH_PREFIX)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(|unit| unit.len() > ESCAPED_SERVICE_SUFFIX.len())
        && path.ends_with(ESCAPED_SERVICE_SUFFIX)
}

fn manager_restarted(name: &str, new_owner: &str) -> bool {
    name == SYSTEMD_NAME && !new_owner.is_empty()
}

/// Exponential reconnect delay, capped at `max`.
#[derive(Debug)]
struct Backoff {
    initial: Duration,
    max: Duration,
    failures: u32,
}

impl Backoff {
    fn new(initial: Duration, max: Duration) -> Self {
        Self {
            initial,
            max,
            failures: 0,
        }
    }

    fn is_first_failure(&self) -> bool {
        self.failures == 0
    }

    fn next_delay(&mut self) -> Duration {
        let delay = self
            .initial
            .saturating_mul(2u32.saturating_pow(self.failures))
            .min(self.max);

        self.failures = self.failures.saturating_add(1);
        delay
    }

    fn reset(&mut self) {
        self.failures = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        classify, is_service_object_path, manager_owner_rule, manager_restarted,
        unit_properties_rule, Backoff, WatchEvent,
    };
    use std::time::Duration;
    use zbus::message::Type;

    #[test]
    fn service_object_paths_are_recognized() {
        assert!(is_service_object_path(
            "/org/freedesktop/systemd1/unit/ssh_2eservice"
        ));
        assert!(is_service_object_path(
            "/org/freedesktop/systemd1/unit/getty_40tty1_2eservice"
        ));
    }

    #[test]
    fn non_service_object_paths_are_ignored() {
        for path in [
            "/org/freedesktop/systemd1/unit/apt_2ddaily_2etimer",
            "/org/freedesktop/systemd1/unit/_2eservice",
            "/org/freedesktop/systemd1/unit",
            "/org/freedesktop/systemd1/job/42",
            "/org/freedesktop/systemd1/unitx/ssh_2eservice",
        ] {
            assert!(!is_service_object_path(path), "{path}");
        }
    }

    #[test]
    fn service_property_changes_are_service_events() {
        let event = classify(
            Type::Signal,
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some("/org/freedesktop/systemd1/unit/ssh_2eservice"),
        );

        assert_eq!(event, Some(WatchEvent::ServiceChanged));
    }

    #[test]
    fn property_changes_of_other_units_are_ignored() {
        let event = classify(
            Type::Signal,
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some("/org/freedesktop/systemd1/unit/apt_2ddaily_2etimer"),
        );

        assert_eq!(event, None);
    }

    #[test]
    fn name_owner_changes_are_owner_events() {
        let event = classify(
            Type::Signal,
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
        );

        assert_eq!(event, Some(WatchEvent::OwnerChanged));
    }

    #[test]
    fn method_replies_and_unknown_signals_are_ignored() {
        assert_eq!(classify(Type::MethodReturn, None, None, None), None);
        assert_eq!(
            classify(
                Type::Signal,
                Some("org.freedesktop.systemd1.Manager"),
                Some("JobRemoved"),
                Some("/org/freedesktop/systemd1"),
            ),
            None
        );
    }

    #[test]
    fn manager_restart_requires_systemd_with_a_new_owner() {
        assert!(manager_restarted("org.freedesktop.systemd1", ":1.42"));
        assert!(!manager_restarted("org.freedesktop.systemd1", ""));
        assert!(!manager_restarted("org.example.Other", ":1.42"));
    }

    #[test]
    fn unit_properties_rule_narrows_to_systemd_unit_changes() {
        assert_eq!(
            unit_properties_rule().unwrap().to_string(),
            "type='signal',sender='org.freedesktop.systemd1',\
             interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',\
             path_namespace='/org/freedesktop/systemd1/unit',\
             arg0='org.freedesktop.systemd1.Unit'"
        );
    }

    #[test]
    fn manager_owner_rule_narrows_to_systemd_name() {
        assert_eq!(
            manager_owner_rule().unwrap().to_string(),
            "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',\
             member='NameOwnerChanged',arg0='org.freedesktop.systemd1'"
        );
    }

    #[test]
    fn backoff_doubles_up_to_the_cap() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(5));

        let delays: Vec<_> = (0..5).map(|_| backoff.next_delay().as_secs()).collect();

        assert_eq!(delays, vec![1, 2, 4, 5, 5]);
    }

    #[test]
    fn backoff_reset_starts_over() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));

        backoff.next_delay();
        backoff.next_delay();
        assert!(!backoff.is_first_failure());

        backoff.reset();

        assert!(backoff.is_first_failure());
        assert_eq!(backoff.next_delay(), Duration::from_secs(1));
    }

    #[test]
    fn backoff_does_not_overflow_after_many_failures() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));

        for _ in 0..100 {
            backoff.next_delay();
        }

        assert_eq!(backoff.next_delay(), Duration::from_secs(60));
    }
}
