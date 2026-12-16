//! The window's side of updating: the start-up check, Check for Updates and Update now. The
//! logic (versions, install.sh, where an install may update) is in `crate::update`.

use super::{AppWindow, Level, Toast};
use crate::update::{self, Version};
use gpui::{Context, Window};
use serde_json::{Value, json};

impl AppWindow {
    /// Asks GitHub for the newest release off the UI thread and toasts what it finds. The
    /// start-up check (`manual` false) stays quiet when there is nothing new or the network is
    /// down; the menu item (`manual`) always answers.
    pub(super) fn check_for_update(&mut self, manual: bool, window: &mut Window, cx: &mut Context<Self>) {
        self._tasks.push(cx.spawn_in(window, async move |this, cx| {
            let found = cx.background_executor().spawn(async { update::latest() }).await;
            let _ = this.update_in(cx, |this, window, cx| this.update_found(found, manual, window, cx));
        }));
    }

    fn update_found(&mut self, found: Result<Version, String>, manual: bool, window: &mut Window, cx: &mut Context<Self>) {
        let have = update::current();
        match found {
            Err(error) if manual => self.toast(Toast { title: "Could not check for updates".into(), body: Some(error), level: Level::Error, action: None }, window, cx),
            Err(error) => tracing::info!("update check: {error}"),
            Ok(latest) if latest <= have && manual => self.toast(Toast { title: "Canopy is up to date".into(), body: Some(format!("Version {have}")), level: Level::Info, action: None }, window, cx),
            Ok(latest) if latest <= have => {}
            Ok(latest) => {
                // Without a body long enough to fold, one click on the toast would install.
                let (body, label) = match update::can_update() {
                    Ok(()) => (format!("You have {have}. Update now installs it, then relaunch Canopy to use it."), "Update now"),
                    Err(why) => (format!("You have {have}. This copy cannot update itself: {why}."), "View release"),
                };
                self.open_overlay(crate::mods::new_overlay_id(), json!({"kind":"toast", "notification":{
                    "title": format!("Canopy {latest} is available"), "body": body, "level": "info",
                    "action": {"name": "app.update", "args": {"version": latest.to_string()}, "label": label}}}), window, cx);
            }
        }
    }

    /// `app.update`: installs the newest release when this copy came from install.sh, else opens
    /// its release page. `version` (from the toast) names the page and the result.
    pub(super) fn update_now(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let version = Self::arg(args, "version").and_then(|v| v.parse::<Version>().ok());
        if update::can_update().is_err() {
            crate::links::open(&crate::links::Target::Url(update::release_url(version)));
            return;
        }
        if !update::begin() {
            return self.toast(Toast { title: "Canopy is already updating".into(), body: None, level: Level::Info, action: None }, window, cx);
        }
        self._tasks.push(cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_executor().spawn(async { update::install(false) }).await;
            update::finish();
            let _ = this.update_in(cx, |this, window, cx| {
                let toast = match done {
                    Ok(()) => Toast {
                        title: version.map_or("Canopy updated".into(), |v| format!("Canopy {v} installed")),
                        body: Some("Relaunch Canopy to use it.".into()), level: Level::Success, action: None,
                    },
                    Err(error) => Toast { title: "Could not update Canopy".into(), body: Some(error), level: Level::Error, action: None },
                };
                this.toast(toast, window, cx);
            });
        }));
    }
}
