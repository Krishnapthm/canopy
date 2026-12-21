//! The system keychain, for API brain keys. A key is never in config.toml, an argument list, a
//! log or a file of Canopy's: it is stored by the operating system under service `canopy` and
//! the brain profile's name, and read only while a request is being made.
//!
//! macOS: a generic password in the login keychain (security-framework). Linux: the Secret
//! Service over D-Bus (GNOME Keyring, KWallet), with a plain session. Windows: not supported yet.

/// The service every Canopy secret is stored under.
pub const SERVICE: &str = "canopy";

/// The Secret Service attributes that identify one key.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn attributes(account: &str) -> [(&'static str, String); 2] {
    [("service", SERVICE.to_owned()), ("account", account.to_owned())]
}

/// The key stored for `account` (the brain profile's name). `Ok(None)`: none is set.
pub fn get(account: &str) -> Result<Option<String>, String> { os::get(account) }

/// Stores `key` for `account`, replacing an earlier one.
pub fn set(account: &str, key: &str) -> Result<(), String> {
    if key.trim().is_empty() { return Err("the API key is empty".into()); }
    if key.trim().chars().any(char::is_control) { return Err("the API key has a line break or control character: paste only the key".into()); }
    os::set(account, key.trim())
}

/// Deletes the key of `account`. Not having one is not an error.
pub fn remove(account: &str) -> Result<(), String> { os::remove(account) }

#[cfg(target_os = "macos")]
mod os {
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

    /// errSecItemNotFound: nothing is stored under that name.
    const NOT_FOUND: i32 = -25300;

    fn fail(e: security_framework::base::Error) -> String { format!("the keychain refused: {e}") }

    pub fn get(account: &str) -> Result<Option<String>, String> {
        match get_generic_password(super::SERVICE, account) {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(e) if e.code() == NOT_FOUND => Ok(None),
            Err(e) => Err(fail(e)),
        }
    }

    pub fn set(account: &str, key: &str) -> Result<(), String> {
        set_generic_password(super::SERVICE, account, key.as_bytes()).map_err(fail)
    }

    pub fn remove(account: &str) -> Result<(), String> {
        match delete_generic_password(super::SERVICE, account) {
            Err(e) if e.code() != NOT_FOUND => Err(fail(e)),
            _ => Ok(()),
        }
    }
}

#[cfg(target_os = "linux")]
mod os {
    use std::collections::HashMap;
    use zbus::blocking::Connection;
    use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

    const BUS: &str = "org.freedesktop.secrets";
    const SERVICE_PATH: &str = "/org/freedesktop/secrets";
    const DEFAULT_COLLECTION: &str = "/org/freedesktop/secrets/aliases/default";
    const NO_PROMPT: &str = "/";

    /// A plain session with the Secret Service (the secret crosses the session bus unencrypted,
    /// as it does for every client that does not negotiate a key; the bus is private to the user).
    struct Session { conn: Connection, path: OwnedObjectPath }

    fn fail(e: impl std::fmt::Display) -> String {
        format!("the Secret Service (your keyring) refused: {e}. Is GNOME Keyring or KWallet running and unlocked?")
    }

    fn open() -> Result<Session, String> {
        let conn = Connection::session().map_err(fail)?;
        let (_, path): (OwnedValue, OwnedObjectPath) = conn
            .call_method(Some(BUS), SERVICE_PATH, Some("org.freedesktop.Secret.Service"), "OpenSession", &("plain", Value::from("")))
            .and_then(|m| m.body().deserialize()).map_err(fail)?;
        Ok(Session { conn, path })
    }

    impl Session {
        fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(&self, path: &str, iface: &str, method: &str, body: &B) -> Result<zbus::message::Message, String> {
            self.conn.call_method(Some(BUS), path, Some(iface), method, body).map_err(fail)
        }

        /// The item for `account`, unlocked.
        fn find(&self, account: &str) -> Result<Option<OwnedObjectPath>, String> {
            let attrs: HashMap<String, String> = super::attributes(account).into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
            let reply = self.call(SERVICE_PATH, "org.freedesktop.Secret.Service", "SearchItems", &(attrs,))?;
            let (unlocked, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) = reply.body().deserialize().map_err(fail)?;
            if let Some(item) = unlocked.into_iter().next() { return Ok(Some(item)); }
            let Some(item) = locked.into_iter().next() else { return Ok(None) };
            let reply = self.call(SERVICE_PATH, "org.freedesktop.Secret.Service", "Unlock", &(vec![item.clone()],))?;
            let (done, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = reply.body().deserialize().map_err(fail)?;
            // shortcut: a keyring that needs a prompt to unlock is reported, not driven; unlock it once in Passwords and Keys.
            if prompt.as_str() != NO_PROMPT || done.is_empty() { return Err("your keyring is locked: unlock it (Passwords and Keys) and try again".into()); }
            Ok(Some(item))
        }
    }

    pub fn get(account: &str) -> Result<Option<String>, String> {
        let s = open()?;
        let Some(item) = s.find(account)? else { return Ok(None) };
        let reply = s.call(item.as_str(), "org.freedesktop.Secret.Item", "GetSecret", &(&s.path,))?;
        let (_session, _params, value, _type): (OwnedObjectPath, Vec<u8>, Vec<u8>, String) = reply.body().deserialize().map_err(fail)?;
        Ok(Some(String::from_utf8_lossy(&value).into_owned()))
    }

    pub fn set(account: &str, key: &str) -> Result<(), String> {
        let s = open()?;
        let attrs: HashMap<String, String> = super::attributes(account).into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
        let props: HashMap<&str, Value> = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(format!("Canopy API key for {account}"))),
            ("org.freedesktop.Secret.Item.Attributes", Value::from(attrs)),
        ]);
        let secret = (ObjectPath::try_from(s.path.as_str()).map_err(fail)?, Vec::<u8>::new(), key.as_bytes().to_vec(), "text/plain");
        let reply = s.call(DEFAULT_COLLECTION, "org.freedesktop.Secret.Collection", "CreateItem", &(props, secret, true))?;
        let (_item, prompt): (OwnedObjectPath, OwnedObjectPath) = reply.body().deserialize().map_err(fail)?;
        if prompt.as_str() != NO_PROMPT { return Err("your keyring is locked: unlock it (Passwords and Keys) and try again".into()); }
        Ok(())
    }

    pub fn remove(account: &str) -> Result<(), String> {
        let s = open()?;
        if let Some(item) = s.find(account)? { s.call(item.as_str(), "org.freedesktop.Secret.Item", "Delete", &())?; }
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod os {
    fn no() -> String { "API keys are not supported on this system yet: use a local endpoint, which needs none".into() }
    pub fn get(_: &str) -> Result<Option<String>, String> { Err(no()) }
    pub fn set(_: &str, _: &str) -> Result<(), String> { Err(no()) }
    pub fn remove(_: &str) -> Result<(), String> { Err(no()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_found_by_service_and_profile_name() {
        assert_eq!(attributes("claude-api"), [("service", "canopy".to_owned()), ("account", "claude-api".to_owned())]);
    }

    #[test]
    fn a_key_with_a_line_break_is_refused() {
        assert!(set("p", "sk-1\nheader: x").unwrap_err().contains("line break"));
    }

    #[test]
    fn an_empty_key_is_refused_before_the_keychain_is_touched() {
        assert!(set("p", "  \n").unwrap_err().contains("empty"));
    }
}
