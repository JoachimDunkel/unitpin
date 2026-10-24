use crate::desktop::{DesktopCommand, DesktopSender};
use crate::domain::{Health, PinnedUnitStatus, UnitAction, UnitName, UnitScope, UnitState};
use crate::systemd::SystemctlUnitSource;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{StandardItem, SubMenu};
use ksni::Icon;
use std::cell::RefCell;

/// The pinned unit statuses the tray renders, or the error that prevented
/// loading them.
pub type TrayStatuses = Result<Vec<PinnedUnitStatus>, String>;

pub struct IndicatorController {
    handle: Handle<UnitPinTray>,
    shown: RefCell<LastShown>,
}

impl IndicatorController {
    /// Hands new statuses to the tray. The tray service is only woken up when
    /// they differ from what it already shows.
    pub fn show(&self, statuses: TrayStatuses) {
        if !self.shown.borrow_mut().record(&statuses) {
            return;
        }

        let _ = self.handle.update(|tray| tray.statuses = statuses);
    }
}

pub fn spawn(sender: DesktopSender, statuses: TrayStatuses) -> Result<IndicatorController, String> {
    let shown = RefCell::new(LastShown::new(statuses.clone()));
    let handle = UnitPinTray::new(sender, statuses)
        .assume_sni_available(true)
        .spawn()
        .map_err(|error| format!("{error:?}"))?;

    Ok(IndicatorController { handle, shown })
}

#[derive(Debug)]
struct LastShown(TrayStatuses);

impl LastShown {
    fn new(statuses: TrayStatuses) -> Self {
        Self(statuses)
    }

    /// Remembers `statuses`; returns `true` when they differ from the last ones.
    fn record(&mut self, statuses: &TrayStatuses) -> bool {
        if &self.0 == statuses {
            return false;
        }

        self.0 = statuses.clone();
        true
    }
}

/// Tray state lives on the ksni service thread. It only renders the cached
/// `statuses`; loading them is the desktop's job, so menu and icon requests
/// from the tray host never spawn `systemctl`.
#[derive(Clone, Debug)]
pub struct UnitPinTray {
    statuses: TrayStatuses,
    source: SystemctlUnitSource,
    sender: DesktopSender,
}

impl UnitPinTray {
    fn new(sender: DesktopSender, statuses: TrayStatuses) -> Self {
        Self {
            statuses,
            source: SystemctlUnitSource::default(),
            sender,
        }
    }
}

