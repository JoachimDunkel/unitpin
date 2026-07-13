use crate::domain::{UnitRecord, UnitScope, UnitState};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UnitFilter {
    pub query: Option<String>,
    pub scope: Option<UnitScope>,
    pub state: Option<UnitState>,
    pub services_only: bool,
}

pub fn filter_units<'a>(
    units: &'a [UnitRecord],
    filter: &'a UnitFilter,
) -> impl Iterator<Item = &'a UnitRecord> + 'a {
    units
        .iter()
        .filter(move |unit| matches_filter(unit, filter))
}

pub fn sort_units(units: &mut [UnitRecord]) {
    units.sort_by(|left, right| {
        left.scope
            .as_str()
            .cmp(right.scope.as_str())
            .then_with(|| left.name.as_str().cmp(right.name.as_str()))
    });
}

fn matches_filter(unit: &UnitRecord, filter: &UnitFilter) -> bool {
    filter.scope.map_or(true, |scope| unit.scope == scope)
        && filter
            .state
            .as_ref()
            .map_or(true, |state| &unit.active_state == state)
        && (!filter.services_only || unit.name.is_service())
        && filter
            .query
            .as_deref()
            .map_or(true, |query| matches_query(unit, query))
}

fn matches_query(unit: &UnitRecord, query: &str) -> bool {
    let query = query.trim().to_lowercase();

    if query.is_empty() {
        return true;
    }

    unit.name.as_str().to_lowercase().contains(&query)
        || unit.description.to_lowercase().contains(&query)
}

#[cfg(test)]
mod tests {
    use super::{filter_units, sort_units, UnitFilter};
    use crate::domain::{UnitName, UnitRecord, UnitScope, UnitState};
    use std::str::FromStr;

    #[test]
    fn filters_by_query() {
        let units = vec![
            unit(
                "onedrive.service",
                UnitScope::User,
                UnitState::Active,
                "sync files",
            ),
            unit(
                "ssh.service",
                UnitScope::System,
                UnitState::Active,
                "secure shell",
            ),
        ];
        let filter = UnitFilter {
            query: Some("drive".to_owned()),
            ..UnitFilter::default()
        };

        let result: Vec<_> = filter_units(&units, &filter).collect();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name.as_str(), "onedrive.service");
    }

    #[test]
    fn filters_by_scope() {
        let units = vec![
            unit("onedrive.service", UnitScope::User, UnitState::Active, ""),
            unit("ssh.service", UnitScope::System, UnitState::Active, ""),
        ];
        let filter = UnitFilter {
            scope: Some(UnitScope::User),
            ..UnitFilter::default()
        };

        let result: Vec<_> = filter_units(&units, &filter).collect();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].scope, UnitScope::User);
    }

    #[test]
    fn filters_by_state() {
        let units = vec![
            unit("onedrive.service", UnitScope::User, UnitState::Failed, ""),
            unit("ssh.service", UnitScope::System, UnitState::Active, ""),
        ];
        let filter = UnitFilter {
            state: Some(UnitState::Failed),
            ..UnitFilter::default()
        };

        let result: Vec<_> = filter_units(&units, &filter).collect();

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].active_state, UnitState::Failed);
    }

    #[test]
    fn sorts_by_scope_then_name() {
        let mut units = vec![
            unit("z.service", UnitScope::User, UnitState::Active, ""),
            unit("b.service", UnitScope::System, UnitState::Active, ""),
            unit("a.service", UnitScope::System, UnitState::Active, ""),
        ];

        sort_units(&mut units);

        let names: Vec<_> = units.iter().map(|unit| unit.name.as_str()).collect();

        assert_eq!(names, vec!["a.service", "b.service", "z.service"]);
    }

    fn unit(name: &str, scope: UnitScope, state: UnitState, description: &str) -> UnitRecord {
        UnitRecord::new(
            UnitName::from_str(name).unwrap(),
            scope,
            "loaded",
            state,
            "running",
            description,
        )
    }
}
