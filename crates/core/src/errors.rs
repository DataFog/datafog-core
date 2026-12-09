//! Error codes shared by every Core error, with the action that fixes each one.
//!
//! `crates/core/errors.json` publishes the same catalog for other languages;
//! `tests/error_catalog.rs` fails if the two differ.

/// Address that the `report_issue` action line refers to as `{email}`.
pub const REPORT_EMAIL: &str = "help@datafog.ai";

/// What a user or tool can do to resolve an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Retry,
    Reload,
    ChangeSettings,
    EditText,
    Update,
    ReportIssue,
    None,
}

impl Action {
    pub const ALL: [Self; 7] = [
        Self::Retry,
        Self::Reload,
        Self::ChangeSettings,
        Self::EditText,
        Self::Update,
        Self::ReportIssue,
        Self::None,
    ];

    /// Stable serialized value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Retry => "retry",
            Self::Reload => "reload",
            Self::ChangeSettings => "change_settings",
            Self::EditText => "edit_text",
            Self::Update => "update",
            Self::ReportIssue => "report_issue",
            Self::None => "none",
        }
    }

    /// Default instruction for the action; empty for `None`. The `ReportIssue`
    /// line contains `{email}`, which tools replace with [`REPORT_EMAIL`].
    pub fn line(self) -> &'static str {
        match self {
            Self::Retry => "Try again.",
            Self::Reload => "Restart and try again.",
            Self::ChangeSettings => "Check your settings.",
            Self::EditText => "Edit the text and try again.",
            Self::Update => "Update and try again.",
            Self::ReportIssue => "Report this to {email}.",
            Self::None => "",
        }
    }

    /// Whether repeating the same request can succeed.
    pub fn retryable(self) -> bool {
        matches!(self, Self::Retry | Self::Reload)
    }
}

/// Stable, content-free error code. The part before the dot is its category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    ScanInvalidSettings,
    ScanInputTooLarge,
    ModelTimeout,
    ModelBusy,
    ModelUnavailable,
    ModelCancelled,
    ReviewOverlappingFindings,
    PlaceholderInvalid,
    PlaceholderUnknown,
    PlaceholderUnsupportedVersion,
    TokenExpired,
    TokenUnavailable,
    KeyUnavailable,
    VaultClosed,
    VaultChangedElsewhere,
    VaultBusy,
    VaultFull,
    VaultSaveUncertain,
    VaultStorageFailed,
    VaultWrongCredentials,
    VaultUnsafeStorage,
    VaultUnreadable,
    VaultUnsupportedVersion,
    VaultCancelled,
    InternalInvalidRequest,
    InternalUnexpected,
}

impl Code {
    pub const ALL: [Self; 26] = [
        Self::ScanInvalidSettings,
        Self::ScanInputTooLarge,
        Self::ModelTimeout,
        Self::ModelBusy,
        Self::ModelUnavailable,
        Self::ModelCancelled,
        Self::ReviewOverlappingFindings,
        Self::PlaceholderInvalid,
        Self::PlaceholderUnknown,
        Self::PlaceholderUnsupportedVersion,
        Self::TokenExpired,
        Self::TokenUnavailable,
        Self::KeyUnavailable,
        Self::VaultClosed,
        Self::VaultChangedElsewhere,
        Self::VaultBusy,
        Self::VaultFull,
        Self::VaultSaveUncertain,
        Self::VaultStorageFailed,
        Self::VaultWrongCredentials,
        Self::VaultUnsafeStorage,
        Self::VaultUnreadable,
        Self::VaultUnsupportedVersion,
        Self::VaultCancelled,
        Self::InternalInvalidRequest,
        Self::InternalUnexpected,
    ];

