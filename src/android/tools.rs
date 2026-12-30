//! No arbitrary shell, intents, component names or flags cross this boundary.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Access {
    Read,
    Control,
    Confirm,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", tag = "action", deny_unknown_fields)]
pub enum Operation {
    Inspect,
    Hierarchy,
    Screenshot,
    Apps,
    Tap { x: u32, y: u32 },
    Swipe { x1: u32, y1: u32, x2: u32, y2: u32, ms: u32 },
    Type { text: String },
    Press { button: Button },
    Launch { package: String },
    Stop { package: String },
    Clear { package: String },
    Uninstall { package: String },
    Install { apk: PathBuf },
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Button {
    Home,
    Back,
    Power,
    VolumeUp,
    VolumeDown,
    Recent,
}
impl Operation {
    pub fn access(&self) -> Access {
        match self {
            Self::Inspect | Self::Hierarchy | Self::Screenshot | Self::Apps => Access::Read,
            Self::Tap { .. }
            | Self::Swipe { .. }
            | Self::Type { .. }
            | Self::Press { .. }
            | Self::Launch { .. }
            | Self::Stop { .. } => Access::Control,
            Self::Clear { .. } | Self::Uninstall { .. } | Self::Install { .. } => Access::Confirm,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Launch { package }
            | Self::Stop { package }
            | Self::Clear { package }
            | Self::Uninstall { package } => {
                if package.len() > 255
                    || !package.split('.').all(|s| {
                        s.starts_with(|c: char| c.is_ascii_alphabetic())
                            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    })
                {
                    return Err("Invalid Android package".into());
                }
            }
            Self::Install { apk } => {
                if !apk.is_absolute()
                    || apk.extension().is_none_or(|s| s != "apk")
                    || apk.to_str().is_none_or(|s| s.chars().any(char::is_control))
                {
                    return Err("Choose an absolute APK path".into());
                }
            }
            Self::Swipe { ms, .. } if !(50..=5000).contains(ms) => {
                return Err("Swipe duration must be 50 to 5000 ms".into());
            }
            Self::Type { text } if text.is_empty() || text.len() > 512 => {
                return Err("Type 1 to 512 bytes at once".into());
            }
            _ => {}
        }
        Ok(())
    }
    pub fn execute(&self, session: &Session) -> Result<Value, String> {
        self.validate()?;
        session.verify()?;
        let shell = |args: &[&str]| run(session.command().arg("shell").args(args), None);
        let result = match self {
            Self::Inspect => {
                return Ok(
                    json!({"device":session.phone,"release":shell(&["getprop","ro.build.version.release"])?.trim(),"api":shell(&["getprop","ro.build.version.sdk"])?.trim().parse::<u32>().map_err(|_|"Invalid SDK version")?,"display":shell(&["wm","size"])?.trim()}),
                );
            }
            Self::Hierarchy => return hierarchy(&shell(&["uiautomator", "dump", "/dev/tty"])?),
            Self::Apps => {
                return Ok(
                    json!({"packages":shell(&["pm","list","packages"])?.lines().filter_map(|s|s.strip_prefix("package:")).collect::<Vec<_>>()}),
                );
            }
            Self::Launch { package } => {
                shell(&["monkey", "-p", package, "-c", "android.intent.category.LAUNCHER", "1"])?
            }
            Self::Stop { package } => shell(&["am", "force-stop", package])?,
            Self::Clear { package } => shell(&["pm", "clear", package])?,
            Self::Uninstall { package } => run(session.command().args(["uninstall", package]), None)?,
            Self::Install { apk } => {
                if !apk.symlink_metadata().is_ok_and(|m| m.is_file()) {
                    return Err("Select a regular APK file".into());
                }
                run(session.command().arg("install").arg(apk), None)?
            }
            Self::Press { button } => shell(&[
                "input",
                "keyevent",
                match button {
                    Button::Home => "3",
                    Button::Back => "4",
                    Button::Power => "26",
                    Button::VolumeUp => "24",
                    Button::VolumeDown => "25",
                    Button::Recent => "187",
                },
            ])?,
            Self::Screenshot | Self::Tap { .. } | Self::Swipe { .. } | Self::Type { .. } => {
                return Err("A live Android screen is required".into());
            }
        };
        if self.access() == Access::Confirm && !result.lines().any(|s| s.trim() == "Success") {
            return Err("Android refused the app change".into());
        }
        Ok(json!({"ok":true}))
    }
}
fn hierarchy(xml: &str) -> Result<Value, String> {
    let xml = xml.split_once("</hierarchy>").ok_or("Missing Android hierarchy")?.0;
    let xml = format!("{xml}</hierarchy>");
    let tree = roxmltree::Document::parse_with_options(
        &xml,
        roxmltree::ParsingOptions { nodes_limit: 20000, ..Default::default() },
    )
    .map_err(|_| "Invalid Android hierarchy")?;
    if !tree.root_element().has_tag_name("hierarchy") {
        return Err("Invalid Android hierarchy root".into());
    }
    let nodes = tree.descendants().filter(|n| n.has_tag_name("node")).map(|n| {
        let password = n.attribute("password") == Some("true");
        json!({
            "id": n.id().get(),
            "parent": n.parent().filter(|p| p.has_tag_name("node")).map(|p| p.id().get()),
            "class": n.attribute("class"),
            "resource": n.attribute("resource-id"),
            "text": n.attribute("text").filter(|_| !password),
            "description": n.attribute("content-desc").filter(|_| !password),
            "bounds": n.attribute("bounds"),
            "enabled": n.attribute("enabled") == Some("true"),
            "clickable": n.attribute("clickable") == Some("true"),
            "focused": n.attribute("focused") == Some("true"),
            "password": password
        })
    }).collect::<Vec<_>>();
    Ok(json!({"nodes":nodes}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tools_reject_injection_and_unknown_fields() {
        assert!(Operation::Launch { package: "app;id".into() }.validate().is_err());
        assert!(serde_json::from_value::<Operation>(json!({"action":"tap","x":1,"y":1,"shell":"id"})).is_err());
        assert_eq!(Operation::Clear { package: "com.example".into() }.access(), Access::Confirm);
    }
    #[test]
    fn semantic_output_redacts_passwords() {
        let v =
            hierarchy(r#"<hierarchy><node text="app"><node password="true" text="secret"/></node></hierarchy>dumped"#)
                .unwrap();
        assert!(!v.to_string().contains("secret"));
        assert_eq!(v["nodes"][1]["parent"], v["nodes"][0]["id"]);
    }
}
