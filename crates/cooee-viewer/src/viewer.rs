#![allow(
    unsafe_code,
    reason = "AppKit and WebKit are called through objc2, and GPUI takes the view as a pointer"
)]

use std::path::Path;
use std::ptr::NonNull;

use block2::RcBlock;
use gpui::{App, NativeView, Window};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::NSSharingServicePicker;
use objc2_foundation::{NSArray, NSError, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL};
use objc2_web_kit::{
    WKContentRuleList, WKContentRuleListStore, WKWebView, WKWebViewConfiguration,
    WKWebsiteDataStore,
};

use crate::Content;
use crate::guard::Guard;

const OFFLINE: &str = r#"[
    {"trigger":{"url-filter":"^https?:"},"action":{"type":"block"}},
    {"trigger":{"url-filter":"^wss?:"},"action":{"type":"block"}},
    {"trigger":{"url-filter":"^ftp:"},"action":{"type":"block"}}]"#;

const UNSAFE: &str = "<p style='font:14px system-ui;text-align:center;margin-top:40vh'>Cooee couldn’t block the internet for this file, so it isn’t shown.</p>";

/// One page or file on screen. It keeps no cookies, loads nothing from the internet, and a link goes to the browser.
pub struct Viewer {
    view: NativeView,
    web: Retained<WKWebView>,
    guard: Retained<Guard>,
}

fn url(path: &Path, folder: bool) -> Retained<NSURL> {
    NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&path.to_string_lossy()), folder)
}

fn load(web: &WKWebView, content: &Content) {
    // SAFETY: called on the main thread; the page has no base URL, and a file may read only its own folder.
    unsafe {
        match content {
            Content::Page(html) => {
                web.loadHTMLString_baseURL(&NSString::from_str(html), None);
            }
            Content::File { path, folder, .. } => {
                web.loadFileURL_allowingReadAccessToURL(&url(path, false), &url(folder, true));
            }
        }
    }
}

fn load_offline(web: &Retained<WKWebView>, content: Content, main: MainThreadMarker) {
    let shown = web.clone();
    let ready = RcBlock::new(move |rules: *mut WKContentRuleList, _: *mut NSError| {
        // SAFETY: WebKit hands a rule list that lives through the call, or null when it failed.
        if let Some(rules) = unsafe { rules.as_ref() } {
            // SAFETY: WebKit calls this on the main thread, where the view lives.
            unsafe {
                shown
                    .configuration()
                    .userContentController()
                    .addContentRuleList(rules);
            }
            load(&shown, &content);
        } else {
            load(&shown, &Content::Page(UNSAFE.to_owned()));
        }
    });
    // SAFETY: on the main thread, with a name, rules and a handler, none of them null.
    unsafe {
        if let Some(store) = WKContentRuleListStore::defaultStore(main) {
            store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&NSString::from_str("cooee-offline")),
                Some(&NSString::from_str(OFFLINE)),
                Some(&ready),
            );
        }
    }
}

impl Viewer {
    /// Shows `content` in a new view of `window`.
    pub fn new(content: Content, window: &mut Window, cx: &mut App) -> Result<Self, String> {
        let main = MainThreadMarker::new().ok_or("not on the main thread")?;
        let (inside, scripts) = match &content {
            Content::Page(_) => ("about:".to_owned(), false),
            Content::File {
                folder, scripts, ..
            } => {
                let folder = url(folder, true).absoluteString();
                (
                    folder.ok_or("a folder without a URL")?.to_string(),
                    *scripts,
                )
            }
        };
        let guard = Guard::new(inside, main);
        // SAFETY: made and set up on the main thread; the view keeps its delegate weakly, and `Viewer` holds it.
        let web = unsafe {
            let setup = WKWebViewConfiguration::new(main);
            setup.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main));
            setup
                .defaultWebpagePreferences()
                .setAllowsContentJavaScript(scripts);
            let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(400., 400.));
            let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(main), frame, &setup);
            web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*guard)));
            web
        };
        // SAFETY: a live NSView that is in no window yet; GPUI retains it and alone places it.
        let view = unsafe { NativeView::new(NonNull::from(&*web).cast(), window, cx) };
        let view = view.map_err(|e| e.to_string())?;
        load_offline(&web, content, main);
        Ok(Self { view, web, guard })
    }

    /// The view, as an element.
    #[must_use]
    pub fn view(&self) -> NativeView {
        self.view.clone()
    }

    /// The links clicked since the last call, for the browser.
    #[must_use]
    pub fn clicked(&self) -> Vec<String> {
        self.guard.take()
    }

    /// Offers `file` to the Mac's share menu, at the view's top right corner.
    pub fn share(&self, file: &Path) {
        let items = NSArray::from_retained_slice(&[url(file, false)]);
        // SAFETY: a file URL is an item the picker takes.
        let picker = unsafe {
            let items = items.cast_unchecked();
            NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), items)
        };
        let width = self.web.frame().size.width;
        let corner = NSRect::new(NSPoint::new(width - 60., 0.), NSSize::new(36., 1.));
        picker.showRelativeToRect_ofView_preferredEdge(corner, &self.web, NSRectEdge::MinY);
    }
}
