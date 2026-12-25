#![allow(
    unsafe_code,
    reason = "WebKit asks its delegate, an Objective-C object, where a page may go"
)]

use std::cell::RefCell;

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};
use objc2_web_kit::{
    WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationType, WKWebView,
};

pub(crate) struct Gate {
    inside: String,
    clicked: RefCell<Vec<String>>,
}

#[derive(Debug, PartialEq, Eq)]
enum Way {
    Stay,
    Outside,
    Nowhere,
}

fn way(inside: &str, url: &str, tapped: bool) -> Way {
    let web = ["https://", "http://", "mailto:"];
    if url.starts_with(inside) {
        Way::Stay
    } else if tapped && web.iter().any(|w| url.starts_with(w)) {
        Way::Outside
    } else {
        Way::Nowhere
    }
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and `Guard` doesn't implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Gate]
    pub(crate) struct Guard;

    // SAFETY: NSObject implements it.
    unsafe impl NSObjectProtocol for Guard {}

    // SAFETY: the method has the signature WebKit declares, and calls the handler once.
    unsafe impl WKNavigationDelegate for Guard {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            _: &WKWebView,
            action: &WKNavigationAction,
            answer: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: plain getters, called on the main thread as this class is.
            let (kind, url) = unsafe { (action.navigationType(), action.request().URL()) };
            let url = url.and_then(|u| u.absoluteString());
            let url = url.map_or_else(String::new, |u: Retained<NSString>| u.to_string());
            let gate = self.ivars();
            let went = way(&gate.inside, &url, kind == WKNavigationType::LinkActivated);
            if went == Way::Outside {
                gate.clicked.borrow_mut().push(url);
            }
            answer.call((if went == Way::Stay {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }
    }
);

impl Guard {
    pub(crate) fn new(inside: String, main: MainThreadMarker) -> Retained<Self> {
        let clicked = RefCell::default();
        let this = Self::alloc(main).set_ivars(Gate { inside, clicked });
        // SAFETY: NSObject's `init` takes nothing and returns the object.
        unsafe { msg_send![super(this), init] }
    }

    pub(crate) fn take(&self) -> Vec<String> {
        self.ivars().clicked.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_stays_put_and_only_a_click_leaves_for_the_browser() {
        let ways = [
            ("about:blank", false, Way::Stay),
            ("https://a.example/?secret", false, Way::Nowhere),
            ("https://a.example/", true, Way::Outside),
            ("mailto:sam@a.example", true, Way::Outside),
            ("file:///etc/passwd", true, Way::Nowhere),
            ("javascript:alert(1)", true, Way::Nowhere),
        ];
        for (url, tapped, want) in ways {
            assert_eq!(way("about:", url, tapped), want, "{url}");
        }
        let folder = "file:///tmp/a/";
        assert_eq!(way(folder, "file:///tmp/a/sheet2.html", false), Way::Stay);
        assert_eq!(way(folder, "file:///tmp/b.html", false), Way::Nowhere);
    }
}
