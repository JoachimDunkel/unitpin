use crate::domain::{ExpectedState, UnitState};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Health {
    Ok,
    Warning,
    Error,
    Unknown,
}

pub fn classify_health(expected: &ExpectedState, actual: &UnitState) -> Health {
    match (expected, actual) {
        (ExpectedState::Active, UnitState::Active) => Health::Ok,
        (ExpectedState::Active, UnitState::Failed) => Health::Error,
        (ExpectedState::Active, UnitState::Unknown(_)) => Health::Unknown,
        (ExpectedState::Active, _) => Health::Warning,
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_health, Health};
    use crate::domain::{ExpectedState, UnitState};

    #[test]
    fn active_unit_matches_active_expectation() {
        let health = classify_health(&ExpectedState::Active, &UnitState::Active);

        assert_eq!(health, Health::Ok);
    }

    #[test]
    fn failed_unit_is_error() {
        let health = classify_health(&ExpectedState::Active, &UnitState::Failed);

        assert_eq!(health, Health::Error);
    }

    #[test]
    fn inactive_unit_is_warning_when_active_is_expected() {
        let health = classify_health(&ExpectedState::Active, &UnitState::Inactive);

        assert_eq!(health, Health::Warning);
    }
}
