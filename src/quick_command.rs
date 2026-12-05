//! Quick command terminals: started headless by defaults/mods/quick-commands,
//! marked with the `canopy.command` label (see docs/wiki/Quick-Commands.md).

/// The display name when `labels` mark a quick command terminal, else None.
/// Falls back to "command" when `canopy.command.name` is missing or empty.
pub fn quick_command(labels: &serde_json::Value) -> Option<&str> {
    labels["canopy.command"].as_str().filter(|s| !s.is_empty())?;
    Some(
        labels["canopy.command.name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("command"),
    )
}

#[cfg(test)]
mod tests {
    use super::quick_command;
    use serde_json::{Value, json};

    /// Reads the display name from a marked terminal.
    #[test]
    fn returns_the_command_name() {
        let labels = json!({"canopy.command":"api","canopy.command.name":"compose up"});
        assert_eq!(quick_command(&labels), Some("compose up"));
    }

    /// Requires a non-empty command ID even if a display name is present.
    #[test]
    fn requires_a_command_id() {
        assert_eq!(quick_command(&json!({"canopy.command.name":"compose up"})), None);
        assert_eq!(quick_command(&json!({"canopy.command":""})), None);
        assert_eq!(quick_command(&Value::Null), None);
    }

    /// Uses a default name when the display label is missing or empty.
    #[test]
    fn falls_back_to_command() {
        assert_eq!(quick_command(&json!({"canopy.command":"api"})), Some("command"));
        assert_eq!(quick_command(&json!({"canopy.command":"api","canopy.command.name":""})), Some("command"));
    }
}
