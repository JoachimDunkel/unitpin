use crate::domain::{classify_health, ExpectedState, Health, UnitName, UnitRecord, UnitScope};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinnedUnit {
    pub name: UnitName,
    pub scope: UnitScope,
    pub expected_state: ExpectedState,
}

impl PinnedUnit {
    pub fn new(name: UnitName, scope: UnitScope, expected_state: ExpectedState) -> Self {
        Self {
            name,
            scope,
            expected_state,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinnedUnitStatus {
    pub pin: PinnedUnit,
    pub unit: Option<UnitRecord>,
    pub health: Health,
}

pub fn upsert_pin(mut pins: Vec<PinnedUnit>, pin: PinnedUnit) -> Vec<PinnedUnit> {
    if let Some(existing) = pins
        .iter_mut()
        .find(|existing| existing.scope == pin.scope && existing.name == pin.name)
    {
        *existing = pin;
    } else {
        pins.push(pin);
    }

    sort_pins(&mut pins);
    pins
}

pub fn is_pinned(pins: &[PinnedUnit], scope: UnitScope, name: &UnitName) -> bool {
    pins.iter()
        .any(|pin| pin.scope == scope && &pin.name == name)
}

pub fn remove_pin(pins: Vec<PinnedUnit>, scope: UnitScope, name: &UnitName) -> Vec<PinnedUnit> {
    pins.into_iter()
        .filter(|pin| !(pin.scope == scope && &pin.name == name))
        .collect()
}

pub fn pin_statuses(pins: &[PinnedUnit], units: &[UnitRecord]) -> Vec<PinnedUnitStatus> {
    pins.iter()
        .map(|pin| {
            let unit = units
                .iter()
                .find(|unit| unit.scope == pin.scope && unit.name == pin.name)
                .cloned();
            let health = unit.as_ref().map_or(Health::Unknown, |unit| {
                classify_health(&pin.expected_state, &unit.active_state)
            });

            PinnedUnitStatus {
                pin: pin.clone(),
                unit,
                health,
            }
        })
        .collect()
}

fn sort_pins(pins: &mut [PinnedUnit]) {
    pins.sort_by(|left, right| {
        left.scope
            .as_str()
            .cmp(right.scope.as_str())
            .then_with(|| left.name.as_str().cmp(right.name.as_str()))
    });
}

#[cfg(test)]
mod tests {
    use super::{pin_statuses, remove_pin, upsert_pin, PinnedUnit};
    use crate::domain::{ExpectedState, Health, UnitName, UnitRecord, UnitScope, UnitState};
    use std::str::FromStr;

    #[test]
    fn upsert_adds_new_pin() {
        let pins = upsert_pin(Vec::new(), pin("onedrive.service", UnitScope::User));

        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].name.as_str(), "onedrive.service");
    }

    #[test]
    fn upsert_replaces_existing_pin() {
        let pins = vec![pin("onedrive.service", UnitScope::User)];
        let pins = upsert_pin(pins, pin("onedrive.service", UnitScope::User));

        assert_eq!(pins.len(), 1);
    }

    #[test]
    fn remove_pin_drops_matching_scope_and_name() {
        let name = UnitName::from_str("onedrive.service").unwrap();
        let pins = vec![
            pin("onedrive.service", UnitScope::User),
            pin("onedrive.service", UnitScope::System),
        ];

        let pins = remove_pin(pins, UnitScope::User, &name);

        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].scope, UnitScope::System);
    }

    #[test]
    fn is_pinned_matches_scope_and_name() {
        let name = UnitName::from_str("onedrive.service").unwrap();
        let pins = vec![pin("onedrive.service", UnitScope::User)];

        assert!(super::is_pinned(&pins, UnitScope::User, &name));
        assert!(!super::is_pinned(&pins, UnitScope::System, &name));
    }

    #[test]
    fn pin_status_maps_found_units_to_health() {
        let pins = vec![pin("onedrive.service", UnitScope::User)];
        let units = vec![unit("onedrive.service", UnitScope::User, UnitState::Active)];

        let statuses = pin_statuses(&pins, &units);

        assert_eq!(statuses[0].health, Health::Ok);
    }

    #[test]
    fn missing_pinned_unit_has_unknown_health() {
        let pins = vec![pin("onedrive.service", UnitScope::User)];

        let statuses = pin_statuses(&pins, &[]);

        assert_eq!(statuses[0].health, Health::Unknown);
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
