use crate::domain::{Health, UnitState};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StatusPresentation {
    pub css_class: &'static str,
    pub icon_name: &'static str,
    pub tooltip: &'static str,
}

pub const STATUS_CSS: &str = "
.status-dot {
    font-size: 18px;
    font-weight: 700;
}

.status-active {
    color: #2da44e;
}

.status-inactive {
    color: #bf8700;
}

.status-failed {
    color: #cf222e;
}

.status-transition {
    color: #0969da;
}

.status-unknown {
    color: #6e7781;
}
";

pub fn unit_state_presentation(state: &UnitState) -> StatusPresentation {
    match state {
        UnitState::Active => StatusPresentation {
            css_class: "status-active",
            icon_name: "media-record-symbolic",
            tooltip: "Active",
        },
        UnitState::Inactive => StatusPresentation {
            css_class: "status-inactive",
            icon_name: "media-playback-pause-symbolic",
            tooltip: "Inactive",
        },
        UnitState::Failed => StatusPresentation {
            css_class: "status-failed",
            icon_name: "dialog-error-symbolic",
            tooltip: "Failed",
        },
        UnitState::Activating => StatusPresentation {
            css_class: "status-transition",
            icon_name: "view-refresh-symbolic",
            tooltip: "Activating",
        },
        UnitState::Deactivating => StatusPresentation {
            css_class: "status-transition",
            icon_name: "process-stop-symbolic",
            tooltip: "Deactivating",
        },
        UnitState::Reloading => StatusPresentation {
            css_class: "status-transition",
            icon_name: "view-refresh-symbolic",
            tooltip: "Reloading",
        },
        UnitState::Unknown(_) => StatusPresentation {
            css_class: "status-unknown",
            icon_name: "dialog-question-symbolic",
            tooltip: "Unknown",
        },
    }
}

pub fn health_presentation(health: Health) -> StatusPresentation {
    match health {
        Health::Ok => StatusPresentation {
            css_class: "status-active",
            icon_name: "media-record-symbolic",
            tooltip: "OK",
        },
        Health::Warning => StatusPresentation {
            css_class: "status-inactive",
            icon_name: "dialog-warning-symbolic",
            tooltip: "Warning",
        },
        Health::Error => StatusPresentation {
            css_class: "status-failed",
            icon_name: "dialog-error-symbolic",
            tooltip: "Error",
        },
        Health::Unknown => StatusPresentation {
            css_class: "status-unknown",
            icon_name: "dialog-question-symbolic",
            tooltip: "Unknown",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{health_presentation, unit_state_presentation};
    use crate::domain::{Health, UnitState};

    #[test]
    fn unit_state_presentation_distinguishes_inactive_and_failed() {
        assert_eq!(
            unit_state_presentation(&UnitState::Inactive).css_class,
            "status-inactive"
        );
        assert_eq!(
            unit_state_presentation(&UnitState::Failed).css_class,
            "status-failed"
        );
    }

    #[test]
    fn active_unit_uses_dot_icon() {
        assert_eq!(
            unit_state_presentation(&UnitState::Active).icon_name,
            "media-record-symbolic"
        );
    }

    #[test]
    fn health_presentation_uses_same_status_classes() {
        assert_eq!(health_presentation(Health::Ok).css_class, "status-active");
        assert_eq!(
            health_presentation(Health::Warning).css_class,
            "status-inactive"
        );
        assert_eq!(
            health_presentation(Health::Error).css_class,
            "status-failed"
        );
        assert_eq!(
            health_presentation(Health::Unknown).css_class,
            "status-unknown"
        );
    }
}