    /// Stable serialized value, such as `vault.closed`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ScanInvalidSettings => "scan.invalid_settings",
            Self::ScanInputTooLarge => "scan.input_too_large",
            Self::ModelTimeout => "model.timeout",
            Self::ModelBusy => "model.busy",
            Self::ModelUnavailable => "model.unavailable",
            Self::ModelCancelled => "model.cancelled",
            Self::ReviewOverlappingFindings => "review.overlapping_findings",
            Self::PlaceholderInvalid => "placeholder.invalid",
            Self::PlaceholderUnknown => "placeholder.unknown",
            Self::PlaceholderUnsupportedVersion => "placeholder.unsupported_version",
            Self::TokenExpired => "token.expired",
            Self::TokenUnavailable => "token.unavailable",
            Self::KeyUnavailable => "key.unavailable",
            Self::VaultClosed => "vault.closed",
            Self::VaultChangedElsewhere => "vault.changed_elsewhere",
            Self::VaultBusy => "vault.busy",
            Self::VaultFull => "vault.full",
            Self::VaultSaveUncertain => "vault.save_uncertain",
            Self::VaultStorageFailed => "vault.storage_failed",
            Self::VaultWrongCredentials => "vault.wrong_credentials",
            Self::VaultUnsafeStorage => "vault.unsafe_storage",
            Self::VaultUnreadable => "vault.unreadable",
            Self::VaultUnsupportedVersion => "vault.unsupported_version",
            Self::VaultCancelled => "vault.cancelled",
            Self::InternalInvalidRequest => "internal.invalid_request",
            Self::InternalUnexpected => "internal.unexpected",
        }
    }

    pub fn action(self) -> Action {
        match self {
            Self::ModelTimeout
            | Self::ModelBusy
            | Self::TokenUnavailable
            | Self::KeyUnavailable
            | Self::VaultChangedElsewhere
            | Self::VaultBusy
            | Self::VaultStorageFailed
            | Self::VaultWrongCredentials => Action::Retry,
            Self::ModelUnavailable | Self::VaultClosed | Self::VaultSaveUncertain => Action::Reload,
            Self::ScanInvalidSettings => Action::ChangeSettings,
            Self::ScanInputTooLarge
            | Self::ReviewOverlappingFindings
            | Self::PlaceholderInvalid => Action::EditText,
            Self::PlaceholderUnsupportedVersion | Self::VaultUnsupportedVersion => Action::Update,
            Self::VaultUnreadable | Self::InternalInvalidRequest | Self::InternalUnexpected => {
                Action::ReportIssue
            }
            Self::ModelCancelled
            | Self::PlaceholderUnknown
            | Self::TokenExpired
            | Self::VaultFull
            | Self::VaultUnsafeStorage
            | Self::VaultCancelled => Action::None,
        }
    }

    /// Default English message. Fixed text: it never includes input values.
    pub fn message(self) -> &'static str {
        match self {
            Self::ScanInvalidSettings => "The scan settings aren't valid.",
            Self::ScanInputTooLarge => "The text is too long to check at once.",
            Self::ModelTimeout => "The name and address model timed out.",
            Self::ModelBusy => "The name and address model is busy.",
            Self::ModelUnavailable => "The name and address model is unavailable right now.",
            Self::ModelCancelled => "The name and address model stopped before it finished.",
            Self::ReviewOverlappingFindings => {
                "Some findings overlap and can't be resolved automatically."
            }
            Self::PlaceholderInvalid => "A placeholder in the text is malformed.",
            Self::PlaceholderUnknown => "A placeholder wasn't found in the vault.",
            Self::PlaceholderUnsupportedVersion => "This placeholder was made by a newer version.",
            Self::TokenExpired => "This placeholder has expired.",
            Self::TokenUnavailable => "Placeholders can't be restored right now.",
            Self::KeyUnavailable => "The encryption key is unavailable.",
            Self::VaultClosed => "The vault is closed.",
            Self::VaultChangedElsewhere => "The vault changed in another tab or window.",
            Self::VaultBusy => "The vault is busy with another change.",
            Self::VaultFull => "The vault has reached its size limit.",
            Self::VaultSaveUncertain => "The last change may not have been saved.",
            Self::VaultStorageFailed => "The vault couldn't be saved to storage.",
            Self::VaultWrongCredentials => "The vault password is incorrect.",
            Self::VaultUnsafeStorage => "The vault file's permissions aren't secure.",
            Self::VaultUnreadable => "The vault's data can't be read.",
            Self::VaultUnsupportedVersion => "This vault was made by a newer version.",
            Self::VaultCancelled => "The vault change was cancelled.",
            Self::InternalInvalidRequest => "An app sent an invalid request.",
            Self::InternalUnexpected => "An unexpected error has occurred.",
        }
    }
    /// Catalog fields of a binding error report: `code`, `detail`, `action`,
    /// and `message`. `detail` is the specific code that failed.
    pub fn report(self, detail: &str) -> serde_json::Map<String, serde_json::Value> {
        let mut report = serde_json::Map::new();
        report.insert("code".into(), self.as_str().into());
        report.insert("detail".into(), detail.into());
        report.insert("action".into(), self.action().as_str().into());
        report.insert("message".into(), self.message().into());
        report
    }
}
