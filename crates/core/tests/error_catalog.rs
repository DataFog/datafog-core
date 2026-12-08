use datafog_core::PrivacyErrorCode;
use datafog_core::errors::{Action, Code, REPORT_EMAIL};
use datafog_core::workspace::ErrorCode;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

const CATALOG: &str = include_str!("../errors.json");
const ACTIONS: [&str; 7] = [
    "retry",
    "reload",
    "change_settings",
    "edit_text",
    "update",
    "report_issue",
    "none",
];
const CATEGORIES: [&str; 8] = [
    "scan",
    "model",
    "review",
    "placeholder",
    "token",
    "key",
    "vault",
    "internal",
];

fn catalog() -> Map<String, Value> {
    match serde_json::from_str(CATALOG).expect("errors.json is valid JSON") {
        Value::Object(catalog) => catalog,
        _ => panic!("errors.json is an object"),
    }
}

fn keys(object: &Map<String, Value>) -> BTreeSet<&str> {
    object.keys().map(String::as_str).collect()
}

fn snake_case(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('_')
        && !name.ends_with('_')
        && !name.contains("__")
        && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

// Messages are fixed, content-free sentences, so they never interpolate input.
fn sentence(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_uppercase())
        && text.ends_with('.')
        && !text.contains(['{', '}', '\n'])
}

#[test]
fn catalog_has_report_actions_and_errors() {
    let catalog = catalog();
    assert_eq!(
        keys(&catalog),
        BTreeSet::from(["actions", "errors", "report"])
    );
    let email = catalog["report"]["email"].as_str().expect("report.email");
    assert!(email.contains('@') && !email.contains(char::is_whitespace));
}

#[test]
fn every_action_has_a_line() {
    let catalog = catalog();
    let actions = catalog["actions"].as_object().expect("actions object");
    assert_eq!(keys(actions), BTreeSet::from(ACTIONS));
    for (action, line) in actions {
        let line = line.as_str().expect("action line is a string");
        match action.as_str() {
            "none" => assert_eq!(line, ""),
            // The report address is stored once and substituted by tools.
            "report_issue" => {
                assert_eq!(line.matches("{email}").count(), 1);
                assert!(sentence(&line.replace("{email}", "help")));
            }
            _ => assert!(sentence(line), "{action}: {line}"),
        }
    }
}

#[test]
fn every_error_is_well_formed() {
    let catalog = catalog();
    let errors = catalog["errors"].as_object().expect("errors object");
    assert!(errors.contains_key("internal.unexpected"));
    for (code, entry) in errors {
        let (category, name) = code.split_once('.').expect("category.name");
        assert!(CATEGORIES.contains(&category), "{code}");
        assert!(snake_case(name), "{code}");
        let entry = entry.as_object().expect("error entry object");
        assert_eq!(
            keys(entry),
            BTreeSet::from(["action", "details", "message"]),
            "{code}"
        );
        let action = entry["action"].as_str().expect("action string");
        assert!(ACTIONS.contains(&action), "{code}: {action}");
        let message = entry["message"].as_str().expect("message string");
        assert!(sentence(message), "{code}: {message}");
        let details = entry["details"].as_array().expect("details array");
        let mut seen = BTreeSet::new();
        for detail in details {
            let detail = detail.as_str().expect("detail string");
            assert!(snake_case(detail), "{code}: {detail}");
            assert!(seen.insert(detail), "{code}: duplicate {detail}");
        }
    }
}

#[test]
fn rust_catalog_matches_errors_json() {
    let catalog = catalog();
    assert_eq!(catalog["report"]["email"], REPORT_EMAIL);
    let actions = catalog["actions"].as_object().expect("actions object");
    assert_eq!(actions.len(), Action::ALL.len());
    for action in Action::ALL {
        assert_eq!(actions[action.as_str()], action.line(), "{action:?}");
    }
    let errors = catalog["errors"].as_object().expect("errors object");
    assert_eq!(errors.len(), Code::ALL.len());
    for code in Code::ALL {
        let entry = &errors[code.as_str()];
        assert_eq!(entry["action"], code.action().as_str(), "{code:?}");
        assert_eq!(entry["message"], code.message(), "{code:?}");
    }
}

// Each (code, detail) pair a Rust error can report must be listed in errors.json.
fn assert_listed(pairs: impl IntoIterator<Item = (Code, &'static str)>) {
    let catalog = catalog();
    for (code, detail) in pairs {
        let code = code.as_str();
        let details = catalog["errors"][code]["details"]
            .as_array()
            .expect("details array");
        assert!(
            details.iter().any(|listed| listed == detail),
            "{code} is missing detail {detail}"
        );
    }
}

fn unique<T: std::fmt::Debug>(variants: &[T]) -> usize {
    let names: BTreeSet<_> = variants.iter().map(|v| format!("{v:?}")).collect();
    names.len()
}

#[test]
fn every_workspace_detail_is_listed_under_its_code() {
    assert_eq!(unique(&ErrorCode::ALL), ErrorCode::ALL.len());
    assert_listed(ErrorCode::ALL.map(|detail| (detail.code(), detail.as_str())));
}

#[test]
fn every_scanning_detail_is_listed_under_its_code() {
    assert_eq!(unique(&PrivacyErrorCode::ALL), PrivacyErrorCode::ALL.len());
    assert_listed(PrivacyErrorCode::ALL.map(|detail| (detail.code(), detail.as_str())));
}
