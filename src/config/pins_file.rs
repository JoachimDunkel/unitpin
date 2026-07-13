use crate::domain::{ExpectedState, PinnedUnit, UnitName, UnitScope};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FilePinStore {
    path: PathBuf,
}

impl FilePinStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default() -> Result<Self, PinStoreError> {
        Ok(Self::new(default_pins_path()?))
    }

    pub fn load(&self) -> Result<Vec<PinnedUnit>, PinStoreError> {
        match fs::read_to_string(&self.path) {
            Ok(content) => parse_pins(&content),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(PinStoreError::Io(error)),
        }
    }

    pub fn save(&self, pins: &[PinnedUnit]) -> Result<(), PinStoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(PinStoreError::Io)?;
        }

        fs::write(&self.path, serialize_pins(pins)).map_err(PinStoreError::Io)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

pub fn default_pins_path() -> Result<PathBuf, PinStoreError> {
    if let Some(config_home) = std::env::var_os("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(config_home).join("unitpin").join("pins"));
    }

    let home = std::env::var_os("HOME").ok_or(PinStoreError::MissingHome)?;

    Ok(PathBuf::from(home)
        .join(".config")
        .join("unitpin")
        .join("pins"))
}

pub fn parse_pins(content: &str) -> Result<Vec<PinnedUnit>, PinStoreError> {
    content
        .lines()
        .enumerate()
        .filter_map(|(index, line)| parse_pin_line(index + 1, line).transpose())
        .collect()
}

pub fn serialize_pins(pins: &[PinnedUnit]) -> String {
    let mut content = String::new();

    for pin in pins {
        content.push_str(&format!(
            "{} {} {}\n",
            pin.scope,
            pin.name.as_str(),
            expected_state_value(&pin.expected_state)
        ));
    }

    content
}

fn parse_pin_line(line_number: usize, line: &str) -> Result<Option<PinnedUnit>, PinStoreError> {
    let line = line.trim();

    if line.is_empty() {
        return Ok(None);
    }

    let parts = line.split_whitespace().collect::<Vec<_>>();

    if parts.len() != 3 {
        return Err(PinStoreError::InvalidLine { line_number });
    }

    let scope =
        UnitScope::from_str(parts[0]).map_err(|_| PinStoreError::InvalidScope { line_number })?;
    let name =
        UnitName::from_str(parts[1]).map_err(|_| PinStoreError::InvalidName { line_number })?;
    let expected_state = parse_expected_state(parts[2], line_number)?;

    Ok(Some(PinnedUnit::new(name, scope, expected_state)))
}

fn parse_expected_state(value: &str, line_number: usize) -> Result<ExpectedState, PinStoreError> {
    match value {
        "active" => Ok(ExpectedState::Active),
        _ => Err(PinStoreError::InvalidExpectedState { line_number }),
    }
}

fn expected_state_value(value: &ExpectedState) -> &'static str {
    match value {
        ExpectedState::Active => "active",
    }
}

#[derive(Debug)]
pub enum PinStoreError {
    Io(io::Error),
    MissingHome,
    InvalidLine { line_number: usize },
    InvalidScope { line_number: usize },
    InvalidName { line_number: usize },
    InvalidExpectedState { line_number: usize },
}

impl std::fmt::Display for PinStoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::MissingHome => write!(formatter, "HOME is not set"),
            Self::InvalidLine { line_number } => {
                write!(formatter, "invalid pin config line {line_number}")
            }
            Self::InvalidScope { line_number } => {
                write!(formatter, "invalid pin scope on line {line_number}")
            }
            Self::InvalidName { line_number } => {
                write!(formatter, "invalid unit name on line {line_number}")
            }
            Self::InvalidExpectedState { line_number } => {
                write!(formatter, "invalid expected state on line {line_number}")
            }
        }
    }
}

impl std::error::Error for PinStoreError {}

#[cfg(test)]
mod tests {
    use super::{parse_pins, serialize_pins};
    use crate::domain::{ExpectedState, PinnedUnit, UnitName, UnitScope};
    use std::str::FromStr;

    #[test]
    fn parses_pins() {
        let pins = parse_pins("user onedrive.service active\n").unwrap();

        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].scope, UnitScope::User);
        assert_eq!(pins[0].name.as_str(), "onedrive.service");
        assert_eq!(pins[0].expected_state, ExpectedState::Active);
    }

    #[test]
    fn ignores_empty_lines() {
        let pins = parse_pins("\nuser onedrive.service active\n\n").unwrap();

        assert_eq!(pins.len(), 1);
    }

    #[test]
    fn serializes_pins() {
        let pins = vec![PinnedUnit::new(
            UnitName::from_str("onedrive.service").unwrap(),
            UnitScope::User,
            ExpectedState::Active,
        )];

        assert_eq!(
            serialize_pins(&pins),
            "user onedrive.service active\n".to_owned()
        );
    }
}
