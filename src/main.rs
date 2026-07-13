use std::env;
use std::process::ExitCode;
use unitpin::app::list_units;
use unitpin::config::FilePinStore;
use unitpin::domain::{
    pin_statuses, remove_pin, upsert_pin, ExpectedState, PinnedUnit, UnitAction, UnitFilter,
    UnitName, UnitScope, UnitState,
};
use unitpin::systemd::SystemctlUnitSource;

fn main() -> ExitCode {
    match run(env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let command = args.first().map(String::as_str).unwrap_or("desktop");

    match command {
        "desktop" => unitpin::desktop::run(),
        "list" => list_command(&args[1..]),
        "pin" => pin_command(&args[1..]),
        "unpin" => unpin_command(&args[1..]),
        "pins" => pins_command(),
        "start" => service_action_command(UnitAction::Start, &args[1..]),
        "stop" => service_action_command(UnitAction::Stop, &args[1..]),
        "restart" => service_action_command(UnitAction::Restart, &args[1..]),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => Err(format!("unknown command: {other}")),
    }
}

fn list_command(args: &[String]) -> Result<(), String> {
    let options = ListOptions::parse(args)?;
    let source = SystemctlUnitSource::default();
    let units = list_units(&source, &options.scopes, &options.filter).map_err(|e| e.to_string())?;

    for unit in units {
        println!(
            "{:<45} {:<6} {:<12} {}",
            unit.name.as_str(),
            unit.scope,
            unit.active_state,
            unit.description
        );
    }

    Ok(())
}

fn pin_command(args: &[String]) -> Result<(), String> {
    let options = PinOptions::parse(args)?;
    let store = FilePinStore::default().map_err(|e| e.to_string())?;
    let pins = store.load().map_err(|e| e.to_string())?;
    let pins = upsert_pin(
        pins,
        PinnedUnit::new(options.name.clone(), options.scope, ExpectedState::Active),
    );

    store.save(&pins).map_err(|e| e.to_string())?;
    println!("pinned {} {}", options.scope, options.name);

    Ok(())
}

fn unpin_command(args: &[String]) -> Result<(), String> {
    let options = PinOptions::parse(args)?;
    let store = FilePinStore::default().map_err(|e| e.to_string())?;
    let pins = store.load().map_err(|e| e.to_string())?;
    let pins = remove_pin(pins, options.scope, &options.name);

    store.save(&pins).map_err(|e| e.to_string())?;
    println!("unpinned {} {}", options.scope, options.name);

    Ok(())
}

fn pins_command() -> Result<(), String> {
    let store = FilePinStore::default().map_err(|e| e.to_string())?;
    let pins = store.load().map_err(|e| e.to_string())?;

    if pins.is_empty() {
        return Ok(());
    }

    let scopes = scopes_for_pins(&pins);
    let source = SystemctlUnitSource::default();
    let filter = UnitFilter {
        services_only: true,
        ..UnitFilter::default()
    };
    let units = list_units(&source, &scopes, &filter).map_err(|e| e.to_string())?;

    for status in pin_statuses(&pins, &units) {
        let state = status
            .unit
            .as_ref()
            .map(|unit| unit.active_state.as_str())
            .unwrap_or("unknown");

        println!(
            "{:<45} {:<6} {:<8} {}",
            status.pin.name.as_str(),
            status.pin.scope,
            state,
            health_label(status.health)
        );
    }

    Ok(())
}

fn service_action_command(action: UnitAction, args: &[String]) -> Result<(), String> {
    let options = PinOptions::parse(args)?;
    let source = SystemctlUnitSource::default();

    source
        .run_action(options.scope, &options.name, action)
        .map_err(|e| e.to_string())?;

    println!("{} {} {}", action.as_str(), options.scope, options.name);

    Ok(())
}

fn print_help() {
    println!("unitpin");
    println!();
    println!("Usage:");
    println!("  unitpin");
    println!("  unitpin list [--scope user|system|both] [--state active|inactive|failed] [query]");
    println!("  unitpin pin --scope user|system UNIT");
    println!("  unitpin unpin --scope user|system UNIT");
    println!("  unitpin pins");
    println!("  unitpin start --scope user|system UNIT");
    println!("  unitpin stop --scope user|system UNIT");
    println!("  unitpin restart --scope user|system UNIT");
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ListOptions {
    scopes: Vec<UnitScope>,
    filter: UnitFilter,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PinOptions {
    scope: UnitScope,
    name: UnitName,
}

impl PinOptions {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut scope = None;
        let mut name = None;
        let mut index = 0;

        while index < args.len() {
            match args[index].as_str() {
                "--scope" => {
                    index += 1;
                    let value = args
                        .get(index)
                        .ok_or_else(|| "--scope requires user or system".to_owned())?;
                    scope = Some(parse_unit_scope(value)?);
                }
                value if value.starts_with("--") => return Err(format!("unknown option: {value}")),
                value => {
                    if name.is_some() {
                        return Err("pin accepts exactly one unit name".to_owned());
                    }

                    name = Some(
                        value
                            .parse::<UnitName>()
                            .map_err(|_| format!("invalid unit name: {value}"))?,
                    );
                }
            }

            index += 1;
        }

        Ok(Self {
            scope: scope.ok_or_else(|| "--scope requires user or system".to_owned())?,
            name: name.ok_or_else(|| "unit name is required".to_owned())?,
        })
    }
}

impl ListOptions {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut scope = None;
        let mut state = None;
        let mut query = Vec::new();
        let mut index = 0;

        while index < args.len() {
            match args[index].as_str() {
                "--scope" => {
                    index += 1;
                    let value = args
                        .get(index)
                        .ok_or_else(|| "--scope requires user, system, or both".to_owned())?;
                    scope = Some(parse_scope_option(value)?);
                }
                "--state" => {
                    index += 1;
                    let value = args
                        .get(index)
                        .ok_or_else(|| "--state requires active, inactive, or failed".to_owned())?;
                    state = Some(parse_state_option(value)?);
                }
                value if value.starts_with("--") => return Err(format!("unknown option: {value}")),
                value => query.push(value.to_owned()),
            }

            index += 1;
        }

        let scopes = match scope {
            Some(ScopeOption::User) => vec![UnitScope::User],
            Some(ScopeOption::System) => vec![UnitScope::System],
            Some(ScopeOption::Both) | None => vec![UnitScope::User, UnitScope::System],
        };
        let query = (!query.is_empty()).then(|| query.join(" "));
        let filter = UnitFilter {
            query,
            state,
            services_only: true,
            ..UnitFilter::default()
        };

        Ok(Self { scopes, filter })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ScopeOption {
    User,
    System,
    Both,
}

fn parse_scope_option(value: &str) -> Result<ScopeOption, String> {
    match value {
        "user" => Ok(ScopeOption::User),
        "system" => Ok(ScopeOption::System),
        "both" => Ok(ScopeOption::Both),
        _ => Err(format!("invalid scope: {value}")),
    }
}

fn parse_unit_scope(value: &str) -> Result<UnitScope, String> {
    match value {
        "user" => Ok(UnitScope::User),
        "system" => Ok(UnitScope::System),
        _ => Err(format!("invalid scope: {value}")),
    }
}

fn parse_state_option(value: &str) -> Result<UnitState, String> {
    match value {
        "active" => Ok(UnitState::Active),
        "inactive" => Ok(UnitState::Inactive),
        "failed" => Ok(UnitState::Failed),
        _ => Err(format!("invalid state: {value}")),
    }
}

fn scopes_for_pins(pins: &[PinnedUnit]) -> Vec<UnitScope> {
    let has_user = pins.iter().any(|pin| pin.scope == UnitScope::User);
    let has_system = pins.iter().any(|pin| pin.scope == UnitScope::System);
    let mut scopes = Vec::new();

    if has_user {
        scopes.push(UnitScope::User);
    }

    if has_system {
        scopes.push(UnitScope::System);
    }

    scopes
}

fn health_label(health: unitpin::domain::Health) -> &'static str {
    match health {
        unitpin::domain::Health::Ok => "ok",
        unitpin::domain::Health::Warning => "warning",
        unitpin::domain::Health::Error => "error",
        unitpin::domain::Health::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::{scopes_for_pins, ListOptions, PinOptions};
    use std::str::FromStr;
    use unitpin::domain::{ExpectedState, PinnedUnit, UnitName};
    use unitpin::domain::{UnitScope, UnitState};

    #[test]
    fn defaults_to_both_scopes() {
        let options = ListOptions::parse(&[]).unwrap();

        assert_eq!(options.scopes, vec![UnitScope::User, UnitScope::System]);
    }

    #[test]
    fn parses_scope_filter() {
        let options = ListOptions::parse(&["--scope".into(), "user".into()]).unwrap();

        assert_eq!(options.scopes, vec![UnitScope::User]);
    }

    #[test]
    fn parses_state_filter() {
        let options = ListOptions::parse(&["--state".into(), "failed".into()]).unwrap();

        assert_eq!(options.filter.state, Some(UnitState::Failed));
    }

    #[test]
    fn parses_query() {
        let options = ListOptions::parse(&["one".into(), "drive".into()]).unwrap();

        assert_eq!(options.filter.query, Some("one drive".to_owned()));
    }

    #[test]
    fn parses_pin_options() {
        let options =
            PinOptions::parse(&["--scope".into(), "user".into(), "onedrive.service".into()])
                .unwrap();

        assert_eq!(options.scope, UnitScope::User);
        assert_eq!(options.name.as_str(), "onedrive.service");
    }

    #[test]
    fn pin_options_require_scope() {
        let result = PinOptions::parse(&["onedrive.service".into()]);

        assert!(result.is_err());
    }

    #[test]
    fn scopes_for_pins_returns_only_needed_scopes() {
        let pins = vec![PinnedUnit::new(
            UnitName::from_str("onedrive.service").unwrap(),
            UnitScope::User,
            ExpectedState::Active,
        )];

        assert_eq!(scopes_for_pins(&pins), vec![UnitScope::User]);
    }
}
