//! Delivers agent alerts through macOS and routes notification clicks to the main window.

use std::cell::OnceCell;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, MainThreadMarker, define_class};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSBundle, NSDictionary, NSError, NSString, ns_string};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNErrorCode, UNErrorDomain, UNMutableNotificationContent,
    UNNotification, UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};
use serde_json::{Value, json};

use crate::mods::{self, Request};
use crate::notice::Jump;

define_class!(
    #[unsafe(super(NSObject))]
    struct NotificationDelegate;

    unsafe impl NSObjectProtocol for NotificationDelegate {}

    unsafe impl UNUserNotificationCenterDelegate for NotificationDelegate {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(
            &self,
            _: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            complete: &DynBlock<dyn Fn()>,
        ) {
            if &*response.actionIdentifier() == unsafe { UNNotificationDefaultActionIdentifier }
                && let Some(jump) = jump(&response.notification().request().content().userInfo())
            {
                mods::request(Request::FocusNotification { jump });
                // The banner carried no words or choice of its own: show them now.
                if let Some(offer) = offer(&response.notification().request().content().userInfo()) {
                    toast(offer);
                }
            }
            complete.call(());
        }

        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _: &UNUserNotificationCenter,
            notification: &UNNotification,
            complete: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            // Canopy can come forward between scheduling and delivery.
            let content = notification.request().content();
            let info = content.userInfo();
            if let Some(jump) = jump(&info) {
                let (command, args) = jump.action();
                toast(offer(&info).unwrap_or_else(|| json!({
                    "title": content.title().to_string(),
                    "body": Some(content.body().to_string()).filter(|body| !body.is_empty()),
                    "level": field(&info, ns_string!("toastLevel")),
                    "action": { "name": command, "args": args },
                })));
            }
            complete.call((UNNotificationPresentationOptions::empty(),));
        }
    }
);

struct Notifications {
    center: Retained<UNUserNotificationCenter>,
    _delegate: Retained<NotificationDelegate>,
    authorization: OnceCell<async_channel::Receiver<()>>,
}
impl gpui::Global for Notifications {}

/// Retain the weakly held delegate from launch so existing notifications can open Canopy.
pub(crate) fn init(cx: &mut gpui::App) {
    let bundle = NSBundle::mainBundle();
    if bundle.bundleIdentifier().as_deref() != Some(ns_string!("dev.canopy.app")) {
        return;
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let delegate: Retained<NotificationDelegate> =
        unsafe { objc2::msg_send![NotificationDelegate::class(), new] };
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    cx.set_global(Notifications {
        center,
        _delegate: delegate,
        authorization: OnceCell::new(),
    });
}

fn field(info: &NSDictionary, key: &NSString) -> Option<String> {
    info.objectForKey(key)?
        .downcast::<NSString>()
        .ok()
        .map(|s| s.to_string())
}

/// Banners delivered before this version carry a terminal address or the original chat marker.
fn jump(info: &NSDictionary) -> Option<Jump> {
    if let Some(target) = field(info, ns_string!("jump")) {
        return serde_json::from_str(&target).ok();
    }
    let address = field(info, ns_string!("address"))?;
    Some(if address == "chat" { Jump::Chat } else { Jump::Terminal(address) })
}

/// The whole notification of a banner that says less than its toast.
fn offer(info: &NSDictionary) -> Option<Value> {
    serde_json::from_str(&field(info, ns_string!("offer"))?).ok()
}

fn toast(notification: Value) {
    mods::request(Request::NotificationToast { notification });
}

fn app_active() -> bool {
    let mtm = MainThreadMarker::new().expect("agent alerts run on the main thread");
    NSApplication::sharedApplication(mtm).isActive()
}

/// Returns false if the app should show its usual toast immediately.
pub(crate) fn post(jump: &Jump, fallback: &Value, cx: &gpui::App) -> bool {
    let Some(native) = cx.try_global::<Notifications>() else {
        return false;
    };
    if app_active() {
        return false;
    }
    let center = native.center.clone();
    let authorized = native
        .authorization
        .get_or_init(|| {
            let (tx, rx) = async_channel::bounded::<()>(1);
            // macOS keeps the user's answer. All alerts wait for the first request to finish.
            let complete = RcBlock::new(move |_: Bool, _: *mut NSError| {
                tx.close();
            });
            center.requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert,
                &complete,
            );
            rx
        })
        .clone();

    // One identifier per destination: a typed notice can replace an earlier banner.
    let target = serde_json::to_string(jump).expect("notification targets are strings");
    let identifier = NSString::from_str(&format!("canopy.alert.{target}"));
    let content = content(&target, fallback);
    let fallback = fallback.clone();
    cx.spawn(async move |_| {
        let _ = authorized.recv().await;
        if app_active() || !crate::settings::get().desktop_notifications {
            toast(fallback);
            return;
        }
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &identifier,
            &content,
            None,
        );
        let complete = RcBlock::new(move |error: *mut NSError| {
            if let Some(error) = unsafe { error.as_ref() } {
                let denied = unsafe { UNErrorDomain } == Some(&*error.domain())
                    && error.code() == UNErrorCode::NotificationsNotAllowed.0;
                let mut fallback = fallback.clone();
                if !denied {
                    fallback["body"] = format!(
                        "macOS couldn't show the notification: {}",
                        error.localizedDescription()
                    )
                    .into();
                }
                toast(fallback);
            }
        });
        center.addNotificationRequest_withCompletionHandler(&request, Some(&complete));
    })
    .detach();
    true
}


fn content(target: &str, fallback: &Value) -> Retained<UNMutableNotificationContent> {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(fallback["title"].as_str().unwrap_or_default()));
    let system = fallback.get("system_body");
    content.setBody(&NSString::from_str(system.unwrap_or(&fallback["body"]).as_str().unwrap_or_default()));
    let target = NSString::from_str(target);
    let toast_level = NSString::from_str(fallback["level"].as_str().unwrap_or_default());
    let offer = NSString::from_str(&if fallback["offer"] == true { fallback.to_string() } else { String::new() });
    let info = NSDictionary::from_slices(
        &[
            ns_string!("jump"),
            ns_string!("toastLevel"),
            ns_string!("offer"),
        ],
        &[&*target, &*toast_level, &*offer],
    );
    // Each value is a property-list string.
    unsafe { content.setUserInfo(info.cast_unchecked()) };
    content
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_content_keeps_the_heading_body_and_typed_destination() {
        for destination in [Jump::Terminal("chat".into()), Jump::Pane("file-1".into()), Jump::Chat] {
            let key = serde_json::to_string(&destination).unwrap();
            let content = content(&key, &json!({"title":"Codex has a question","body":"Which branch?"}));
            assert_eq!(content.title().to_string(), "Codex has a question");
            assert_eq!(content.body().to_string(), "Which branch?");
            assert_eq!(jump(&content.userInfo()), Some(destination));
        }
    }
}
