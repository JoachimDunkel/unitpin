use crate::domain::{UnitAction, UnitName, UnitRecord, UnitScope, UnitState};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

#[derive(Clone, Debug)]
pub struct SystemctlUnitSource {
    command: PathBuf,
}

impl Default for SystemctlUnitSource {
    fn default() -> Self {
        Self::new("systemctl")
    }
}

impl SystemctlUnitSource {
    pub fn new(command: impl Into<PathBuf>) -> Self {
        Self {
            command: command.into(),
        }
    }

    pub fn list_services(&self, scope: UnitScope) -> Result<Vec<UnitRecord>, SystemctlError> {
        let output = Command::new(&self.command)
            .args(systemctl_list_args(scope))
            .output()
            .map_err(SystemctlError::Io)?;

        if !output.status.success() {
            return Err(SystemctlError::CommandFailed {
                command: self.command.display().to_string(),
                status: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }

        let stdout = String::from_utf8(output.stdout).map_err(SystemctlError::InvalidUtf8)?;

        Ok(stdout
            .lines()
            .filter_map(|line| parse_list_units_line(scope, line))
            .collect())
    }

    pub fn run_action(
        &self,
        scope: UnitScope,
        name: &UnitName,
        action: UnitAction,
    ) -> Result<(), SystemctlError> {
        let output = Command::new(&self.command)
            .args(systemctl_action_args(scope, name, action))
            .output()
            .map_err(SystemctlError::Io)?;

        if !output.status.success() {
            return Err(SystemctlError::CommandFailed {
                command: self.command.display().to_string(),
                status: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }

        Ok(())
    }

    pub fn command(&self) -> &Path {
        &self.command
    }
}

pub fn systemctl_list_args(scope: UnitScope) -> Vec<OsString> {
    let mut args = Vec::new();

    if scope == UnitScope::User {
        args.push("--user".into());
    }

    args.extend([
        "list-units".into(),
        "--type=service".into(),
        "--all".into(),
        "--plain".into(),
        "--no-legend".into(),
        "--no-pager".into(),
    ]);

    args
}

pub fn systemctl_action_args(
    scope: UnitScope,
    name: &UnitName,
    action: UnitAction,
) -> Vec<OsString> {
    let mut args = Vec::new();

    if scope == UnitScope::User {
        args.push("--user".into());
    }

    args.push(action.as_str().into());
    args.push(name.as_str().into());

    args
}

pub fn parse_list_units_line(scope: UnitScope, line: &str) -> Option<UnitRecord> {
    let line = line.trim();

    if line.is_empty() {
        return None;
    }

    let (unit, load, active, sub, description) = split_list_units_line(line)?;

    let name = UnitName::from_str(unit).ok()?;

    Some(UnitRecord::new(
        name,
        scope,
        load,
        UnitState::from(active),
        sub,
        description,
    ))
}

fn split_list_units_line(line: &str) -> Option<(&str, &str, &str, &str, &str)> {
    let (unit, rest) = take_field(line)?;
    let (load, rest) = take_field(rest)?;
    let (active, rest) = take_field(rest)?;
    let (sub, description) = take_field(rest)?;
    let description = description.trim_start();

    if description.is_empty() {
        return None;
    }

    Some((unit, load, active, sub, description))
}

fn take_field(value: &str) -> Option<(&str, &str)> {
    let value = value.trim_start();
    let end = value.find(char::is_whitespace)?;

    Some((&value[..end], &value[end..]))
}

#[derive(Debug)]
pub enum SystemctlError {
    Io(std::io::Error),
    InvalidUtf8(std::string::FromUtf8Error),
    CommandFailed {
        command: String,
        status: Option<i32>,
        stderr: String,
    },
}

impl std::fmt::Display for SystemctlError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::InvalidUtf8(error) => write!(formatter, "{error}"),
            Self::CommandFailed {
                command,
                status,
                stderr,
            } => {
                write!(formatter, "{command} failed")?;

                if let Some(status) = status {
                    write!(formatter, " with status {status}")?;
                }

                if !stderr.is_empty() {
                    write!(formatter, ": {stderr}")?;
                }

                Ok(())
            }
        }
    }
}

impl std::error::Error for SystemctlError {}

#[cfg(test)]
mod tests {
    use super::{parse_list_units_line, systemctl_action_args, systemctl_list_args};
    use crate::domain::{UnitAction, UnitName, UnitScope, UnitState};
    use std::str::FromStr;

    #[test]
    fn parses_list_units_line() {
        let line = "onedrive.service       loaded active running OneDrive Free Client";

        let unit = parse_list_units_line(UnitScope::User, line).unwrap();

        assert_eq!(unit.name.as_str(), "onedrive.service");
        assert_eq!(unit.scope, UnitScope::User);
        assert_eq!(unit.load_state, "loaded");
        assert_eq!(unit.active_state, UnitState::Active);
        assert_eq!(unit.sub_state, "running");
        assert_eq!(unit.description, "OneDrive Free Client");
    }

    #[test]
    fn skips_blank_lines() {
        assert_eq!(parse_list_units_line(UnitScope::User, " "), None);
    }

    #[test]
    fn skips_incomplete_lines() {
        assert_eq!(
            parse_list_units_line(UnitScope::User, "onedrive.service loaded active"),
            None
        );
    }

    #[test]
    fn user_scope_args_include_user_flag() {
        let args = systemctl_list_args(UnitScope::User);

        assert_eq!(args[0].to_str(), Some("--user"));
    }

    #[test]
    fn system_scope_args_do_not_include_user_flag() {
        let args = systemctl_list_args(UnitScope::System);

        assert_eq!(args[0].to_str(), Some("list-units"));
    }

    #[test]
    fn user_action_args_include_user_flag_action_and_unit() {
        let name = UnitName::from_str("onedrive.service").unwrap();
        let args = systemctl_action_args(UnitScope::User, &name, UnitAction::Restart);
        let args: Vec<_> = args.iter().map(|arg| arg.to_str().unwrap()).collect();

        assert_eq!(args, vec!["--user", "restart", "onedrive.service"]);
    }

    #[test]
    fn system_action_args_do_not_include_user_flag() {
        let name = UnitName::from_str("ssh.service").unwrap();
        let args = systemctl_action_args(UnitScope::System, &name, UnitAction::Start);
        let args: Vec<_> = args.iter().map(|arg| arg.to_str().unwrap()).collect();

        assert_eq!(args, vec!["start", "ssh.service"]);
    }
}
