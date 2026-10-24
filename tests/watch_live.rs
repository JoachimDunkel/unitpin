//! Exercises the unit watcher against the real systemd user manager.
//! Run with `cargo test --test watch_live -- --ignored`.

use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;
use unitpin::systemd::spawn_unit_watchers;

#[test]
#[ignore = "needs a running systemd user session"]
fn user_watcher_reports_external_service_changes() {
    let (changes, received) = mpsc::channel();

    spawn_unit_watchers(move || {
        let _ = changes.send(());
    });

    // Each watcher reports once after connecting; drain those first.
    std::thread::sleep(Duration::from_secs(1));
    while received.try_recv().is_ok() {}

    let unit = format!("unitpin-watch-test-{}", std::process::id());
    let status = Command::new("systemd-run")
        .args([
            "--user",
            "--collect",
            "--quiet",
            "--unit",
            &unit,
            "sleep",
            "1",
        ])
        .status()
        .expect("systemd-run is available");

    assert!(status.success());
    received
        .recv_timeout(Duration::from_secs(5))
        .expect("watcher reports the transient service starting");
}
