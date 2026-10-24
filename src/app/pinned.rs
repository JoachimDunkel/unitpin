use crate::app::{list_units, UnitListError, UnitSource};
use crate::domain::{pin_statuses, PinnedUnit, PinnedUnitStatus, UnitFilter, UnitScope};

pub fn pinned_statuses(
    pins: &[PinnedUnit],
    source: &impl UnitSource,
) -> Result<Vec<PinnedUnitStatus>, UnitListError> {
    if pins.is_empty() {
        return Ok(Vec::new());
    }

    let filter = UnitFilter {
        services_only: true,
        ..UnitFilter::default()
    };
    let units = list_units(source, &scopes_for_pins(pins), &filter)?;

    Ok(pin_statuses(pins, &units))
}

pub fn scopes_for_pins(pins: &[PinnedUnit]) -> Vec<UnitScope> {
    [UnitScope::User, UnitScope::System]
        .into_iter()
        .filter(|scope| pins.iter().any(|pin| pin.scope == *scope))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{pinned_statuses, scopes_for_pins};
    use crate::app::{UnitListError, UnitSource};
    use crate::domain::{
        ExpectedState, Health, PinnedUnit, UnitName, UnitRecord, UnitScope, UnitState,
    };
    use std::cell::RefCell;
    use std::str::FromStr;

    #[test]
    fn scopes_for_pins_returns_only_needed_scopes() {
        let pins = vec![pin("onedrive.service", UnitScope::User)];

        assert_eq!(scopes_for_pins(&pins), vec![UnitScope::User]);
    }

    #[test]
    fn scopes_for_pins_orders_user_before_system() {
        let pins = vec![
            pin("ssh.service", UnitScope::System),
            pin("onedrive.service", UnitScope::User),
        ];

        assert_eq!(
            scopes_for_pins(&pins),
            vec![UnitScope::User, UnitScope::System]
        );
    }

    #[test]
    fn no_pins_skips_querying_the_source() {
        let source = FakeUnitSource::new(Vec::new());

        let statuses = pinned_statuses(&[], &source).unwrap();

        assert!(statuses.is_empty());
        assert!(source.queried.borrow().is_empty());
    }

    #[test]
    fn queries_only_scopes_of_pinned_units() {
        let source = FakeUnitSource::new(vec![unit(
            "onedrive.service",
            UnitScope::User,
            UnitState::Active,
        )]);

        let statuses =
            pinned_statuses(&[pin("onedrive.service", UnitScope::User)], &source).unwrap();

        assert_eq!(*source.queried.borrow(), vec![UnitScope::User]);
        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].health, Health::Ok);
    }

    #[test]
    fn ignores_non_service_units_with_the_same_name() {
        let source = FakeUnitSource::new(vec![unit(
            "onedrive.timer",
            UnitScope::User,
            UnitState::Active,
        )]);

        let statuses = pinned_statuses(&[pin("onedrive.timer", UnitScope::User)], &source).unwrap();

        assert_eq!(statuses[0].health, Health::Unknown);
    }

    struct FakeUnitSource {
        units: Vec<UnitRecord>,
        queried: RefCell<Vec<UnitScope>>,
    }

    impl FakeUnitSource {
        fn new(units: Vec<UnitRecord>) -> Self {
            Self {
                units,
                queried: RefCell::new(Vec::new()),
            }
        }
    }

    impl UnitSource for FakeUnitSource {
        fn list_services(&self, scope: UnitScope) -> Result<Vec<UnitRecord>, UnitListError> {
            self.queried.borrow_mut().push(scope);

            Ok(self
                .units
                .iter()
                .filter(|unit| unit.scope == scope)
                .cloned()
                .collect())
        }
    }

    fn pin(name: &str, scope: UnitScope) -> PinnedUnit {
        PinnedUnit::new(
            UnitName::from_str(name).unwrap(),
            scope,
            ExpectedState::Active,
        )
    }

    fn unit(name: &str, scope: UnitScope, state: UnitState) -> UnitRecord {
        UnitRecord::new(
            UnitName::from_str(name).unwrap(),
            scope,
            "loaded",
            state,
            "running",
            "",
        )
    }
}
