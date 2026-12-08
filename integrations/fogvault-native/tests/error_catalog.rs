use datafog_core::errors::Code;
use datafog_fogvault_native::{
    ADAPTER_DETAILS, Error, adapter_code, application, core::ErrorCode, vault,
};
use serde_json::Value;

const CATALOG: &str = include_str!("../../../crates/core/errors.json");

// Each (code, detail) pair an adapter can report must be listed in errors.json.
fn assert_listed<S: AsRef<str>>(pairs: impl IntoIterator<Item = (Code, S)>) {
    let catalog: Value = serde_json::from_str(CATALOG).expect("errors.json is valid JSON");
    for (code, detail) in pairs {
        let (code, detail) = (code.as_str(), detail.as_ref());
        let details = catalog["errors"][code]["details"]
            .as_array()
            .expect("details array");
        assert!(
            details.iter().any(|listed| listed == detail),
            "{code} is missing detail {detail}"
        );
    }
}

#[test]
fn bridge_failures_are_listed_under_their_codes() {
    let errors = [
        Error::Core(datafog_fogvault_native::core::WorkspaceError {
            code: ErrorCode::ClosedWorkspace,
            finding_index: None,
            input_index: None,
            marker_issues: vec![],
            review_conflicts: vec![],
        }),
        Error::BindingMismatch,
        Error::ApprovalRequired,
        Error::DestinationOccupied,
        Error::ForeignChange,
        Error::ReopenRequired,
        Error::RevisionExhausted,
        Error::PreparationLimit,
        Error::SavedButNotActivated {
            request_id: [1; 16],
        },
        Error::Vault(vault::Error::Malformed("synthetic")),
        Error::Vault(vault::Error::ResourceLimit),
        Error::Vault(vault::Error::Capacity),
        Error::Vault(vault::Error::Storage),
        Error::Vault(vault::Error::Exists),
        Error::Vault(vault::Error::NotFound),
        Error::Vault(vault::Error::Locked),
        Error::Vault(vault::Error::StaleSession),
        Error::Vault(vault::Error::Conflict),
        Error::Vault(vault::Error::Integrity),
        Error::Vault(vault::Error::OperationIdReuse),
        Error::Vault(vault::Error::OutcomeUnknown {
            request_id: [2; 16],
        }),
        Error::Vault(vault::Error::InjectedFailure),
        Error::Vault(vault::Error::UnsupportedCapability),
    ];
    assert_listed(errors.iter().map(Error::report));
}

#[test]
fn storage_failures_report_specific_details() {
    let report = |error| Error::Vault(error).report();
    assert_eq!(
        report(vault::Error::Capacity),
        (Code::VaultFull, "capacity")
    );
    assert_eq!(
        report(vault::Error::Locked),
        (Code::VaultClosed, "vault_locked")
    );
    assert_eq!(
        report(vault::Error::Exists),
        (Code::InternalInvalidRequest, "occupied_destination")
    );
    assert_eq!(
        report(vault::Error::ResourceLimit),
        (Code::VaultFull, "resource_limit")
    );
    assert_eq!(
        report(vault::Error::Malformed("synthetic")),
        (Code::VaultUnreadable, "invalid_record")
    );
    assert_eq!(
        report(vault::Error::NotFound),
        (Code::InternalInvalidRequest, "not_found")
    );
}

#[test]
fn application_failures_are_listed_under_their_codes() {
    let errors = [
        application::Error::InvalidAppId,
        application::Error::UnsafePath,
        application::Error::Permissions,
        application::Error::Io,
        application::Error::Integrity,
        application::Error::UnsupportedEnvelope,
        application::Error::CredentialUnavailable,
        application::Error::KeyRequired,
        application::Error::LockTimeout,
        application::Error::Conflict,
        application::Error::SavedNotActivated,
        application::Error::OutcomeUnknown,
        application::Error::Closed,
    ];
    assert_listed(
        errors
            .iter()
            .map(|error| (error.catalog_code(), error.code().to_owned())),
    );
}

#[test]
fn adapter_details_are_listed_under_their_codes() {
    assert_listed(ADAPTER_DETAILS.map(|detail| (adapter_code(detail), detail)));
    assert_eq!(adapter_code("unknown_detail"), Code::InternalUnexpected);
    assert_listed([
        (adapter_code("internal_error"), "internal_error"),
        (adapter_code("native_error"), "native_error"),
    ]);
}
