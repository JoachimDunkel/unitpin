use std::fmt;
use std::str::FromStr;

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct UnitName(String);

impl UnitName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_service(&self) -> bool {
        self.0.ends_with(".service")
    }
}

impl FromStr for UnitName {
    type Err = UnitNameError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();

        if trimmed.is_empty() {
            return Err(UnitNameError::Empty);
        }

        if trimmed.chars().any(char::is_whitespace) {
            return Err(UnitNameError::ContainsWhitespace);
        }

        Ok(Self(trimmed.to_owned()))
    }
}

impl fmt::Display for UnitName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnitNameError {
    Empty,
    ContainsWhitespace,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum UnitScope {
    User,
    System,
}

impl UnitScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::System => "system",
        }
    }
}

impl FromStr for UnitScope {
    type Err = UnitScopeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "user" => Ok(Self::User),
            "system" => Ok(Self::System),
            _ => Err(UnitScopeError),
        }
    }
}

impl fmt::Display for UnitScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitScopeError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnitState {
    Active,
    Inactive,
    Failed,
    Activating,
    Deactivating,
    Reloading,
    Unknown(String),
}

impl UnitState {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
            Self::Failed => "failed",
            Self::Activating => "activating",
            Self::Deactivating => "deactivating",
            Self::Reloading => "reloading",
            Self::Unknown(value) => value.as_str(),
        }
    }
}

impl From<&str> for UnitState {
    fn from(value: &str) -> Self {
        match value {
            "active" => Self::Active,
            "inactive" => Self::Inactive,
            "failed" => Self::Failed,
            "activating" => Self::Activating,
            "deactivating" => Self::Deactivating,
            "reloading" => Self::Reloading,
            other => Self::Unknown(other.to_owned()),
        }
    }
}

impl fmt::Display for UnitState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitAction {
    Start,
    Stop,
    Restart,
}

impl UnitAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Stop => "Stop",
            Self::Restart => "Restart",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExpectedState {
    Active,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnitRecord {
    pub name: UnitName,
    pub scope: UnitScope,
    pub load_state: String,
    pub active_state: UnitState,
    pub sub_state: String,
    pub description: String,
}

impl UnitRecord {
    pub fn new(
        name: UnitName,
        scope: UnitScope,
        load_state: impl Into<String>,
        active_state: UnitState,
        sub_state: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            name,
            scope,
            load_state: load_state.into(),
            active_state,
            sub_state: sub_state.into(),
            description: description.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{UnitName, UnitNameError, UnitScope, UnitState};
    use std::str::FromStr;

    #[test]
    fn unit_name_rejects_empty_values() {
        let result = UnitName::from_str(" ");

        assert_eq!(result, Err(UnitNameError::Empty));
    }

    #[test]
    fn unit_name_rejects_whitespace() {
        let result = UnitName::from_str("one drive.service");

        assert_eq!(result, Err(UnitNameError::ContainsWhitespace));
    }

    #[test]
    fn unit_name_trims_valid_values() {
        let name = UnitName::from_str(" onedrive.service ").unwrap();

        assert_eq!(name.as_str(), "onedrive.service");
    }

    #[test]
    fn unit_scope_parses_known_values() {
        assert_eq!(UnitScope::from_str("user").unwrap(), UnitScope::User);
        assert_eq!(UnitScope::from_str("system").unwrap(), UnitScope::System);
    }

    #[test]
    fn unit_state_preserves_unknown_values() {
        let state = UnitState::from("maintenance");

        assert_eq!(state.as_str(), "maintenance");
    }
}