impl ksni::Tray for UnitPinTray {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "unitpin".to_owned()
    }

    fn title(&self) -> String {
        "UnitPin".to_owned()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![health_icon(tray_icon_health(&self.statuses))]
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let mut items = pinned_menu_items(&self.statuses);
        let open_sender = self.sender.clone();
        let quit_sender = self.sender.clone();

        items.push(ksni::MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Services".to_owned(),
                icon_name: "preferences-system-symbolic".to_owned(),
                activate: Box::new(move |_| {
                    open_sender.send(DesktopCommand::ShowWindow);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(ksni::MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Quit".to_owned(),
                icon_name: "application-exit-symbolic".to_owned(),
                activate: Box::new(move |_| {
                    quit_sender.send(DesktopCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        );

        items
    }
}

fn pinned_menu_items(statuses: &TrayStatuses) -> Vec<ksni::MenuItem<UnitPinTray>> {
    match statuses {
        Ok(statuses) if statuses.is_empty() => {
            vec![disabled_item("No pinned services", "list-add-symbolic")]
        }
        Ok(statuses) => statuses.iter().map(service_menu_item).collect(),
        Err(error) => vec![disabled_item(error, "dialog-error-symbolic")],
    }
}

fn service_menu_item(status: &PinnedUnitStatus) -> ksni::MenuItem<UnitPinTray> {
    let label = status_label(status);
    let icon = health_menu_icon_name(status.health);
    let scope = status.pin.scope;
    let primary_action = primary_action(status);
    let name = status.pin.name.clone();

    SubMenu {
        label,
        icon_name: icon.to_owned(),
        submenu: vec![
            action_item(primary_action, scope, name.clone()),
            action_item(UnitAction::Stop, scope, name),
        ],
        ..Default::default()
    }
    .into()
}

fn action_item(
    action: UnitAction,
    scope: UnitScope,
    name: UnitName,
) -> ksni::MenuItem<UnitPinTray> {
    StandardItem {
        label: action.label().to_owned(),
        icon_name: action_icon(action).to_owned(),
        activate: Box::new(move |tray: &mut UnitPinTray| {
            if let Err(error) = tray.source.run_action(scope, &name, action) {
                eprintln!("{error}");
            }

            tray.sender.send(DesktopCommand::UnitsChanged);
        }),
        ..Default::default()
    }
    .into()
}

fn status_label(status: &PinnedUnitStatus) -> String {
    format!(
        "{} {}",
        health_marker(status.health),
        status.pin.name.as_str()
    )
}

fn tray_icon_health(statuses: &TrayStatuses) -> Health {
    let Ok(statuses) = statuses else {
        return Health::Unknown;
    };

    if statuses.is_empty() {
        return Health::Unknown;
    }

    if statuses.iter().any(|status| status.health == Health::Error) {
        return Health::Error;
    }

    if statuses
        .iter()
        .any(|status| status.health == Health::Warning)
    {
        return Health::Warning;
    }

    if statuses
        .iter()
        .any(|status| status.health == Health::Unknown)
    {
        return Health::Unknown;
    }

    Health::Ok
}

fn disabled_item(label: &str, icon_name: &str) -> ksni::MenuItem<UnitPinTray> {
    StandardItem {
        label: label.to_owned(),
        enabled: false,
        icon_name: icon_name.to_owned(),
        ..Default::default()
    }
    .into()
}

fn action_icon(action: UnitAction) -> &'static str {
    match action {
        UnitAction::Start => "media-playback-start-symbolic",
        UnitAction::Stop => "media-playback-stop-symbolic",
        UnitAction::Restart => "view-refresh-symbolic",
    }
}

fn primary_action(status: &PinnedUnitStatus) -> UnitAction {
    match status.unit.as_ref().map(|unit| &unit.active_state) {
        Some(UnitState::Active) => UnitAction::Restart,
        _ => UnitAction::Start,
    }
}

fn health_icon(health: Health) -> Icon {
    let (red, green, blue) = health_color(health);
    let size = 32;
    let center = 15.5;
    let head_radius = 10.0;
    let outline_radius = 12.0;
    let mut data = Vec::with_capacity(size * size * 4);

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            let fill = distance <= head_radius
                || (y >= 15 && y <= 25 && (13..=18).contains(&x))
                || (y >= 23 && y <= 30 && dx.abs() <= (30 - y) as f32 * 0.55 + 1.0);
            let outline = distance <= outline_radius
                || (y >= 14 && y <= 26 && (11..=20).contains(&x))
                || (y >= 22 && y <= 31 && dx.abs() <= (31 - y) as f32 * 0.65 + 2.0);
            let center_hole = distance <= 3.4;
            let (alpha, r, g, b) = if center_hole {
                (255, 246, 248, 250)
            } else if fill {
                (255, red, green, blue)
            } else if outline {
                (255, 32, 32, 32)
            } else {
                (0, 0, 0, 0)
            };

            data.extend([alpha, r, g, b]);
        }
    }

    Icon {
        width: size as i32,
        height: size as i32,
        data,
    }
}

fn health_menu_icon_name(health: Health) -> &'static str {
    match health {
        Health::Ok => "io.github.joachimdunkel.UnitPin.status-ok",
        Health::Warning => "io.github.joachimdunkel.UnitPin.status-warning",
        Health::Error => "io.github.joachimdunkel.UnitPin.status-error",
        Health::Unknown => "io.github.joachimdunkel.UnitPin.status-unknown",
    }
}

fn health_marker(health: Health) -> &'static str {
    match health {
        Health::Ok => "🟢",
        Health::Warning => "🟡",
        Health::Error => "🔴",
        Health::Unknown => "⚪",
    }
}

