// Copy of crates/core/errors.json as a module, so every server and bundler can load it.
// The package tests check that it matches.
export default {
  "report": {
    "email": "help@datafog.ai"
  },
  "actions": {
    "retry": "Try again.",
    "reload": "Restart and try again.",
    "change_settings": "Check your settings.",
    "edit_text": "Edit the text and try again.",
    "update": "Update and try again.",
    "report_issue": "Report this to {email}.",
    "none": ""
  },
  "errors": {
    "scan.invalid_settings": {
      "action": "change_settings",
      "message": "The scan settings aren't valid.",
      "details": [
        "invalid_policy",
        "invalid_configuration"
      ]
    },
    "scan.input_too_large": {
      "action": "edit_text",
      "message": "The text is too long to check at once.",
      "details": [
        "resource_limit",
        "model_resource_exhausted"
      ]
    },
    "model.timeout": {
      "action": "retry",
      "message": "The name and address model timed out.",
      "details": [
        "model_timeout"
      ]
    },
    "model.busy": {
      "action": "retry",
      "message": "The name and address model is busy.",
      "details": [
        "model_busy",
        "model_session_busy"
      ]
    },
    "model.unavailable": {
      "action": "reload",
      "message": "The name and address model is unavailable right now.",
      "details": [
        "model_session_closed",
        "model_session_failed",
        "model_inference_failed",
        "model_load_failed",
        "model_unavailable",
        "model_resource_exhausted",
        "model_cleanup_failed"
      ]
    },
    "model.cancelled": {
      "action": "none",
      "message": "The name and address model stopped before it finished.",
      "details": [
        "model_cancelled",
        "model_request_cancelled"
      ]
    },
    "review.overlapping_findings": {
      "action": "edit_text",
      "message": "Some findings overlap and can't be resolved automatically.",
      "details": [
        "review_conflict"
      ]
    },
    "placeholder.invalid": {
      "action": "edit_text",
      "message": "A placeholder in the text is malformed.",
      "details": [
        "invalid_marker",
        "invalid_token"
      ]
    },
    "placeholder.unknown": {
      "action": "none",
      "message": "A placeholder wasn't found in the vault.",
      "details": [
        "token_not_found"
      ]
    },
    "placeholder.unsupported_version": {
      "action": "update",
      "message": "This placeholder was made by a newer version.",
      "details": [
        "unsupported_token_version"
      ]
    },
    "token.expired": {
      "action": "none",
      "message": "This placeholder has expired.",
      "details": [
        "token_expired"
      ]
    },
    "token.unavailable": {
      "action": "retry",
      "message": "Placeholders can't be restored right now.",
      "details": [
        "token_access_denied",
        "invalid_token_material",
        "token_provider_unavailable",
        "token_provider_error"
      ]
    },
    "key.unavailable": {
      "action": "retry",
      "message": "The encryption key is unavailable.",
      "details": [
        "key_not_found",
        "key_access_denied",
        "key_provider_unavailable",
        "invalid_key_material",
        "key_provider_error",
        "kdf_unavailable",
        "credential_store_unavailable",
        "key_request_cancelled"
      ]
    },
    "vault.closed": {
      "action": "reload",
      "message": "The vault is closed.",
      "details": [
        "closed_workspace",
        "owner_closed",
        "reopen_required",
        "ownership_transferred",
        "import_closed",
        "import_requires_reopen",
        "closed_owner",
        "workspace_closed",
        "vault_locked"
      ]
    },
    "vault.changed_elsewhere": {
      "action": "retry",
      "message": "The vault changed in another tab or window.",
      "details": [
        "workspace_conflict",
        "stale_plan",
        "vault_conflict"
      ]
    },
    "vault.busy": {
      "action": "retry",
      "message": "The vault is busy with another change.",
      "details": [
        "resource_limit",
        "operation_in_progress",
        "vault_busy",
        "workspace_busy"
      ]
    },
    "vault.full": {
      "action": "none",
      "message": "The vault has reached its size limit.",
      "details": [
        "resource_limit",
        "capacity"
      ]
    },
    "vault.save_uncertain": {
      "action": "reload",
      "message": "The last change may not have been saved.",
      "details": [
        "outcome_unknown",
        "saved_but_not_activated"
      ]
    },
    "vault.storage_failed": {
      "action": "retry",
      "message": "The vault couldn't be saved to storage.",
      "details": [
        "credential_storage_failed",
        "storage_failed",
        "storage_error",
        "storage_unavailable"
      ]
    },
    "vault.wrong_credentials": {
      "action": "retry",
      "message": "The vault password is incorrect.",
      "details": [
        "invalid_credentials"
      ]
    },
    "vault.unsafe_storage": {
      "action": "none",
      "message": "The vault file's permissions aren't secure.",
      "details": [
        "unsafe_path",
        "unsafe_permissions"
      ]
    },
    "vault.unreadable": {
      "action": "report_issue",
      "message": "The vault's data can't be read.",
      "details": [
        "invalid_snapshot",
        "invalid_record",
        "invalid_backup",
        "invalid_envelope",
        "invalid_import",
        "vault_integrity",
        "crypto_failed"
      ]
    },
    "vault.unsupported_version": {
      "action": "update",
      "message": "This vault was made by a newer version.",
      "details": [
        "unsupported_envelope",
        "unsupported_cipher",
        "unsupported_schema"
      ]
    },
    "vault.cancelled": {
      "action": "none",
      "message": "The vault change was cancelled.",
      "details": [
        "import_cancelled"
      ]
    },
    "internal.invalid_request": {
      "action": "report_issue",
      "message": "An app sent an invalid request.",
      "details": [
        "inactive_plan",
        "invalid_finding",
        "invalid_encoding",
        "inactive_stream",
        "invalid_batch",
        "invalid_operation_id",
        "invalid_operation",
        "operation_reused",
        "invalid_conversation",
        "conversation_unknown",
        "conversation_pending",
        "invalid_send_intent",
        "key_provider_required",
        "token_provider_required",
        "unsupported_strategy",
        "approval_required",
        "binding_mismatch",
        "foreign_plan",
        "foreign_or_consumed_plan",
        "invalid_binding",
        "invalid_head",
        "invalid_identity",
        "invalid_owner",
        "invalid_receipt",
        "invalid_save_confirmation",
        "occupied_destination",
        "invalid_transport",
        "destination_occupied",
        "foreign_change",
        "invalid_tenant",
        "unsupported_method",
        "unsupported_native_target",
        "unsupported_profile",
        "wrong_tenant",
        "wrong_thread",
        "invalid_app_id",
        "key_required",
        "resource_limit",
        "invalid_input",
        "invalid_key_selector",
        "stale_review",
        "invalid_key",
        "not_found",
        "unsupported_capability",
        "already_open"
      ]
    },
    "internal.unexpected": {
      "action": "report_issue",
      "message": "An unexpected error has occurred.",
      "details": [
        "resource_limit",
        "internal_error",
        "cleanup_failed",
        "native_error",
        "offset_conversion_failed",
        "serialization_failed",
        "vault_error"
      ]
    }
  }
};
