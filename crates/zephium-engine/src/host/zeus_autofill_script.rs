//! Generates a document-scoped script for Zeus autofill.
//!
//! The native caller must attest the committed top-level origin, select only
//! credentials for that origin, and execute only in an ordinary persistent
//! human tab. Never register a secret-bearing script for future documents.
//! Save candidates are untrusted input and do not authorize storage.

use std::fmt;

use serde_json::json;
use url::Url;

pub struct AutofillScriptConfig {
    pub origin: String,
    pub passwords_enabled: bool,
    pub contact_enabled: bool,
    pub contact_auto_on_focus: bool,
    pub fixed_email: Option<String>,
    pub fixed_phone: Option<String>,
    pub site_logins: Vec<(String, String)>,
}

impl fmt::Debug for AutofillScriptConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AutofillScriptConfig")
            .field("origin", &self.origin)
            .field("passwords_enabled", &self.passwords_enabled)
            .field("contact_enabled", &self.contact_enabled)
            .field("contact_auto_on_focus", &self.contact_auto_on_focus)
            .finish_non_exhaustive()
    }
}

pub fn build_autofill_script(config: &AutofillScriptConfig) -> Option<String> {
    let (scheme, authority) = config.origin.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || authority.is_empty()
        || authority.starts_with(['/', '?', '#'])
        || config
            .origin
            .contains(|ch: char| ch.is_ascii_control() || ch == '\\')
    {
        return None;
    }
    let url = Url::parse(&config.origin).ok()?;
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let (email, phone) = if config.contact_enabled {
        (
            config
                .fixed_email
                .as_deref()
                .filter(|value| !value.is_empty()),
            config
                .fixed_phone
                .as_deref()
                .filter(|value| !value.is_empty()),
        )
    } else {
        (None, None)
    };
    if !config.passwords_enabled && email.is_none() && phone.is_none() {
        return None;
    }
    let site_logins: Vec<_> = config
        .site_logins
        .iter()
        .filter(|(username, password)| {
            config.passwords_enabled && !username.is_empty() && !password.is_empty()
        })
        .map(|(username, password)| json!({ "username": username, "password": password }))
        .collect();
    let payload = json!({
        "origin": url.origin().ascii_serialization(),
        "passwordsEnabled": config.passwords_enabled,
        "contactAutoOnFocus": config.contact_auto_on_focus,
        "email": email,
        "phone": phone,
        "siteLogins": site_logins,
    });
    // Keep the payload valid even if a caller embeds the script in HTML.
    let payload = payload.to_string().replace('<', "\\u003c");
    Some(format!("{SCRIPT}({payload});"))
}