fn health_color(health: Health) -> (u8, u8, u8) {
    match health {
        Health::Ok => (45, 164, 78),
        Health::Warning => (191, 135, 0),
        Health::Error => (207, 34, 46),
        Health::Unknown => (110, 119, 129),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        health_icon, health_menu_icon_name, pinned_menu_items, primary_action, status_label,
        tray_icon_health, LastShown,
    };
    use crate::domain::{
        ExpectedState, Health, PinnedUnit, PinnedUnitStatus, UnitName, UnitRecord, UnitScope,
        UnitState,
    };
    use std::str::FromStr;

    #[test]
    fn status_label_uses_unit_name_for_missing_unit() {
        let status = PinnedUnitStatus {
            pin: pin("onedrive.service"),
            unit: None,
            health: Health::Unknown,
        };

        assert_eq!(status_label(&status), "⚪ onedrive.service");
    }

    #[test]
    fn tray_icon_uses_worst_pinned_service_health() {
        let all_ok = Ok(vec![
            status("a.service", UnitState::Active, Health::Ok),
            status("b.service", UnitState::Active, Health::Ok),
        ]);
        let warning = Ok(vec![
            status("a.service", UnitState::Inactive, Health::Warning),
            status("b.service", UnitState::Active, Health::Ok),
        ]);
        let error = Ok(vec![
            status("a.service", UnitState::Failed, Health::Error),
            status("b.service", UnitState::Active, Health::Ok),
        ]);

        assert_eq!(tray_icon_health(&all_ok), Health::Ok);
        assert_eq!(tray_icon_health(&warning), Health::Warning);
        assert_eq!(tray_icon_health(&error), Health::Error);
    }

    #[test]
    fn tray_icon_is_unknown_without_pinned_services_or_state() {
        let empty = Ok(Vec::new());
        let unknown = Ok(vec![
            status("a.service", UnitState::Active, Health::Ok),
            status(
                "b.service",
                UnitState::Unknown("missing".into()),
                Health::Unknown,
            ),
        ]);

        assert_eq!(tray_icon_health(&empty), Health::Unknown);
        assert_eq!(tray_icon_health(&unknown), Health::Unknown);
    }

    #[test]
    fn active_unit_primary_action_restarts() {
        let status = status("onedrive.service", UnitState::Active, Health::Ok);

        assert_eq!(primary_action(&status), crate::domain::UnitAction::Restart);
    }

    #[test]
    fn inactive_unit_primary_action_starts() {
        let status = status("onedrive.service", UnitState::Inactive, Health::Warning);

        assert_eq!(primary_action(&status), crate::domain::UnitAction::Start);
    }

    #[test]
    fn health_icon_uses_argb_pixels() {
        let icon = health_icon(Health::Ok);

        assert_eq!(icon.width, 32);
        assert_eq!(icon.height, 32);
        assert_eq!(icon.data.len(), 32 * 32 * 4);
    }

    #[test]
    fn health_menu_icon_name_uses_installed_icon_names() {
        assert_eq!(
            health_menu_icon_name(Health::Error),
            "io.github.joachimdunkel.UnitPin.status-error"
        );
    }

    #[test]
    fn recording_identical_statuses_reports_no_change() {
        let statuses = Ok(vec![status("a.service", UnitState::Active, Health::Ok)]);
        let mut shown = LastShown::new(statuses.clone());

        assert!(!shown.record(&statuses));
    }

    #[test]
    fn recording_different_statuses_reports_change_once() {
        let mut shown =
            LastShown::new(Ok(vec![status("a.service", UnitState::Active, Health::Ok)]));
        let failed = Ok(vec![status("a.service", UnitState::Failed, Health::Error)]);

        assert!(shown.record(&failed));
        assert!(!shown.record(&failed));
    }

    #[test]
    fn recording_an_error_after_statuses_reports_change() {
        let mut shown = LastShown::new(Ok(Vec::new()));

        assert!(shown.record(&Err("systemctl failed".to_owned())));
    }

    #[test]
    fn menu_has_one_item_per_pinned_status() {
        let statuses = Ok(vec![
            status("a.service", UnitState::Active, Health::Ok),
            status("b.service", UnitState::Failed, Health::Error),
        ]);

        assert_eq!(pinned_menu_items(&statuses).len(), 2);
    }

    #[test]
    fn menu_shows_a_placeholder_without_pins_or_on_error() {
        assert_eq!(pinned_menu_items(&Ok(Vec::new())).len(), 1);
        assert_eq!(pinned_menu_items(&Err("boom".to_owned())).len(), 1);
    }

    fn status(name: &str, state: UnitState, health: Health) -> PinnedUnitStatus {
        PinnedUnitStatus {
            pin: pin(name),
            unit: Some(UnitRecord::new(
                UnitName::from_str(name).unwrap(),
                UnitScope::User,
                "loaded",
                state,
                "running",
                "",
            )),
            health,
        }
    }

    fn pin(name: &str) -> PinnedUnit {
        PinnedUnit::new(
            UnitName::from_str(name).unwrap(),
            UnitScope::User,
            ExpectedState::Active,
        )
    }
}
