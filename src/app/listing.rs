use crate::domain::{filter_units, sort_units, UnitFilter, UnitRecord, UnitScope};
use crate::systemd::{SystemctlError, SystemctlUnitSource};

pub trait UnitSource {
    fn list_services(&self, scope: UnitScope) -> Result<Vec<UnitRecord>, UnitListError>;
}

impl UnitSource for SystemctlUnitSource {
    fn list_services(&self, scope: UnitScope) -> Result<Vec<UnitRecord>, UnitListError> {
        SystemctlUnitSource::list_services(self, scope).map_err(UnitListError::Systemctl)
    }
}

pub fn list_units(
    source: &impl UnitSource,
    scopes: &[UnitScope],
    filter: &UnitFilter,
) -> Result<Vec<UnitRecord>, UnitListError> {
    let mut units = Vec::new();

    for scope in scopes {
        units.extend(source.list_services(*scope)?);
    }

    let mut filtered = filter_units(&units, filter).cloned().collect::<Vec<_>>();
    sort_units(&mut filtered);

    Ok(filtered)
}

#[derive(Debug)]
pub enum UnitListError {
    Systemctl(SystemctlError),
}

impl std::fmt::Display for UnitListError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Systemctl(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for UnitListError {}

#[cfg(test)]
mod tests {
    use super::{list_units, UnitListError, UnitSource};
    use crate::domain::{UnitFilter, UnitName, UnitRecord, UnitScope, UnitState};
    use std::str::FromStr;

    #[test]
    fn lists_multiple_scopes_and_applies_filter() {
        let source = FakeUnitSource {
            units: vec![
                unit("onedrive.service", UnitScope::User, UnitState::Active),
                unit("ssh.service", UnitScope::System, UnitState::Active),
            ],
        };
        let filter = UnitFilter {
            scope: Some(UnitScope::User),
            ..UnitFilter::default()
        };

        let result = list_units(&source, &[UnitScope::User, UnitScope::System], &filter).unwrap();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name.as_str(), "onedrive.service");
    }

    struct FakeUnitSource {
        units: Vec<UnitRecord>,
    }

    impl UnitSource for FakeUnitSource {
        fn list_services(&self, scope: UnitScope) -> Result<Vec<UnitRecord>, UnitListError> {
            Ok(self
                .units
                .iter()
                .filter(|unit| unit.scope == scope)
                .cloned()
                .collect())
        }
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