const SCRIPT: &str = r#"
((config) => {
    function isBoundDocument() {
        return window === window.top &&
            (location.protocol === "http:" || location.protocol === "https:") &&
            location.origin === config.origin;
    }
    if (!isBoundDocument()) return;

    const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    const formElements = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, "elements").get;

    function isVisibleFillableInput(el) {
        if (!(el instanceof HTMLInputElement) || el.ownerDocument !== document ||
            !el.isConnected || el.disabled || el.matches(":disabled") ||
            el.readOnly || el.type === "hidden") return false;
        for (let node = el; node; node = node.parentElement) {
            const style = getComputedStyle(node);
            if (node.hidden || node.inert || style.display === "none" ||
                style.visibility === "hidden" || style.visibility === "collapse" ||
                style.opacity === "0" || style.contentVisibility === "hidden") return false;
        }
        const rect = el.getBoundingClientRect();
        return rect.width >= 8 && rect.height >= 8 && rect.right > 0 && rect.bottom > 0 &&
            rect.left < window.innerWidth && rect.top < window.innerHeight;
    }

    function classify(el) {
        if (el.type === "password") return "password";
        if (el.type === "email") return "email";
        if (el.type === "tel") return "tel";
        if (el.type !== "text") return null;
        const autocomplete = el.autocomplete.toLowerCase().split(/\s+/);
        if (autocomplete.includes("username")) return "username";
        const hint = [el.autocomplete, el.name, el.id].join(" ").toLowerCase();
        if (/email|mail/.test(hint)) return "email";
        if (/tel|phone|mobile/.test(hint)) return "tel";
        if (el.form && Array.from(formElements.call(el.form)).some(
            (input) => isVisibleFillableInput(input) && input.type === "password"
        )) return "username";
        return null;
    }

    function isSameOriginAction(action) {
        try {
            const url = new URL(action, document.baseURI);
            return (url.protocol === "http:" || url.protocol === "https:") &&
                url.origin === config.origin;
        } catch {
            return false;
        }
    }

    function getLoginFields(form, focused, submitter) {
        if (!(form instanceof HTMLFormElement) || !form.isConnected ||
            form.getAttribute("method")?.toLowerCase() === "dialog" ||
            !isSameOriginAction(form.getAttribute("action") || document.URL)) return null;
        const controls = Array.from(formElements.call(form));
        const submitControls = submitter ? [submitter] : controls;
        if (submitControls.some((control) =>
            control.hasAttribute("formaction") &&
                !isSameOriginAction(control.getAttribute("formaction") || document.URL)
        )) return null;

        const visible = controls.filter(isVisibleFillableInput);
        const passwords = visible.filter((input) => input.type === "password");
        // A multi-password form can be a registration or password change.
        if (passwords.length !== 1) return null;
        const password = passwords[0];
        if (password.autocomplete.toLowerCase().split(/\s+/).includes("new-password")) return null;
        const usernames = visible.filter((input) => {
            const kind = classify(input);
            return kind === "username" || kind === "email";
        });
        const username = usernames.includes(focused) ? focused :
            usernames.find((input) => input.autocomplete.toLowerCase().split(/\s+/).includes("username")) ??
            usernames.find((input) => classify(input) === "email") ?? usernames[0];
        return username ? { username, password } : null;
    }

    function notifyInput(el) {
        el.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
        el.dispatchEvent(new Event("change", { bubbles: true }));
    }

    let chipHost;
    function dismiss() {
        chipHost?.remove();
        chipHost = undefined;
    }

    function showChips(input, choices) {
        const rect = input.getBoundingClientRect();
        const host = document.createElement("div");
        chipHost = host;
        host.style.cssText = "all:initial;position:fixed;z-index:2147483647;" +
            "left:" + Math.max(0, rect.left) + "px;top:" + rect.bottom + "px;";
        const shadow = host.attachShadow({ mode: "closed" });
        const group = document.createElement("div");
        group.style.cssText = "display:flex;flex-wrap:wrap;gap:4px;padding:4px;" +
            "max-width:" + Math.max(0, window.innerWidth - Math.max(0, rect.left)) + "px;";
        for (const choice of choices) {
            const button = document.createElement("button");
            button.type = "button";
            button.textContent = choice.label;
            button.style.cssText = "border:1px solid #b8b9e3;border-radius:999px;" +
                "background:#f5f4ff;color:#24234e;padding:5px 10px;cursor:pointer;" +
                "font:13px system-ui;box-shadow:0 2px 8px #24234e33;overflow-wrap:anywhere;";
            button.addEventListener("pointerdown", (event) => event.preventDefault());
            button.addEventListener("click", (event) => {
                if (!event.isTrusted || chipHost !== host || !isBoundDocument()) return;
                dismiss();
                choice.fill();
            });
            group.append(button);
        }
        shadow.append(group);
        document.documentElement.append(host);
    }

    document.addEventListener("focusin", (event) => {
        const input = event.target;
        if (input === chipHost) return;
        dismiss();
        if (!isBoundDocument() || !isVisibleFillableInput(input)) return;
        const kind = classify(input);
        const choices = [];
        const contact = kind === "email" ? config.email : kind === "tel" ? config.phone : null;
        if (contact) {
            const fill = () => {
                if (isBoundDocument() && isVisibleFillableInput(input) && classify(input) === kind) {
                    setValue.call(input, contact);
                    notifyInput(input);
                }
            };
            if (config.contactAutoOnFocus && input.value === "") fill();
            else choices.push({
                label: kind === "email" ? "Zeus: メールアドレスを入力" : "Zeus: 電話番号を入力",
                fill,
            });
        }
        if (config.siteLogins.length &&
            (kind === "username" || kind === "email" || kind === "password")) {
            const fields = getLoginFields(input.form, input);
            if (fields && (input === fields.username || input === fields.password)) {
                for (const account of config.siteLogins) {
                    choices.push({
                        label: "Zeus: " + account.username + " で入力",
                        fill: () => {
                            if (!isVisibleFillableInput(input)) return;
                            const current = getLoginFields(input.form, input);
                            if (!current || current.username !== fields.username ||
                                current.password !== fields.password) return;
                            // Set both values before dispatching events that can rerender the form.
                            setValue.call(current.username, account.username);
                            setValue.call(current.password, account.password);
                            notifyInput(current.username);
                            notifyInput(current.password);
                        },
                    });
                }
            }
        }
        if (choices.length && isVisibleFillableInput(input)) showChips(input, choices);
    }, true);

    document.addEventListener("pointerdown", (event) => {
        if (event.target !== chipHost) dismiss();
    }, true);
    document.addEventListener("focusout", (event) => {
        if (event.relatedTarget !== chipHost) dismiss();
    }, true);
    document.addEventListener("keydown", (event) => {
        if (event.key === "Escape") dismiss();
    }, true);
    window.addEventListener("scroll", dismiss, true);
    window.addEventListener("resize", dismiss);
    window.addEventListener("pagehide", dismiss);

    if (config.passwordsEnabled) {
        document.addEventListener("submit", (event) => {
            if (!isBoundDocument() || !event.isTrusted) return;
            const fields = getLoginFields(event.target, null, event.submitter);
            if (!fields || !fields.username.value.trim() || !fields.password.value) return;
            const candidate = {
                kind: "zeus_autofill_save_candidate",
                origin: location.origin,
                username: fields.username.value,
                password: fields.password.value,
            };
            if (typeof window.__zeusAutofillOnSaveCandidate === "function") {
                window.__zeusAutofillOnSaveCandidate(candidate);
            } else {
                window.chrome?.webview?.postMessage(candidate);
            }
        }, true);
    }
})
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> AutofillScriptConfig {
        AutofillScriptConfig {
            origin: "https://EXAMPLE.test:443".into(),
            passwords_enabled: true,
            contact_enabled: true,
            contact_auto_on_focus: true,
            fixed_email: Some("contact@example.test".into()),
            fixed_phone: Some("+81 555 1234".into()),
            site_logins: vec![("test-account".into(), "p\"\\\n</script>🔑".into())],
        }
    }

    fn payload(script: &str) -> serde_json::Value {
        let json = script
            .strip_prefix(SCRIPT)
            .unwrap()
            .strip_prefix('(')
            .unwrap()
            .strip_suffix(");")
            .unwrap();
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn zeus_autofill_script_rejects_non_http_and_redacts_debug() {
        let mut config = config();
        for origin in [
            "file:///tmp/login",
            "javascript:alert(1)",
            "blob:https://example.test/test",
            "https:///example.test",
            "https://user:secret@example.test",
        ] {
            config.origin = origin.into();
            assert!(build_autofill_script(&config).is_none(), "{origin}");
        }
        config.origin = "https://example.test".into();
        let debug = format!("{config:?}");
        for secret in [
            "contact@example.test",
            "+81 555 1234",
            "test-account",
            "</script>",
        ] {
            assert!(!debug.contains(secret));
        }
    }

    #[test]
    fn zeus_autofill_script_generates_valid_js_with_visibility_and_origin_guards() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let config = config();
        let script = build_autofill_script(&config).unwrap();
        for guard in [
            "isVisibleFillableInput",
            "window === window.top",
            "location.origin === config.origin",
            "contactAutoOnFocus",
            "zeus_autofill_save_candidate",
        ] {
            assert!(script.contains(guard), "missing {guard}");
        }
        assert!(!script.contains("</script>"));
        let payload = payload(&script);
        assert_eq!(payload["origin"], "https://example.test");
        assert_eq!(
            payload["siteLogins"][0]["password"],
            config.site_logins[0].1
        );

        let mut child = match Command::new("node")
            .args(["--check", "-"])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) => panic!("could not launch Node: {error}"),
        };
        child
            .stdin
            .take()
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        assert!(
            child.wait().unwrap().success(),
            "invalid generated JavaScript"
        );
    }

    #[test]
    fn zeus_autofill_script_only_serializes_enabled_features() {
        let mut config = config();
        config.contact_enabled = false;
        config.site_logins.clear();
        let save_only = payload(&build_autofill_script(&config).unwrap());
        assert_eq!(save_only["passwordsEnabled"], true);
        assert!(save_only["email"].is_null());
        assert!(save_only["phone"].is_null());
        assert_eq!(save_only["siteLogins"], json!([]));

        config.passwords_enabled = false;
        config
            .site_logins
            .push(("ignored".into(), "ignored".into()));
        assert!(build_autofill_script(&config).is_none());
        config.contact_enabled = true;
        let contact_only = payload(&build_autofill_script(&config).unwrap());
        assert_eq!(contact_only["passwordsEnabled"], false);
        assert_eq!(contact_only["email"], "contact@example.test");
        assert_eq!(contact_only["siteLogins"], json!([]));
        config.fixed_email = None;
        config.fixed_phone = Some(String::new());
        assert!(build_autofill_script(&config).is_none());
    }
}
