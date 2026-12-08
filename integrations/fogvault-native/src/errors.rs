//! Catalog codes for FogVault adapter failures.
//!
//! Every adapter reports a failure's catalog code from `datafog_core::errors`
//! and a specific `detail`. Node and Python share these mappings, so the same
//! failure reports the same detail in both.

use crate::{Error, application, vault};
use datafog_core::errors::Code;

impl Error {
    /// Catalog code and specific detail for this failure.
    pub fn report(&self) -> (Code, &'static str) {
        match self {
            Self::Core(error) => (error.code.code(), error.code.as_str()),
            Self::Vault(error) => vault_report(error),
            Self::BindingMismatch => (Code::InternalInvalidRequest, "binding_mismatch"),
            Self::ApprovalRequired => (Code::InternalInvalidRequest, "approval_required"),
            Self::DestinationOccupied => (Code::InternalInvalidRequest, "occupied_destination"),
            Self::ForeignChange => (Code::InternalInvalidRequest, "foreign_plan"),
            Self::ReopenRequired => (Code::VaultClosed, "reopen_required"),
            Self::RevisionExhausted => (Code::VaultFull, "resource_limit"),
            Self::PreparationLimit => (Code::VaultBusy, "resource_limit"),
            Self::SavedButNotActivated { .. } => {
                (Code::VaultSaveUncertain, "saved_but_not_activated")
            }
        }
    }
}

impl application::Error {
    /// Catalog code for this failure. `code()` is its detail.
    pub fn catalog_code(&self) -> Code {
        match self {
            Self::Core(error) => error.code.code(),
            Self::InvalidAppId | Self::KeyRequired => Code::InternalInvalidRequest,
            Self::UnsafePath | Self::Permissions => Code::VaultUnsafeStorage,
            Self::Io => Code::VaultStorageFailed,
            Self::Integrity => Code::VaultUnreadable,
            Self::UnsupportedEnvelope => Code::VaultUnsupportedVersion,
            Self::CredentialUnavailable => Code::KeyUnavailable,
            Self::LockTimeout => Code::VaultBusy,
            Self::Conflict => Code::VaultChangedElsewhere,
            Self::SavedNotActivated | Self::OutcomeUnknown => Code::VaultSaveUncertain,
            Self::Closed => Code::VaultClosed,
        }
    }
}

// FogVault's crypto and provider error types aren't public, so map its stable
// error names instead.
fn vault_report(error: &vault::Error) -> (Code, &'static str) {
    match error.code() {
        "Authentication" => (Code::VaultWrongCredentials, "invalid_credentials"),
        "ResourceLimit" => (Code::VaultFull, "resource_limit"),
        "Integrity" => (Code::VaultUnreadable, "vault_integrity"),
        "InvalidInput" => (Code::VaultUnreadable, "invalid_record"),
        "Crypto" => (Code::VaultUnreadable, "crypto_failed"),
        "Capacity" => (Code::VaultFull, "capacity"),
        "Storage" => (Code::VaultStorageFailed, "storage_error"),
        "Exists" => (Code::InternalInvalidRequest, "occupied_destination"),
        "NotFound" => (Code::InternalInvalidRequest, "not_found"),
        "Locked" | "StaleSession" => (Code::VaultClosed, "vault_locked"),
        "Conflict" => (Code::VaultChangedElsewhere, "vault_conflict"),
        "OperationIdReuse" => (Code::InternalInvalidRequest, "operation_reused"),
        "OutcomeUnknown" => (Code::VaultSaveUncertain, "outcome_unknown"),
        "UnsupportedCapability" => (Code::InternalInvalidRequest, "unsupported_capability"),
        "ProviderDenied" => (Code::KeyUnavailable, "key_access_denied"),
        "ProviderUnavailable" => (Code::KeyUnavailable, "key_provider_unavailable"),
        "Cancelled" => (Code::KeyUnavailable, "key_request_cancelled"),
        "ProviderInvalidResponse" => (Code::KeyUnavailable, "invalid_key_material"),
        "ProviderIdentityChanged" | "ProviderFailure" => {
            (Code::KeyUnavailable, "key_provider_error")
        }
        _ => (Code::InternalUnexpected, "vault_error"),
    }
}

/// Catalog code for a failure an adapter raises itself, given its detail.
/// Unknown details report `internal.unexpected`.
pub fn adapter_code(detail: &str) -> Code {
    match detail {
        "invalid_configuration" => Code::ScanInvalidSettings,
        "resource_limit" => Code::VaultFull,
        "owner_closed" => Code::VaultClosed,
        "operation_in_progress" => Code::VaultBusy,
        "outcome_unknown" => Code::VaultSaveUncertain,
        "unsafe_path" => Code::VaultUnsafeStorage,
        "approval_required"
        | "binding_mismatch"
        | "foreign_plan"
        | "inactive_plan"
        | "inactive_stream"
        | "invalid_encoding"
        | "invalid_finding"
        | "invalid_head"
        | "invalid_identity"
        | "invalid_input"
        | "invalid_key"
        | "invalid_owner"
        | "invalid_tenant"
        | "invalid_transport"
        | "unsupported_method"
        | "unsupported_profile"
        | "wrong_tenant"
        | "wrong_thread" => Code::InternalInvalidRequest,
        _ => Code::InternalUnexpected,
    }
}

/// Details `adapter_code` maps explicitly, for tests.
pub const ADAPTER_DETAILS: [&str; 24] = [
    "invalid_configuration",
    "resource_limit",
    "owner_closed",
    "operation_in_progress",
    "outcome_unknown",
    "unsafe_path",
    "approval_required",
    "binding_mismatch",
    "foreign_plan",
    "inactive_plan",
    "inactive_stream",
    "invalid_encoding",
    "invalid_finding",
    "invalid_head",
    "invalid_identity",
    "invalid_input",
    "invalid_key",
    "invalid_owner",
    "invalid_tenant",
    "invalid_transport",
    "unsupported_method",
    "unsupported_profile",
    "wrong_tenant",
    "wrong_thread",
];
