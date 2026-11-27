use tubevault_core::models::BrowserCookie;

#[cfg(target_os = "macos")]
mod macos {
    use super::BrowserCookie;
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{
        NSArray, NSDate, NSDictionary, NSHTTPCookie, NSHTTPCookieDiscard, NSHTTPCookieDomain,
        NSHTTPCookieExpires, NSHTTPCookieName, NSHTTPCookiePath, NSHTTPCookiePropertyKey,
        NSHTTPCookieSecure, NSHTTPCookieValue, NSString,
    };
    use objc2_web_kit::WKWebView;
    use std::sync::mpsc;
    use std::time::Duration;

    fn as_any_object<T: objc2::Message>(obj: &Retained<T>) -> &AnyObject {
        // SAFETY: Any Objective-C object pointer is layout-compatible with AnyObject.
        unsafe { &*(Retained::as_ptr(obj) as *const AnyObject) }
    }

    pub fn inject_cookies_into_wkwebview(
        webview: &tauri::Webview,
        cookies: Vec<BrowserCookie>,
    ) -> Result<usize, String> {
        if cookies.is_empty() {
            return Ok(0);
        }

        let (tx, rx) = mpsc::channel::<Result<usize, String>>();

        webview
            .with_webview(move |platform_webview| {
                // SAFETY: `with_webview` executes on the macOS main thread and returns a valid WKWebView pointer.
                let wk: &WKWebView = unsafe { &*(platform_webview.inner() as *const WKWebView) };
                let cookie_store =
                    unsafe { wk.configuration().websiteDataStore().httpCookieStore() };

                let mut ns_cookies: Vec<Retained<NSHTTPCookie>> = Vec::with_capacity(cookies.len());

                for c in &cookies {
                    let name = NSString::from_str(&c.name);
                    let value = NSString::from_str(&c.value);
                    let domain = NSString::from_str(&c.host);
                    let path_str = if c.path.is_empty() { "/" } else { &c.path };
                    let path = NSString::from_str(path_str);
                    let true_str = NSString::from_str("TRUE");
                    let expires_date = c
                        .expiry_epoch
                        .filter(|&ts| ts > 0)
                        .map(|ts| {
                            // Modern Firefox stores `moz_cookies.expiry` in milliseconds.
                            let secs = if ts > 100_000_000_000 { ts / 1000 } else { ts };
                            NSDate::dateWithTimeIntervalSince1970(secs as f64)
                        });

                    // SAFETY: NSHTTPCookie property keys and values match Foundation requirements.
                    unsafe {
                        let mut keys: Vec<&NSHTTPCookiePropertyKey> = vec![
                            NSHTTPCookieName,
                            NSHTTPCookieValue,
                            NSHTTPCookieDomain,
                            NSHTTPCookiePath,
                        ];
                        let mut vals: Vec<&AnyObject> = vec![
                            as_any_object(&name),
                            as_any_object(&value),
                            as_any_object(&domain),
                            as_any_object(&path),
                        ];

                        if c.is_secure {
                            keys.push(NSHTTPCookieSecure);
                            vals.push(as_any_object(&true_str));
                        }
                        if let Some(ref exp) = expires_date {
                            keys.push(NSHTTPCookieExpires);
                            vals.push(as_any_object(exp));
                        } else {
                            keys.push(NSHTTPCookieDiscard);
                            vals.push(as_any_object(&true_str));
                        }

                        let dict: Retained<NSDictionary<NSHTTPCookiePropertyKey, AnyObject>> =
                            NSDictionary::from_slices(&keys, &vals);
                        if let Some(cookie) = NSHTTPCookie::cookieWithProperties(&dict) {
                            ns_cookies.push(cookie);
                        }
                    }
                }

                let count = ns_cookies.len();
                if count == 0 {
                    let _ = tx.send(Ok(0));
                    return;
                }

                let array = NSArray::from_retained_slice(&ns_cookies);
                let tx_done = tx.clone();
                let completion = RcBlock::new(move || {
                    let _ = tx_done.send(Ok(count));
                });

                // SAFETY: `cookie_store` and `array` are valid main-thread Objective-C objects.
                unsafe {
                    cookie_store.setCookies_completionHandler(&array, Some(&*completion));
                }
            })
            .map_err(|e| format!("WebView-Zugriff fehlgeschlagen: {e}"))?;

        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Timeout beim Setzen der WebView-Cookies".to_string())?
    }

    /// Height of the area at the top of the window that the main WKWebView insets its HTML by
    /// (title bar / safe area). Native sibling webviews are not inset, so they must be shifted down.
    pub fn top_inset(webview: &tauri::Webview) -> f64 {
        let (tx, rx) = mpsc::channel::<f64>();
        let _ = webview.with_webview(move |platform_webview| {
            // SAFETY: runs on the main thread with a valid WKWebView pointer.
            let wk: &WKWebView = unsafe { &*(platform_webview.inner() as *const WKWebView) };
            let inset = wk.window()
                .and_then(|w| {
                    let content_height = w.contentView()?.frame().size.height;
                    Some((content_height - w.contentLayoutRect().size.height).max(0.0))
                })
                .unwrap_or(0.0);
            let _ = tx.send(inset);
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap_or(0.0)
    }

    pub fn go_back(webview: &tauri::Webview) -> Result<(), String> {
        webview
            .with_webview(|platform_webview| {
                // SAFETY: `with_webview` runs on the main thread with a valid WKWebView pointer.
                let wk: &WKWebView = unsafe { &*(platform_webview.inner() as *const WKWebView) };
                unsafe {
                    let _ = wk.goBack();
                }
            })
            .map_err(|e| e.to_string())
    }

    pub fn go_forward(webview: &tauri::Webview) -> Result<(), String> {
        webview
            .with_webview(|platform_webview| {
                // SAFETY: `with_webview` runs on the main thread with a valid WKWebView pointer.
                let wk: &WKWebView = unsafe { &*(platform_webview.inner() as *const WKWebView) };
                unsafe {
                    let _ = wk.goForward();
                }
            })
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "macos")]
pub use macos::{go_back, go_forward, inject_cookies_into_wkwebview, top_inset};

#[cfg(not(target_os = "macos"))]
pub fn inject_cookies_into_wkwebview(
    _webview: &tauri::Webview,
    _cookies: Vec<BrowserCookie>,
) -> Result<usize, String> {
    Ok(0)
}

#[cfg(not(target_os = "macos"))]
pub fn top_inset(_webview: &tauri::Webview) -> f64 {
    0.0
}

#[cfg(not(target_os = "macos"))]
pub fn go_back(webview: &tauri::Webview) -> Result<(), String> {
    webview
        .eval("window.history.back()")
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn go_forward(webview: &tauri::Webview) -> Result<(), String> {
    webview
        .eval("window.history.forward()")
        .map_err(|e| e.to_string())
}
