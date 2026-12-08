//! Core PII scanning API for DataFog.
mod account_number;
mod api_key;
mod bearer_token;
mod capabilities;
#[cfg(feature = "embedded-cnn")]
pub mod cnn;
mod coverage;
mod credential_uri;
mod denylist;
pub use denylist::{DenyBoundary, LiteralDenyRule};
mod email_context;
pub mod errors;
pub use capabilities::{
    ActivationScanConfig, Capabilities, EntityActivation, EntityCapabilities, LocaleCapabilities,
    capabilities,
};
mod german;
mod jwt;
pub mod model_scan;
#[cfg(all(feature = "models", not(target_arch = "wasm32")))]
pub mod models;
mod npi;
mod offsets;
mod private_key;
mod street_address;
pub mod structured;
mod us_routing_number;
mod uuid;
pub mod workspace;
use base64::Engine;
use hmac::{Hmac, Mac};
pub use offsets::TextIndex;
use regex::{Regex, RegexSet, RegexSetBuilder};
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::sync::LazyLock;
use zeroize::Zeroize;

/// A zero-based, end-exclusive range in the coordinate system named by its
/// containing field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct TextRange {
    /// Inclusive start offset.
    pub start: usize,
    /// Exclusive end offset.
    pub end: usize,
}

/// Returned when a UTF-8 byte range is invalid for the supplied text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf16RangeError;

impl std::fmt::Display for Utf16RangeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("UTF-8 byte range is invalid for the supplied text")
    }
}

impl std::error::Error for Utf16RangeError {}

/// Convert a UTF-8 byte range into zero-based, end-exclusive UTF-16 code-unit
/// offsets for JavaScript consumers.
pub fn utf16_range(text: &str, byte_range: TextRange) -> Result<TextRange, Utf16RangeError> {
    validate_utf8_range(text, byte_range)?;
    Ok(TextRange {
        start: text[..byte_range.start].encode_utf16().count(),
        end: text[..byte_range.end].encode_utf16().count(),
    })
}

fn validate_utf8_range(text: &str, byte_range: TextRange) -> Result<(), Utf16RangeError> {
    if byte_range.start > byte_range.end {
        return Err(Utf16RangeError);
    }
    if byte_range.end > text.len() {
        return Err(Utf16RangeError);
    }
    if !text.is_char_boundary(byte_range.start) || !text.is_char_boundary(byte_range.end) {
        return Err(Utf16RangeError);
    }

    Ok(())
}

/// A piece of potentially sensitive content detected in an input string.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Finding {
    /// Canonical PII type, such as `EMAIL` or `SSN`.
    pub entity_type: String,
    /// Exact substring matched in the original input.
    pub matched_text: String,
    /// Range in UTF-8 bytes.
    pub byte_range: TextRange,
    /// Range in Unicode code points.
    pub codepoint_range: TextRange,
    /// Detection confidence in `0.0..=1.0`, when the detector produces one.
    pub confidence: Option<f32>,
    /// Stable name of the detector that produced this finding.
    pub detector_name: String,
    /// Version of the detector implementation, when available.
    pub detector_version: Option<String>,
}

/// A privacy transformation applied to a finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransformationStrategy {
    /// Replace the finding with its unnumbered entity-type placeholder.
    Redact,
    /// Delete the exact finding span.
    Remove,
    /// Replace non-revealed code points with a configured character.
    Mask(MaskConfig),
    /// Replace the exact finding value with a deterministic keyed pseudonym.
    Pseudonymize(PseudonymizeConfig),
    /// Replace the exact finding value with an opaque reversible token.
    Tokenize(TokenizeConfig),
}

/// Provider-owned token profile selected by a tokenization request.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TokenizeConfig {
    token_ref: String,
}

impl TokenizeConfig {
    /// Create a validated token profile selector.
    pub fn new(token_ref: impl Into<String>) -> Result<Self, PrivacyError> {
        let token_ref = token_ref.into();
        if token_ref.trim().is_empty() {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::EmptyValue,
                "/token_ref",
                "token_ref must not be empty or whitespace-only",
            ));
        }
        Ok(Self { token_ref })
    }

    /// Provider-defined token profile reference.
    pub fn token_ref(&self) -> &str {
        &self.token_ref
    }
}

/// Non-secret request context used for authorization by token providers.
#[derive(Clone, PartialEq, Eq)]
pub struct PrivacyContext {
    scope: String,
}

impl std::fmt::Debug for PrivacyContext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PrivacyContext")
            .field("scope", &"[REDACTED]")
            .finish()
    }
}

impl PrivacyContext {
    /// Create exact, case-sensitive request context without normalization.
    pub fn new(scope: impl Into<String>) -> Result<Self, PrivacyError> {
        let scope = scope.into();
        if scope.trim().is_empty() {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::EmptyValue,
                "/context/scope",
                "scope must not be empty or whitespace-only",
            ));
        }
        Ok(Self { scope })
    }

    /// Exact provider authorization scope.
    pub fn scope(&self) -> &str {
        &self.scope
    }
}

/// Key selector for deterministic one-way pseudonymization.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PseudonymizeConfig {
    key_ref: String,
    key_version: Option<String>,
}

/// Reason a pseudonymization configuration is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PseudonymizeConfigError {
    /// The key reference is empty or contains only whitespace.
    EmptyKeyRef,
    /// The supplied key version is empty or contains only whitespace.
    EmptyKeyVersion,
}

impl std::fmt::Display for PseudonymizeConfigError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyKeyRef => formatter.write_str("key reference must not be empty"),
            Self::EmptyKeyVersion => formatter.write_str("key version must not be empty"),
        }
    }
}

impl std::error::Error for PseudonymizeConfigError {}

impl PseudonymizeConfig {
    /// Create a validated pseudonymization key selector.
    pub fn new(
        key_ref: impl Into<String>,
        key_version: Option<String>,
    ) -> Result<Self, PseudonymizeConfigError> {
        let key_ref = key_ref.into();
        if key_ref.trim().is_empty() {
            return Err(PseudonymizeConfigError::EmptyKeyRef);
        }
        if key_version
            .as_ref()
            .is_some_and(|version| version.trim().is_empty())
        {
            return Err(PseudonymizeConfigError::EmptyKeyVersion);
        }
        Ok(Self {
            key_ref,
            key_version,
        })
    }

    /// Provider-specific key reference.
    pub fn key_ref(&self) -> &str {
        &self.key_ref
    }

    /// Requested key version or alias, when supplied.
    pub fn key_version(&self) -> Option<&str> {
        self.key_version.as_deref()
    }
}

const MAX_REGEX_RULES: usize = 100;
const MAX_REGEX_PATTERN_BYTES: usize = 1024;
const MAX_REGEX_SOURCE_BYTES: usize = 10 * 1024;
const MAX_COMPILED_REGEX_GROUP_BYTES: usize = 1024 * 1024;

/// One entity-scoped full-match regex allowlist rule.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RegexAllowRule {
    pattern: String,
    case_sensitive: bool,
}

impl RegexAllowRule {
    /// Create a rule. Complete validation occurs when the rule is added to a
    /// transformation configuration.
    pub fn new(pattern: impl Into<String>, case_sensitive: bool) -> Self {
        Self {
            pattern: pattern.into(),
            case_sensitive,
        }
    }

    /// Regex source supplied by the caller.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// Whether matching preserves case distinctions.
    pub fn case_sensitive(&self) -> bool {
        self.case_sensitive
    }
}

#[derive(Debug, Clone)]
struct CompiledRegexGroup {
    patterns: RegexSet,
}

/// Validated configuration for transforming caller-supplied findings.
#[derive(Debug, Clone)]
pub struct TransformationConfig {
    default: TransformationStrategy,
    entities: Option<BTreeSet<String>>,
    overrides: BTreeMap<String, TransformationStrategy>,
    exact_allowlists: BTreeMap<String, BTreeSet<String>>,
    regex_allowlists: BTreeMap<String, Vec<RegexAllowRule>>,
    compiled_regex_allowlists: BTreeMap<String, Vec<CompiledRegexGroup>>,
}

impl TransformationConfig {
    /// Create a configuration which applies one default strategy to all
    /// supplied findings.
    pub fn new(default: TransformationStrategy) -> Self {
        Self {
            default,
            entities: None,
            overrides: BTreeMap::new(),
            exact_allowlists: BTreeMap::new(),
            regex_allowlists: BTreeMap::new(),
            compiled_regex_allowlists: BTreeMap::new(),
        }
    }

    /// Restrict transformation to a non-empty set of exact entity types.
    pub fn with_entities(mut self, entities: Vec<String>) -> Result<Self, PrivacyError> {
        if entities.is_empty() {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::EmptyValue,
                "/entities",
                "entities must contain at least one entity type",
            ));
        }
        let mut selected = BTreeSet::new();
        for (index, entity) in entities.into_iter().enumerate() {
            validate_entity_name(&entity, &format!("/entities/{index}"))?;
            if !selected.insert(entity) {
                return Err(PrivacyError::invalid_configuration(
                    PrivacyErrorReason::DuplicateValue,
                    format!("/entities/{index}"),
                    "entity selection contains a duplicate entity type",
                ));
            }
        }
        self.entities = Some(selected);
        Ok(self)
    }

    /// Add an exact, case-sensitive entity strategy override.
    pub fn with_override(
        mut self,
        entity_type: impl Into<String>,
        strategy: TransformationStrategy,
    ) -> Result<Self, PrivacyError> {
        let entity_type = entity_type.into();
        let path = format!("/overrides/{}", json_pointer_segment(&entity_type));
        validate_entity_name(&entity_type, &path)?;
        if self.overrides.insert(entity_type, strategy).is_some() {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::DuplicateValue,
                path,
                "entity type has more than one strategy override",
            ));
        }
        Ok(self)
    }

    /// Add exact, case-sensitive allowlist values for one entity type.
    pub fn with_exact_allowlist(
        mut self,
        entity_type: impl Into<String>,
        values: Vec<String>,
    ) -> Result<Self, PrivacyError> {
        let entity_type = entity_type.into();
        let path = format!("/allow/exact/{}", json_pointer_segment(&entity_type));
        validate_entity_name(&entity_type, &path)?;
        if values.is_empty() {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::EmptyValue,
                path,
                "exact allowlist must contain at least one value",
            ));
        }
        if self.exact_allowlists.contains_key(&entity_type) {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::DuplicateValue,
                path,
                "entity type has more than one exact allowlist",
            ));
        }
        let mut deduplicated = BTreeSet::new();
        for (index, value) in values.into_iter().enumerate() {
            if value.is_empty() {
                return Err(PrivacyError::invalid_configuration(
                    PrivacyErrorReason::EmptyValue,
                    format!("{path}/{index}"),
                    "exact allowlist values must not be empty",
                ));
            }
            deduplicated.insert(value);
        }
        self.exact_allowlists.insert(entity_type, deduplicated);
        Ok(self)
    }

    /// Add full-match regex allowlist rules for one entity type.
    pub fn with_regex_allowlist(
        mut self,
        entity_type: impl Into<String>,
        rules: Vec<RegexAllowRule>,
    ) -> Result<Self, PrivacyError> {
        let entity_type = entity_type.into();
        let path = format!("/allow/regex/{}", json_pointer_segment(&entity_type));
        validate_entity_name(&entity_type, &path)?;
        if rules.is_empty() {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::EmptyValue,
                path,
                "regex allowlist must contain at least one rule",
            ));
        }
        if self.regex_allowlists.contains_key(&entity_type) {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::DuplicateValue,
                path,
                "entity type has more than one regex allowlist",
            ));
        }
        let rules = rules
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        self.regex_allowlists.insert(entity_type, rules);
        self.compile_regex_allowlists()?;
        Ok(self)
    }

    fn includes(&self, finding: &Finding) -> bool {
        denylist::is_explicit_deny(finding)
            || self
                .entities
                .as_ref()
                .is_none_or(|entities| entities.contains(&finding.entity_type))
    }

    fn allows(&self, finding: &Finding) -> bool {
        if denylist::is_explicit_deny(finding) {
            return false;
        }
        self.exact_allowlists
            .get(&finding.entity_type)
            .is_some_and(|values| values.contains(&finding.matched_text))
            || self
                .compiled_regex_allowlists
                .get(&finding.entity_type)
                .is_some_and(|groups| {
                    groups
                        .iter()
                        .any(|group| group.patterns.is_match(&finding.matched_text))
                })
    }

    fn strategy_for(&self, finding: &Finding) -> &TransformationStrategy {
        self.overrides
            .get(&finding.entity_type)
            .unwrap_or(&self.default)
    }

    fn strategy_path_for(&self, finding: &Finding) -> String {
        if self.overrides.contains_key(&finding.entity_type) {
            format!(
                "/overrides/{}/key_ref",
                json_pointer_segment(&finding.entity_type)
            )
        } else {
            "/default/key_ref".to_owned()
        }
    }

    fn compile_regex_allowlists(&mut self) -> Result<(), PrivacyError> {
        let rule_count: usize = self.regex_allowlists.values().map(Vec::len).sum();
        if rule_count > MAX_REGEX_RULES {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::LimitExceeded,
                "/allow/regex",
                "regex allowlists exceed the maximum of 100 deduplicated rules",
            ));
        }

        let mut source_bytes = 0;
        for (entity_type, rules) in &self.regex_allowlists {
            let entity_path = format!("/allow/regex/{}", json_pointer_segment(entity_type));
            for (index, rule) in rules.iter().enumerate() {
                let pattern_path = format!("{entity_path}/{index}/pattern");
                if rule.pattern.is_empty() {
                    return Err(PrivacyError::invalid_configuration(
                        PrivacyErrorReason::EmptyValue,
                        pattern_path,
                        "regex pattern must not be empty",
                    ));
                }
                if rule.pattern.len() > MAX_REGEX_PATTERN_BYTES {
                    return Err(PrivacyError::invalid_configuration(
                        PrivacyErrorReason::LimitExceeded,
                        pattern_path,
                        "regex pattern exceeds the 1 KiB source limit",
                    ));
                }
                source_bytes += rule.pattern.len();
            }
        }
        if source_bytes > MAX_REGEX_SOURCE_BYTES {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::LimitExceeded,
                "/allow/regex",
                "regex allowlists exceed the 10 KiB aggregate source limit",
            ));
        }

        let mut compiled = BTreeMap::new();
        for (entity_type, rules) in &self.regex_allowlists {
            let entity_path = format!("/allow/regex/{}", json_pointer_segment(entity_type));
            let mut by_case = BTreeMap::<bool, Vec<String>>::new();
            for rule in rules {
                by_case
                    .entry(rule.case_sensitive)
                    .or_default()
                    .push(format!(r"\A(?:{})\z", rule.pattern));
            }

            let mut groups = Vec::new();
            for (case_sensitive, patterns) in by_case {
                let set = RegexSetBuilder::new(patterns)
                    .case_insensitive(!case_sensitive)
                    .size_limit(MAX_COMPILED_REGEX_GROUP_BYTES)
                    .dfa_size_limit(MAX_COMPILED_REGEX_GROUP_BYTES)
                    .build()
                    .map_err(|error| {
                        let reason = match error {
                            regex::Error::CompiledTooBig(_) => PrivacyErrorReason::LimitExceeded,
                            _ => PrivacyErrorReason::InvalidRegex,
                        };
                        PrivacyError::invalid_configuration(
                            reason,
                            &entity_path,
                            "regex allowlist contains an invalid or over-limit pattern",
                        )
                    })?;
                groups.push(CompiledRegexGroup { patterns: set });
            }
            compiled.insert(entity_type.clone(), groups);
        }
        self.compiled_regex_allowlists = compiled;
        Ok(())
    }
}

fn validate_entity_name(entity_type: &str, path: &str) -> Result<(), PrivacyError> {
    if entity_type.trim().is_empty() {
        return Err(PrivacyError::invalid_configuration(
            PrivacyErrorReason::EmptyValue,
            path,
            "entity type must not be empty or whitespace-only",
        ));
    }
    Ok(())
}

fn json_pointer_segment(segment: &str) -> String {
    let mut escaped = String::with_capacity(segment.len());
    push_json_pointer_segment(&mut escaped, segment);
    escaped
}

/// Append one escaped JSON Pointer reference token without an intermediate string.
fn push_json_pointer_segment(pointer: &mut String, segment: &str) {
    if !segment.contains(['~', '/']) {
        pointer.push_str(segment);
        return;
    }
    for character in segment.chars() {
        match character {
            '~' => pointer.push_str("~0"),
            '/' => pointer.push_str("~1"),
            character => pointer.push(character),
        }
    }
}

/// Source syntax used to delimit email candidates. Other detectors are unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScanFormat {
    /// Unstructured text; retain the full supported email local-part alphabet.
    #[default]
    Text,
    /// Environment assignments with optional `export` and quoted values.
    Env,
    /// SQL strings using standard doubled-quote escaping.
    Sql,
}

/// Scanner configuration. German locale aliases activate German detectors,
/// UUIDs are opt-in, and source format controls email boundaries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanConfig {
    locale: Option<String>,
    detect_uuid: bool,
    format: ScanFormat,
    entities: Option<BTreeSet<String>>,
    deny: Vec<LiteralDenyRule>,
}

impl ScanConfig {
    /// Configure explicit literal deny rules, independent of built-in entity selection.
    pub fn with_deny(mut self, rules: Vec<LiteralDenyRule>) -> Self {
        self.deny = rules;
        self
    }

    /// Configured literal deny rules; empty by default.
    pub fn deny(&self) -> &[LiteralDenyRule] {
        &self.deny
    }

    /// Restrict text scanning to exact canonical entity types. Selection only
    /// narrows enabled detectors; locale and UUID activation remain independent.
    pub fn with_entities(mut self, entities: Vec<String>) -> Result<Self, PrivacyError> {
        if entities.is_empty() {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::EmptyValue,
                "/entities",
                "entities must contain at least one entity type",
            ));
        }
        let mut selected = BTreeSet::new();
        for (index, entity) in entities.into_iter().enumerate() {
            let path = format!("/entities/{index}");
            validate_entity_name(&entity, &path)?;
            if !capabilities::text_entity_supported(&entity) {
                return Err(PrivacyError::invalid_configuration(
                    PrivacyErrorReason::InvalidValue,
                    &path,
                    "entity type is not supported by text scanning",
                ));
            }
            if !selected.insert(entity) {
                return Err(PrivacyError::invalid_configuration(
                    PrivacyErrorReason::DuplicateValue,
                    path,
                    "entity selection contains a duplicate entity type",
                ));
            }
        }
        self.entities = Some(selected);
        Ok(self)
    }

    /// Explicit text entity selection, or None for the existing detector defaults.
    pub fn entities(&self) -> Option<&BTreeSet<String>> {
        self.entities.as_ref()
    }

    pub(crate) fn includes_entity(&self, entity: &str) -> bool {
        self.entities
            .as_ref()
            .is_none_or(|entities| entities.contains(entity))
    }

    /// Select source syntax for email boundaries; defaults to unstructured text.
    pub fn with_format(mut self, format: ScanFormat) -> Self {
        self.format = format;
        self
    }

    /// Source syntax used for email boundaries.
    pub fn format(&self) -> ScanFormat {
        self.format
    }

    /// Create scanner configuration using detector defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set a supported locale identifier (trimmed and ASCII case-insensitive).
    pub fn with_locale(mut self, locale: impl Into<String>) -> Result<Self, PrivacyError> {
        let locale = locale.into();
        if locale.trim().is_empty() {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::EmptyValue,
                "/locale",
                "scan locale must not be empty or whitespace-only",
            ));
        }
        if !capabilities::valid_locale(&locale) {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::InvalidValue,
                "/locale",
                "unsupported scan locale",
            ));
        }
        self.locale = Some(locale);
        Ok(self)
    }

    /// Enable detection of canonical UUID identifiers (disabled by default).
    /// UUID syntax alone does not establish that a value is sensitive.
    pub fn with_uuid_detection(mut self, enabled: bool) -> Self {
        self.detect_uuid = enabled;
        self
    }

    /// Whether canonical UUID detection is enabled.
    pub fn uuid_detection_enabled(&self) -> bool {
        self.detect_uuid
    }

    /// Configured locale, when explicitly supplied.
    pub fn locale(&self) -> Option<&str> {
        self.locale.as_deref()
    }
}

/// Configuration for the explicit scan-then-transform convenience operation.
#[derive(Debug, Clone)]
pub struct ScanAndTransformConfig {
    scan: ScanConfig,
    transform: TransformationConfig,
}

impl ScanAndTransformConfig {
    /// Use scanner defaults with a required transformation configuration.
    pub fn new(transform: TransformationConfig) -> Self {
        Self {
            scan: ScanConfig::default(),
            transform,
        }
    }

    /// Supply scanner configuration.
    pub fn with_scan(mut self, scan: ScanConfig) -> Self {
        self.scan = scan;
        self
    }

    /// Scanner settings.
    pub fn scan_config(&self) -> &ScanConfig {
        &self.scan
    }

    /// Transformation settings.
    pub fn transformation_config(&self) -> &TransformationConfig {
        &self.transform
    }
}

/// Parse the canonical serialized transformation envelope.
pub fn parse_transformation_config(
    value: &serde_json::Value,
) -> Result<TransformationConfig, PrivacyError> {
    let object = require_object(value, "", "transformation configuration must be an object")?;
    reject_unknown_fields(object, &["default", "entities", "overrides", "allow"], "")?;
    let default = object.get("default").ok_or_else(|| {
        PrivacyError::invalid_configuration(
            PrivacyErrorReason::MissingField,
            "/default",
            "transformation configuration requires default",
        )
    })?;
    let mut config = TransformationConfig::new(parse_strategy_config(default, "/default")?);

    if let Some(entities) = object.get("entities") {
        let entities = require_array(entities, "/entities", "entities must be an array")?;
        let mut parsed = Vec::with_capacity(entities.len());
        for (index, entity) in entities.iter().enumerate() {
            parsed.push(require_string(
                entity,
                &format!("/entities/{index}"),
                "entity type must be a string",
            )?);
        }
        config = config.with_entities(parsed)?;
    }

    if let Some(overrides) = object.get("overrides") {
        let overrides = require_object(
            overrides,
            "/overrides",
            "strategy overrides must be an object",
        )?;
        for (entity_type, strategy) in overrides {
            let path = format!("/overrides/{}", json_pointer_segment(entity_type));
            config = config.with_override(entity_type, parse_strategy_config(strategy, &path)?)?;
        }
    }

    if let Some(allow) = object.get("allow") {
        let allow = require_object(allow, "/allow", "allow must be an object")?;
        reject_unknown_fields(allow, &["exact", "regex"], "/allow")?;
        if let Some(exact) = allow.get("exact") {
            let exact =
                require_object(exact, "/allow/exact", "exact allowlists must be an object")?;
            for (entity_type, values) in exact {
                let entity_path = format!("/allow/exact/{}", json_pointer_segment(entity_type));
                let values =
                    require_array(values, &entity_path, "exact allowlist must be an array")?;
                let mut parsed = Vec::with_capacity(values.len());
                for (index, value) in values.iter().enumerate() {
                    parsed.push(require_string(
                        value,
                        &format!("{entity_path}/{index}"),
                        "exact allowlist value must be a string",
                    )?);
                }
                config = config.with_exact_allowlist(entity_type, parsed)?;
            }
        }
        if let Some(regex) = allow.get("regex") {
            let regex =
                require_object(regex, "/allow/regex", "regex allowlists must be an object")?;
            for (entity_type, rules) in regex {
                let entity_path = format!("/allow/regex/{}", json_pointer_segment(entity_type));
                let rules = require_array(rules, &entity_path, "regex allowlist must be an array")?;
                let mut parsed = Vec::with_capacity(rules.len());
                for (index, rule) in rules.iter().enumerate() {
                    let path = format!("{entity_path}/{index}");
                    let rule = require_object(rule, &path, "regex rule must be an object")?;
                    reject_unknown_fields(rule, &["pattern", "case_sensitive"], &path)?;
                    let pattern = rule.get("pattern").ok_or_else(|| {
                        PrivacyError::invalid_configuration(
                            PrivacyErrorReason::MissingField,
                            format!("{path}/pattern"),
                            "regex rule requires pattern",
                        )
                    })?;
                    let pattern = require_string(
                        pattern,
                        &format!("{path}/pattern"),
                        "regex pattern must be a string",
                    )?;
                    let case_sensitive = match rule.get("case_sensitive") {
                        None => true,
                        Some(serde_json::Value::Bool(value)) => *value,
                        Some(_) => {
                            return Err(PrivacyError::invalid_configuration(
                                PrivacyErrorReason::InvalidType,
                                format!("{path}/case_sensitive"),
                                "case_sensitive must be a boolean",
                            ));
                        }
                    };
                    parsed.push(RegexAllowRule::new(pattern, case_sensitive));
                }
                config = config.with_regex_allowlist(entity_type, parsed)?;
            }
        }
    }
    Ok(config)
}

/// Parse the canonical divided scan-and-transform envelope.
pub fn parse_scan_and_transform_config(
    value: &serde_json::Value,
) -> Result<ScanAndTransformConfig, PrivacyError> {
    let object = require_object(
        value,
        "",
        "scan-and-transform configuration must be an object",
    )?;
    reject_unknown_fields(object, &["scan", "transform"], "")?;
    let transform = object.get("transform").ok_or_else(|| {
        PrivacyError::invalid_configuration(
            PrivacyErrorReason::MissingField,
            "/transform",
            "scan-and-transform configuration requires transform",
        )
    })?;
    let transform =
        parse_transformation_config(transform).map_err(|error| error.prefixed("/transform"))?;
    let mut combined = ScanAndTransformConfig::new(transform);
    if let Some(scan) = object.get("scan") {
        let scan_config = parse_scan_config(scan).map_err(|error| error.prefixed("/scan"))?;
        combined = combined.with_scan(scan_config);
    }
    Ok(combined)
}

/// Parse canonical scanner configuration.
pub fn parse_scan_config(value: &serde_json::Value) -> Result<ScanConfig, PrivacyError> {
    let object = require_object(value, "", "scan configuration must be an object")?;
    reject_unknown_fields(
        object,
        &["locale", "detect_uuid", "format", "entities", "deny"],
        "",
    )?;
    let mut config = ScanConfig::new();
    if let Some(deny) = object.get("deny") {
        config = config.with_deny(denylist::parse_rules(deny)?);
    }
    if let Some(entities) = object.get("entities") {
        let entities = require_array(entities, "/entities", "entities must be an array")?;
        let mut parsed = Vec::with_capacity(entities.len());
        for (index, entity) in entities.iter().enumerate() {
            parsed.push(require_string(
                entity,
                &format!("/entities/{index}"),
                "entity type must be a string",
            )?);
        }
        config = config.with_entities(parsed)?;
    }
    if let Some(format) = object.get("format") {
        config = config.with_format(parse_scan_format(format)?);
    }
    if let Some(enabled) = object.get("detect_uuid") {
        config = config.with_uuid_detection(parse_uuid_detection(enabled)?);
    }
    if let Some(locale) = object.get("locale") {
        let locale = require_string(locale, "/locale", "scan locale must be a string")?;
        config = config.with_locale(locale)?;
    }
    Ok(config)
}

fn parse_scan_format(value: &serde_json::Value) -> Result<ScanFormat, PrivacyError> {
    let format = require_string(value, "/format", "scan format must be a string")?;
    match format.as_str() {
        "text" => Ok(ScanFormat::Text),
        "env" => Ok(ScanFormat::Env),
        "sql" => Ok(ScanFormat::Sql),
        _ => Err(PrivacyError::invalid_configuration(
            PrivacyErrorReason::InvalidValue,
            "/format",
            "scan format must be text, env, or sql",
        )),
    }
}

fn parse_uuid_detection(value: &serde_json::Value) -> Result<bool, PrivacyError> {
    value.as_bool().ok_or_else(|| {
        PrivacyError::invalid_configuration(
            PrivacyErrorReason::InvalidType,
            "/detect_uuid",
            "detect_uuid must be a boolean",
        )
    })
}

/// Parse the canonical request-level authorization context.
pub fn parse_privacy_context(value: &serde_json::Value) -> Result<PrivacyContext, PrivacyError> {
    let object = require_object(value, "/context", "context must be an object")?;
    reject_unknown_fields(object, &["scope"], "/context")?;
    let scope = object.get("scope").ok_or_else(|| {
        PrivacyError::invalid_configuration(
            PrivacyErrorReason::MissingField,
            "/context/scope",
            "token operations require scope",
        )
    })?;
    let scope = require_string(scope, "/context/scope", "scope must be a string")?;
    PrivacyContext::new(scope)
}

fn parse_strategy_config(
    value: &serde_json::Value,
    path: &str,
) -> Result<TransformationStrategy, PrivacyError> {
    let object = require_object(value, path, "strategy configuration must be an object")?;
    let strategy_path = format!("{path}/strategy");
    let strategy = object.get("strategy").ok_or_else(|| {
        PrivacyError::invalid_configuration(
            PrivacyErrorReason::MissingField,
            &strategy_path,
            "strategy configuration requires strategy",
        )
    })?;
    let strategy = require_string(strategy, &strategy_path, "strategy must be a string")?;
    match strategy.as_str() {
        "redact" => {
            reject_unknown_fields(object, &["strategy"], path)?;
            Ok(TransformationStrategy::Redact)
        }
        "remove" => {
            reject_unknown_fields(object, &["strategy"], path)?;
            Ok(TransformationStrategy::Remove)
        }
        "mask" => {
            reject_unknown_fields(object, &["strategy", "character", "reveal"], path)?;
            let character = match object.get("character") {
                None => '*',
                Some(value) => {
                    let value = require_string(
                        value,
                        &format!("{path}/character"),
                        "mask character must be a string",
                    )?;
                    let mut characters = value.chars();
                    characters
                        .next()
                        .filter(|_| characters.next().is_none())
                        .ok_or_else(|| {
                            PrivacyError::invalid_configuration(
                                PrivacyErrorReason::InvalidValue,
                                format!("{path}/character"),
                                "mask character must contain exactly one code point",
                            )
                        })?
                }
            };
            let reveal = match object.get("reveal") {
                None => MaskReveal::None,
                Some(value) => {
                    let reveal_path = format!("{path}/reveal");
                    let reveal =
                        require_object(value, &reveal_path, "mask reveal must be an object")?;
                    reject_unknown_fields(reveal, &["direction", "count"], &reveal_path)?;
                    let direction = reveal.get("direction").ok_or_else(|| {
                        PrivacyError::invalid_configuration(
                            PrivacyErrorReason::MissingField,
                            format!("{reveal_path}/direction"),
                            "mask reveal requires direction",
                        )
                    })?;
                    let direction = require_string(
                        direction,
                        &format!("{reveal_path}/direction"),
                        "mask reveal direction must be a string",
                    )?;
                    let count = reveal.get("count").ok_or_else(|| {
                        PrivacyError::invalid_configuration(
                            PrivacyErrorReason::MissingField,
                            format!("{reveal_path}/count"),
                            "mask reveal requires count",
                        )
                    })?;
                    let count = count
                        .as_u64()
                        .and_then(|count| usize::try_from(count).ok())
                        .ok_or_else(|| {
                            PrivacyError::invalid_configuration(
                                PrivacyErrorReason::InvalidValue,
                                format!("{reveal_path}/count"),
                                "mask reveal count must be a non-negative integer",
                            )
                        })?;
                    match direction.as_str() {
                        "first" => MaskReveal::First(count),
                        "last" => MaskReveal::Last(count),
                        _ => {
                            return Err(PrivacyError::invalid_configuration(
                                PrivacyErrorReason::InvalidValue,
                                format!("{reveal_path}/direction"),
                                "mask reveal direction must be first or last",
                            ));
                        }
                    }
                }
            };
            MaskConfig::new(character, reveal)
                .map(TransformationStrategy::Mask)
                .map_err(|_| {
                    PrivacyError::invalid_configuration(
                        PrivacyErrorReason::InvalidValue,
                        format!("{path}/character"),
                        "mask character must not be whitespace or a control character",
                    )
                })
        }
        "pseudonymize" => {
            reject_unknown_fields(object, &["strategy", "key_ref", "key_version"], path)?;
            let key_ref_path = format!("{path}/key_ref");
            let key_ref = object.get("key_ref").ok_or_else(|| {
                PrivacyError::invalid_configuration(
                    PrivacyErrorReason::MissingField,
                    &key_ref_path,
                    "pseudonymization requires key_ref",
                )
            })?;
            let key_ref = require_string(key_ref, &key_ref_path, "key_ref must be a string")?;
            let key_version = object
                .get("key_version")
                .map(|value| {
                    require_string(
                        value,
                        &format!("{path}/key_version"),
                        "key_version must be a string",
                    )
                })
                .transpose()?;
            PseudonymizeConfig::new(key_ref, key_version)
                .map(TransformationStrategy::Pseudonymize)
                .map_err(|error| match error {
                    PseudonymizeConfigError::EmptyKeyRef => PrivacyError::invalid_configuration(
                        PrivacyErrorReason::EmptyValue,
                        key_ref_path,
                        "key_ref must not be empty or whitespace-only",
                    ),
                    PseudonymizeConfigError::EmptyKeyVersion => {
                        PrivacyError::invalid_configuration(
                            PrivacyErrorReason::EmptyValue,
                            format!("{path}/key_version"),
                            "key_version must not be empty or whitespace-only",
                        )
                    }
                })
        }
        "tokenize" => {
            reject_unknown_fields(object, &["strategy", "token_ref"], path)?;
            let token_ref_path = format!("{path}/token_ref");
            let token_ref = object.get("token_ref").ok_or_else(|| {
                PrivacyError::invalid_configuration(
                    PrivacyErrorReason::MissingField,
                    &token_ref_path,
                    "tokenization requires token_ref",
                )
            })?;
            let token_ref =
                require_string(token_ref, &token_ref_path, "token_ref must be a string")?;
            TokenizeConfig::new(token_ref)
                .map(TransformationStrategy::Tokenize)
                .map_err(|_| {
                    PrivacyError::invalid_configuration(
                        PrivacyErrorReason::EmptyValue,
                        token_ref_path,
                        "token_ref must not be empty or whitespace-only",
                    )
                })
        }
        _ => Err(PrivacyError::invalid_configuration(
            PrivacyErrorReason::InvalidValue,
            strategy_path,
            "strategy must be redact, mask, remove, pseudonymize, or tokenize",
        )),
    }
}

fn require_object<'a>(
    value: &'a serde_json::Value,
    path: &str,
    message: &str,
) -> Result<&'a serde_json::Map<String, serde_json::Value>, PrivacyError> {
    value.as_object().ok_or_else(|| {
        PrivacyError::invalid_configuration(PrivacyErrorReason::InvalidType, path, message)
    })
}

fn require_array<'a>(
    value: &'a serde_json::Value,
    path: &str,
    message: &str,
) -> Result<&'a [serde_json::Value], PrivacyError> {
    value.as_array().map(Vec::as_slice).ok_or_else(|| {
        PrivacyError::invalid_configuration(PrivacyErrorReason::InvalidType, path, message)
    })
}

fn require_string(
    value: &serde_json::Value,
    path: &str,
    message: &str,
) -> Result<String, PrivacyError> {
    value.as_str().map(str::to_owned).ok_or_else(|| {
        PrivacyError::invalid_configuration(PrivacyErrorReason::InvalidType, path, message)
    })
}

fn reject_unknown_fields(
    object: &serde_json::Map<String, serde_json::Value>,
    allowed: &[&str],
    path: &str,
) -> Result<(), PrivacyError> {
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(PrivacyError::invalid_configuration(
                PrivacyErrorReason::UnknownField,
                format!("{path}/{}", json_pointer_segment(key)),
                "configuration contains an unknown field",
            ));
        }
    }
    Ok(())
}

/// Configuration for character masking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaskConfig {
    character: char,
    reveal: MaskReveal,
}

/// Portion of a finding preserved by character masking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskReveal {
    /// Reveal no source code points.
    None,
    /// Reveal the requested number of leading code points.
    First(usize),
    /// Reveal the requested number of trailing code points.
    Last(usize),
}

/// Reason a masking configuration is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskConfigError {
    /// The masking character is whitespace or a control character.
    InvalidCharacter,
}

impl std::fmt::Display for MaskConfigError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCharacter => {
                formatter.write_str("mask character must not be whitespace or a control character")
            }
        }
    }
}

impl std::error::Error for MaskConfigError {}

impl MaskConfig {
    /// Create a validated masking configuration.
    pub fn new(character: char, reveal: MaskReveal) -> Result<Self, MaskConfigError> {
        if character.is_whitespace() || character.is_control() {
            return Err(MaskConfigError::InvalidCharacter);
        }
        Ok(Self { character, reveal })
    }

    /// Character used to replace hidden source code points.
    pub fn character(self) -> char {
        self.character
    }

    /// Portion of the source finding that remains visible.
    pub fn reveal(self) -> MaskReveal {
        self.reveal
    }
}

impl Default for MaskConfig {
    fn default() -> Self {
        Self {
            character: '*',
            reveal: MaskReveal::None,
        }
    }
}

/// One provider key requested by a prepared transformation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeySelector {
    config: PseudonymizeConfig,
    path: String,
}

impl KeySelector {
    /// Provider-specific key reference.
    pub fn key_ref(&self) -> &str {
        self.config.key_ref()
    }

    /// Requested key version or alias, when supplied.
    pub fn key_version(&self) -> Option<&str> {
        self.config.key_version()
    }

    /// Configuration path used for sanitized provider errors.
    pub fn path(&self) -> &str {
        &self.path
    }
}

/// Resolved provider response containing short-lived secret key material.
pub struct ResolvedKey {
    key: Vec<u8>,
    resolved_version: String,
}

impl ResolvedKey {
    /// Create a provider response. The manager validates its contents before
    /// any transformation is applied.
    pub fn new(key: Vec<u8>, resolved_version: impl Into<String>) -> Self {
        Self {
            key,
            resolved_version: resolved_version.into(),
        }
    }

    fn key(&self) -> &[u8] {
        &self.key
    }

    /// Concrete provider version used for this response.
    pub fn resolved_version(&self) -> &str {
        &self.resolved_version
    }
}

impl std::fmt::Debug for ResolvedKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ResolvedKey")
            .field("key", &"[REDACTED]")
            .field("resolved_version", &self.resolved_version)
            .finish()
    }
}

impl Drop for ResolvedKey {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

/// Provider failure category independent of any cloud SDK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyProviderErrorKind {
    NotFound,
    AccessDenied,
    Unavailable,
    ProviderError,
}

/// Sanitized failure returned by a key provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyProviderError {
    kind: KeyProviderErrorKind,
}

impl KeyProviderError {
    /// Create a sanitized provider failure.
    pub fn new(kind: KeyProviderErrorKind) -> Self {
        Self { kind }
    }

    /// Stable provider failure category.
    pub fn kind(self) -> KeyProviderErrorKind {
        self.kind
    }
}

impl std::fmt::Display for KeyProviderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("key provider could not resolve the requested key")
    }
}

impl std::error::Error for KeyProviderError {}

/// Future returned by a vendor-neutral asynchronous key provider.
pub type KeyProviderFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ResolvedKey, KeyProviderError>> + Send + 'a>>;

/// Runtime boundary for resolving pseudonymization key references.
pub trait KeyProvider: Send + Sync {
    /// Whether this value represents an available provider capability.
    fn is_configured(&self) -> bool {
        true
    }

    /// Resolve one key selector. Provider implementations own retries,
    /// timeouts, authentication, decoding, and optional caching.
    fn resolve_key(&self, selector: KeySelector) -> KeyProviderFuture<'_>;
}

/// One source value submitted to a token provider. Equal values remain
/// separate items so providers may issue fresh tokens.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenizeItem {
    id: String,
    exact_value: String,
    token_ref: String,
}

impl TokenizeItem {
    /// Request-local correlation identifier.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Exact selected source value.
    pub fn exact_value(&self) -> &str {
        &self.exact_value
    }

    /// Provider-defined profile reference.
    pub fn token_ref(&self) -> &str {
        &self.token_ref
    }
}

impl std::fmt::Debug for TokenizeItem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TokenizeItem")
            .field("id", &self.id)
            .field("exact_value", &"[REDACTED]")
            .field("token_ref", &self.token_ref)
            .finish()
    }
}

/// Opaque token material returned for one tokenization item.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenizeResult {
    id: String,
    payload: Vec<u8>,
    resolved_version: String,
}

impl TokenizeResult {
    /// Construct an untrusted provider response for validation by the core.
    pub fn new(
        id: impl Into<String>,
        payload: Vec<u8>,
        resolved_version: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            payload,
            resolved_version: resolved_version.into(),
        }
    }

    /// Request-local correlation identifier.
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl std::fmt::Debug for TokenizeResult {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TokenizeResult")
            .field("id", &self.id)
            .field("payload", &"[REDACTED]")
            .field("resolved_version", &self.resolved_version)
            .finish()
    }
}

/// One deduplicated canonical token submitted for restoration.
#[derive(Clone, PartialEq, Eq)]
pub struct RestoreItem {
    id: String,
    token_ref: String,
    resolved_version: String,
    payload: Vec<u8>,
}

impl RestoreItem {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn token_ref(&self) -> &str {
        &self.token_ref
    }
    pub fn resolved_version(&self) -> &str {
        &self.resolved_version
    }
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

impl std::fmt::Debug for RestoreItem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RestoreItem")
            .field("id", &self.id)
            .field("token_ref", &self.token_ref)
            .field("resolved_version", &self.resolved_version)
            .field("payload", &"[REDACTED]")
            .finish()
    }
}

/// Restored plaintext returned for one provider request item.
#[derive(Clone, PartialEq, Eq)]
pub struct RestoredValue {
    id: String,
    value: String,
}

impl RestoredValue {
    pub fn new(id: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            value: value.into(),
        }
    }
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl std::fmt::Debug for RestoredValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RestoredValue")
            .field("id", &self.id)
            .field("value", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenProviderErrorKind {
    NotFound,
    Expired,
    AccessDenied,
    Unavailable,
    ProviderError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenProviderError {
    kind: TokenProviderErrorKind,
}

impl TokenProviderError {
    pub fn new(kind: TokenProviderErrorKind) -> Self {
        Self { kind }
    }
    pub fn kind(self) -> TokenProviderErrorKind {
        self.kind
    }
}

impl std::fmt::Display for TokenProviderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("token provider could not complete the request")
    }
}

impl std::error::Error for TokenProviderError {}

pub type TokenizeProviderFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<TokenizeResult>, TokenProviderError>> + Send + 'a>>;
pub type RestoreProviderFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<RestoredValue>, TokenProviderError>> + Send + 'a>>;

/// Vendor-neutral asynchronous boundary for reversible token operations.
pub trait TokenProvider: Send + Sync {
    /// Whether this value represents an available provider capability.
    fn is_configured(&self) -> bool {
        true
    }

    fn tokenize_batch(&self, scope: &str, items: Vec<TokenizeItem>) -> TokenizeProviderFuture<'_>;
    fn restore_batch(&self, scope: &str, items: Vec<RestoreItem>) -> RestoreProviderFuture<'_>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoTokenProvider;

#[derive(Debug, Clone, Copy, Default)]
pub struct NoKeyProvider;

impl KeyProvider for NoKeyProvider {
    fn is_configured(&self) -> bool {
        false
    }

    fn resolve_key(&self, _selector: KeySelector) -> KeyProviderFuture<'_> {
        Box::pin(async { Err(KeyProviderError::new(KeyProviderErrorKind::ProviderError)) })
    }
}

impl TokenProvider for NoTokenProvider {
    fn is_configured(&self) -> bool {
        false
    }

    fn tokenize_batch(
        &self,
        _scope: &str,
        _items: Vec<TokenizeItem>,
    ) -> TokenizeProviderFuture<'_> {
        Box::pin(async {
            Err(TokenProviderError::new(
                TokenProviderErrorKind::ProviderError,
            ))
        })
    }

    fn restore_batch(&self, _scope: &str, _items: Vec<RestoreItem>) -> RestoreProviderFuture<'_> {
        Box::pin(async {
            Err(TokenProviderError::new(
                TokenProviderErrorKind::ProviderError,
            ))
        })
    }
}

/// Provider-backed privacy operation manager.
#[derive(Debug)]
pub struct PrivacyManager<P, T = NoTokenProvider> {
    provider: P,
    token_provider: T,
}

impl<P> PrivacyManager<P> {
    /// Create a manager with one runtime provider.
    pub fn new(provider: P) -> Self {
        Self {
            provider,
            token_provider: NoTokenProvider,
        }
    }

    /// Borrow the configured provider.
    pub fn provider(&self) -> &P {
        &self.provider
    }

    /// Add reversible token capability without changing the key provider.
    pub fn with_token_provider<T>(self, token_provider: T) -> PrivacyManager<P, T> {
        PrivacyManager {
            provider: self.provider,
            token_provider,
        }
    }
}

impl<T> PrivacyManager<NoKeyProvider, T> {
    /// Create a manager that supports token operations but no pseudonymization.
    pub fn token_provider_only(token_provider: T) -> Self {
        Self {
            provider: NoKeyProvider,
            token_provider,
        }
    }
}

impl<P, T> PrivacyManager<P, T> {
    /// Borrow the configured token provider or marker capability.
    pub fn token_provider(&self) -> &T {
        &self.token_provider
    }
}

/// One transformation applied to the source text.
#[derive(Debug, Clone, PartialEq)]
pub struct Transformation {
    /// Canonical PII type of the source finding.
    pub entity_type: String,
    /// Source range in UTF-8 bytes.
    pub source_byte_range: TextRange,
    /// Source range in Unicode code points.
    pub source_codepoint_range: TextRange,
    /// Detector confidence, when available.
    pub confidence: Option<f32>,
    /// Stable detector name.
    pub detector_name: String,
    /// Detector implementation version, when available.
    pub detector_version: Option<String>,
    /// Strategy applied to the finding.
    pub strategy: TransformationStrategy,
    /// Exact replacement inserted into the output text.
    pub replacement: String,
    /// Range of the replacement in UTF-8 bytes in the output text.
    pub output_byte_range: TextRange,
    /// Range of the replacement in Unicode code points in the output text.
    pub output_codepoint_range: TextRange,
    /// Provider-specific key reference for pseudonymization only.
    pub key_ref: Option<String>,
    /// Concrete provider version for pseudonymization only.
    pub resolved_key_version: Option<String>,
    /// Provider profile reference for tokenization only.
    pub token_ref: Option<String>,
    /// Concrete provider profile version for tokenization only.
    pub resolved_token_version: Option<String>,
}

/// Text and audit records produced by a transformation.
#[derive(Debug, Clone, PartialEq)]
pub struct TransformResult {
    /// Transformed text.
    pub text: String,
    /// Applied transformations in source document order.
    pub transformations: Vec<Transformation>,
}

/// One token replacement applied while restoring a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restoration {
    pub source_byte_range: TextRange,
    pub source_codepoint_range: TextRange,
    pub output_byte_range: TextRange,
    pub output_codepoint_range: TextRange,
    pub token_ref: String,
    pub resolved_token_version: String,
}

/// Restored text and non-secret range metadata.
#[derive(Clone, PartialEq, Eq)]
pub struct RestoreResult {
    pub text: String,
    pub restorations: Vec<Restoration>,
}

impl std::fmt::Debug for RestoreResult {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RestoreResult")
            .field("text", &"[REDACTED]")
            .field("restorations", &self.restorations)
            .finish()
    }
}

/// Reason a caller-supplied finding is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindingValidationError {
    /// The UTF-8 byte range is empty or reversed.
    EmptyOrReversedByteRange,
    /// The UTF-8 byte range extends beyond the source text.
    ByteRangeOutOfBounds,
    /// A UTF-8 byte offset does not fall on a character boundary.
    InvalidUtf8Boundary,
    /// The Unicode code-point range is empty or reversed.
    EmptyOrReversedCodepointRange,
    /// The Unicode code-point range extends beyond the source text.
    CodepointRangeOutOfBounds,
    /// The byte and code-point ranges select different source spans.
    InconsistentRanges,
    /// `matched_text` differs from the source substring selected by the range.
    MatchedTextMismatch,
    /// The entity label cannot be used safely in a redaction marker.
    InvalidEntityType,
    /// Confidence is non-finite or outside `0.0..=1.0`.
    InvalidConfidence,
}

/// Stable top-level category for a privacy-operation error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyErrorCode {
    /// Transformation or scanning configuration is invalid.
    InvalidConfiguration,
    /// One caller-supplied finding is invalid.
    InvalidFinding,
    /// Overlap selection cannot preserve all eligible source coverage.
    ReviewConflict,
    /// Pseudonymization was selected without a runtime provider.
    KeyProviderRequired,
    /// The requested provider key does not exist.
    KeyNotFound,
    /// The provider denied access to the requested key.
    KeyAccessDenied,
    /// The provider is temporarily unavailable.
    KeyProviderUnavailable,
    /// The provider returned malformed or weak key material.
    InvalidKeyMaterial,
    /// The provider failed without a more specific safe category.
    KeyProviderError,
    /// Tokenization was selected without a runtime token provider.
    TokenProviderRequired,
    /// Input contains a malformed canonical token.
    InvalidToken,
    /// Input uses a canonical token version this core does not support.
    UnsupportedTokenVersion,
    /// The requested token does not exist.
    TokenNotFound,
    /// The requested token has expired.
    TokenExpired,
    /// The token provider denied restoration.
    TokenAccessDenied,
    /// The token provider returned malformed material.
    InvalidTokenMaterial,
    /// The token provider is temporarily unavailable.
    TokenProviderUnavailable,
    /// The token provider failed without a more specific safe category.
    TokenProviderError,
    /// The selected runtime intentionally cannot execute this strategy.
    UnsupportedStrategy,
    /// An unexpected non-caller-correctable failure occurred.
    InternalError,
}

impl PrivacyErrorCode {
    pub const ALL: [Self; 20] = [
        Self::InvalidConfiguration,
        Self::InvalidFinding,
        Self::ReviewConflict,
        Self::KeyProviderRequired,
        Self::KeyNotFound,
        Self::KeyAccessDenied,
        Self::KeyProviderUnavailable,
        Self::InvalidKeyMaterial,
        Self::KeyProviderError,
        Self::TokenProviderRequired,
        Self::InvalidToken,
        Self::UnsupportedTokenVersion,
        Self::TokenNotFound,
        Self::TokenExpired,
        Self::TokenAccessDenied,
        Self::InvalidTokenMaterial,
        Self::TokenProviderUnavailable,
        Self::TokenProviderError,
        Self::UnsupportedStrategy,
        Self::InternalError,
    ];

    /// Stable serialized value, reported as the error's `detail`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidConfiguration => "invalid_configuration",
            Self::InvalidFinding => "invalid_finding",
            Self::ReviewConflict => "review_conflict",
            Self::KeyProviderRequired => "key_provider_required",
            Self::KeyNotFound => "key_not_found",
            Self::KeyAccessDenied => "key_access_denied",
            Self::KeyProviderUnavailable => "key_provider_unavailable",
            Self::InvalidKeyMaterial => "invalid_key_material",
            Self::KeyProviderError => "key_provider_error",
            Self::TokenProviderRequired => "token_provider_required",
            Self::InvalidToken => "invalid_token",
            Self::UnsupportedTokenVersion => "unsupported_token_version",
            Self::TokenNotFound => "token_not_found",
            Self::TokenExpired => "token_expired",
            Self::TokenAccessDenied => "token_access_denied",
            Self::InvalidTokenMaterial => "invalid_token_material",
            Self::TokenProviderUnavailable => "token_provider_unavailable",
            Self::TokenProviderError => "token_provider_error",
            Self::UnsupportedStrategy => "unsupported_strategy",
            Self::InternalError => "internal_error",
        }
    }

    /// Catalog code for this failure.
    pub fn code(self) -> errors::Code {
        use errors::Code;
        match self {
            Self::InvalidConfiguration => Code::ScanInvalidSettings,
            Self::ReviewConflict => Code::ReviewOverlappingFindings,
            Self::KeyNotFound
            | Self::KeyAccessDenied
            | Self::KeyProviderUnavailable
            | Self::InvalidKeyMaterial
            | Self::KeyProviderError => Code::KeyUnavailable,
            Self::InvalidToken => Code::PlaceholderInvalid,
            Self::UnsupportedTokenVersion => Code::PlaceholderUnsupportedVersion,
            Self::TokenNotFound => Code::PlaceholderUnknown,
            Self::TokenExpired => Code::TokenExpired,
            Self::TokenAccessDenied
            | Self::InvalidTokenMaterial
            | Self::TokenProviderUnavailable
            | Self::TokenProviderError => Code::TokenUnavailable,
            Self::InvalidFinding
            | Self::KeyProviderRequired
            | Self::TokenProviderRequired
            | Self::UnsupportedStrategy => Code::InternalInvalidRequest,
            Self::InternalError => Code::InternalUnexpected,
        }
    }
}

/// Stable machine-readable reason for a caller-correctable error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyErrorReason {
    MissingField,
    UnknownField,
    InvalidType,
    InvalidValue,
    EmptyValue,
    DuplicateValue,
    InvalidRegex,
    LimitExceeded,
    MatchedTextMismatch,
    InconsistentRanges,
    OutOfBounds,
    InvalidBoundary,
    InvalidConfidence,
}

impl PrivacyErrorReason {
    /// Stable serialized value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingField => "missing_field",
            Self::UnknownField => "unknown_field",
            Self::InvalidType => "invalid_type",
            Self::InvalidValue => "invalid_value",
            Self::EmptyValue => "empty_value",
            Self::DuplicateValue => "duplicate_value",
            Self::InvalidRegex => "invalid_regex",
            Self::LimitExceeded => "limit_exceeded",
            Self::MatchedTextMismatch => "matched_text_mismatch",
            Self::InconsistentRanges => "inconsistent_ranges",
            Self::OutOfBounds => "out_of_bounds",
            Self::InvalidBoundary => "invalid_boundary",
            Self::InvalidConfidence => "invalid_confidence",
        }
    }
}

/// A privacy operation could not be completed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacyError {
    code: PrivacyErrorCode,
    reason: Option<PrivacyErrorReason>,
    path: Option<String>,
    finding_index: Option<usize>,
    message: String,
}

impl PrivacyError {
    fn review_conflict(finding_index: usize) -> Self {
        Self {
            code: PrivacyErrorCode::ReviewConflict,
            reason: None,
            path: Some(format!("/findings/{finding_index}")),
            finding_index: Some(finding_index),
            message: "overlapping findings require review before transformation".to_owned(),
        }
    }
    fn invalid_configuration(
        reason: PrivacyErrorReason,
        path: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: PrivacyErrorCode::InvalidConfiguration,
            reason: Some(reason),
            path: Some(path.into()),
            finding_index: None,
            message: message.into(),
        }
    }

    fn invalid_finding(finding_index: usize, kind: FindingValidationError) -> Self {
        let (reason, suffix, message) = match kind {
            FindingValidationError::EmptyOrReversedByteRange => (
                PrivacyErrorReason::InvalidValue,
                "byte_range",
                "finding byte range must be non-empty and increasing",
            ),
            FindingValidationError::ByteRangeOutOfBounds => (
                PrivacyErrorReason::OutOfBounds,
                "byte_range",
                "finding byte range is outside the source text",
            ),
            FindingValidationError::InvalidUtf8Boundary => (
                PrivacyErrorReason::InvalidBoundary,
                "byte_range",
                "finding byte range does not use UTF-8 boundaries",
            ),
            FindingValidationError::EmptyOrReversedCodepointRange => (
                PrivacyErrorReason::InvalidValue,
                "codepoint_range",
                "finding code-point range must be non-empty and increasing",
            ),
            FindingValidationError::CodepointRangeOutOfBounds => (
                PrivacyErrorReason::OutOfBounds,
                "codepoint_range",
                "finding code-point range is outside the source text",
            ),
            FindingValidationError::InconsistentRanges => (
                PrivacyErrorReason::InconsistentRanges,
                "codepoint_range",
                "finding byte and code-point ranges select different text",
            ),
            FindingValidationError::MatchedTextMismatch => (
                PrivacyErrorReason::MatchedTextMismatch,
                "matched_text",
                "finding text does not match the selected source span",
            ),
            FindingValidationError::InvalidEntityType => (
                PrivacyErrorReason::InvalidValue,
                "entity_type",
                "finding entity type must contain only letters, digits, underscores or hyphens",
            ),
            FindingValidationError::InvalidConfidence => (
                PrivacyErrorReason::InvalidConfidence,
                "confidence",
                "finding confidence must be finite and in 0.0..=1.0",
            ),
        };
        Self {
            code: PrivacyErrorCode::InvalidFinding,
            reason: Some(reason),
            path: Some(format!("/findings/{finding_index}/{suffix}")),
            finding_index: Some(finding_index),
            message: message.to_owned(),
        }
    }

    fn key_error(code: PrivacyErrorCode, path: impl Into<String>, message: &'static str) -> Self {
        Self {
            code,
            reason: None,
            path: Some(path.into()),
            finding_index: None,
            message: message.to_owned(),
        }
    }

    fn provider_required(path: impl Into<String>) -> Self {
        Self::key_error(
            PrivacyErrorCode::KeyProviderRequired,
            path,
            "pseudonymization requires a runtime key provider",
        )
    }

    fn invalid_key_material(path: impl Into<String>) -> Self {
        Self::key_error(
            PrivacyErrorCode::InvalidKeyMaterial,
            path,
            "key provider returned invalid key material",
        )
    }

    fn token_error(code: PrivacyErrorCode, message: &'static str) -> Self {
        Self {
            code,
            reason: None,
            path: None,
            finding_index: None,
            message: message.to_owned(),
        }
    }

    fn token_provider_required(path: impl Into<String>) -> Self {
        Self::key_error(
            PrivacyErrorCode::TokenProviderRequired,
            path,
            "tokenization requires a runtime token provider and request scope",
        )
    }

    fn invalid_token() -> Self {
        Self::token_error(
            PrivacyErrorCode::InvalidToken,
            "input contains an invalid token",
        )
    }

    fn unsupported_token_version() -> Self {
        Self::token_error(
            PrivacyErrorCode::UnsupportedTokenVersion,
            "input contains an unsupported token version",
        )
    }

    fn invalid_token_material() -> Self {
        Self::token_error(
            PrivacyErrorCode::InvalidTokenMaterial,
            "token provider returned invalid token material",
        )
    }

    fn from_token_provider_error(error: TokenProviderError) -> Self {
        let (code, message) = match error.kind() {
            TokenProviderErrorKind::NotFound => {
                (PrivacyErrorCode::TokenNotFound, "token was not found")
            }
            TokenProviderErrorKind::Expired => {
                (PrivacyErrorCode::TokenExpired, "token has expired")
            }
            TokenProviderErrorKind::AccessDenied => (
                PrivacyErrorCode::TokenAccessDenied,
                "token access was denied",
            ),
            TokenProviderErrorKind::Unavailable => (
                PrivacyErrorCode::TokenProviderUnavailable,
                "token provider is temporarily unavailable",
            ),
            TokenProviderErrorKind::ProviderError => (
                PrivacyErrorCode::TokenProviderError,
                "token provider could not complete the request",
            ),
        };
        Self::token_error(code, message)
    }

    fn internal(message: &'static str) -> Self {
        Self {
            code: PrivacyErrorCode::InternalError,
            reason: None,
            path: None,
            finding_index: None,
            message: message.to_owned(),
        }
    }

    fn from_provider_error(path: impl Into<String>, error: KeyProviderError) -> Self {
        let (code, message) = match error.kind() {
            KeyProviderErrorKind::NotFound => (
                PrivacyErrorCode::KeyNotFound,
                "key provider could not find the requested key",
            ),
            KeyProviderErrorKind::AccessDenied => (
                PrivacyErrorCode::KeyAccessDenied,
                "key provider denied access to the requested key",
            ),
            KeyProviderErrorKind::Unavailable => (
                PrivacyErrorCode::KeyProviderUnavailable,
                "key provider is temporarily unavailable",
            ),
            KeyProviderErrorKind::ProviderError => (
                PrivacyErrorCode::KeyProviderError,
                "key provider could not resolve the requested key",
            ),
        };
        Self::key_error(code, path, message)
    }

    /// Create a structured unsupported-strategy error for a binding that
    /// intentionally cannot execute a canonical strategy.
    pub fn unsupported_strategy(path: impl Into<String>) -> Self {
        Self::key_error(
            PrivacyErrorCode::UnsupportedStrategy,
            path,
            "the selected runtime does not support this provider-backed strategy",
        )
    }

    fn prefixed(mut self, prefix: &str) -> Self {
        if let Some(path) = &mut self.path {
            *path = format!("{prefix}{path}");
        }
        self
    }

    /// Stable top-level category.
    pub fn code(&self) -> PrivacyErrorCode {
        self.code
    }

    /// Stable caller-correctable reason, when applicable.
    pub fn reason(&self) -> Option<PrivacyErrorReason> {
        self.reason
    }

    /// RFC 6901 request path, when applicable.
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// Invalid finding index, when applicable.
    pub fn finding_index(&self) -> Option<usize> {
        self.finding_index
    }
}

impl std::fmt::Display for PrivacyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for PrivacyError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Label {
    AccountNumber,
    ApiKey,
    CredentialUri,
    Email,
    Phone,
    Ssn,
    StreetAddress,
    CreditCard,
    IpAddress,
    Date,
    ZipCode,
    BearerToken,
    Jwt,
    PrivateKey,
    UsRoutingNumber,
    Npi,
    DeIban,
    DeVatId,
    DeTaxId,
    DeSocialSecurityNumber,
    DePostalCode,
    DePassportNumber,
    DeResidencePermitNumber,
    Uuid,
}

/// define a helper function for Label
impl Label {
    fn as_str(self) -> &'static str {
        match self {
            Label::AccountNumber => "ACCOUNT_NUMBER",
            Label::ApiKey => "API_KEY",
            Label::CredentialUri => "CREDENTIAL_URI",
            Label::Email => "EMAIL",
            Label::Phone => "PHONE",
            Label::Ssn => "SSN",
            Label::StreetAddress => "STREET_ADDRESS",
            Label::CreditCard => "CREDIT_CARD",
            Label::IpAddress => "IP_ADDRESS",
            Label::Date => "DATE",
            Label::ZipCode => "ZIP_CODE",
            Label::BearerToken => "BEARER_TOKEN",
            Label::Jwt => "JWT",
            Label::PrivateKey => "PRIVATE_KEY",
            Label::Uuid => "UUID",
            Label::UsRoutingNumber => "US_ROUTING_NUMBER",
            Label::Npi => "NPI",
            Label::DeIban => "DE_IBAN",
            Label::DeVatId => "DE_VAT_ID",
            Label::DeTaxId => "DE_TAX_ID",
            Label::DeSocialSecurityNumber => "DE_SOCIAL_SECURITY_NUMBER",
            Label::DePostalCode => "DE_POSTAL_CODE",
            Label::DePassportNumber => "DE_PASSPORT_NUMBER",
            Label::DeResidencePermitNumber => "DE_RESIDENCE_PERMIT_NUMBER",
        }
    }

    fn detector_name(self) -> &'static str {
        match self {
            Label::AccountNumber => "datafog-core/account-number",
            Label::ApiKey => "datafog-core/api-key",
            Label::CredentialUri => "datafog-core/credential-uri",
            Label::Email => "datafog-core/email",
            Label::Phone => "datafog-core/phone",
            Label::Ssn => "datafog-core/ssn",
            Label::StreetAddress => "datafog-core/street-address",
            Label::CreditCard => "datafog-core/credit-card",
            Label::IpAddress => "datafog-core/ip-address",
            Label::Date => "datafog-core/date",
            Label::ZipCode => "datafog-core/zip-code",
            Label::BearerToken => "datafog-core/bearer-token",
            Label::Jwt => "datafog-core/jwt",
            Label::PrivateKey => "datafog-core/private-key",
            Label::Uuid => "datafog-core/uuid",
            Label::UsRoutingNumber => "datafog-core/us-routing-number",
            Label::Npi => "datafog-core/npi",
            Label::DeIban => "datafog-core/de-iban",
            Label::DeVatId => "datafog-core/de-vat-id",
            Label::DeTaxId => "datafog-core/de-tax-id",
            Label::DeSocialSecurityNumber => "datafog-core/de-social-security-number",
            Label::DePostalCode => "datafog-core/de-postal-code",
            Label::DePassportNumber => "datafog-core/de-passport-number",
            Label::DeResidencePermitNumber => "datafog-core/de-residence-permit-number",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    label: Label,
    start_byte: usize,
    end_byte: usize,
}

/// Scan text for supported PII findings.
pub fn scan(text: &str) -> Vec<Finding> {
    scan_with_config(text, &ScanConfig::default())
}

/// Scan text using explicit detector configuration.
pub fn scan_with_config(text: &str, config: &ScanConfig) -> Vec<Finding> {
    let mut candidates: Vec<Candidate> = Vec::new();
    capabilities::detect(text, config, &mut candidates);
    let mut findings = finalize(text, candidates);
    denylist::append_findings(text, &config.deny, &mut findings);
    findings
}

/// Transform caller-supplied findings without scanning implicitly.
pub fn transform(
    text: &str,
    findings: &[Finding],
    config: &TransformationConfig,
) -> Result<TransformResult, PrivacyError> {
    let selected_findings = select_findings(text, findings, config)?;
    if let Some(selector) = key_selectors(config, &selected_findings).into_iter().next() {
        return Err(PrivacyError::provider_required(selector.path));
    }
    if let Some((_, path)) = tokenization_selections(config, &selected_findings)
        .into_iter()
        .next()
    {
        return Err(PrivacyError::token_provider_required(path));
    }
    apply_transformations(
        text,
        &selected_findings,
        config,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
}

/// Return the distinct provider keys required after validation, filtering,
/// allowlists, duplicate handling, and overlap resolution.
pub fn required_key_selectors(
    text: &str,
    findings: &[Finding],
    config: &TransformationConfig,
) -> Result<Vec<KeySelector>, PrivacyError> {
    let selected_findings = select_findings(text, findings, config)?;
    Ok(key_selectors(config, &selected_findings))
}

/// One resolved key associated with the selector that requested it.
pub struct ResolvedKeyBinding {
    selector: KeySelector,
    key: ResolvedKey,
}

impl ResolvedKeyBinding {
    /// Associate one provider response with its original selector.
    pub fn new(selector: KeySelector, key: ResolvedKey) -> Self {
        Self { selector, key }
    }
}

impl std::fmt::Debug for ResolvedKeyBinding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ResolvedKeyBinding")
            .field("selector", &self.selector)
            .field("key", &self.key)
            .finish()
    }
}

/// Apply a transformation using provider responses already resolved by a thin
/// language binding or another trusted orchestration layer.
pub fn transform_with_resolved_keys(
    text: &str,
    findings: &[Finding],
    config: &TransformationConfig,
    resolved_keys: Vec<ResolvedKeyBinding>,
) -> Result<TransformResult, PrivacyError> {
    let selected_findings = select_findings(text, findings, config)?;
    let selectors = key_selectors(config, &selected_findings);
    let resolved_keys = validate_resolved_keys(selectors, resolved_keys)?;
    if let Some((_, path)) = tokenization_selections(config, &selected_findings)
        .into_iter()
        .next()
    {
        return Err(PrivacyError::token_provider_required(path));
    }
    apply_transformations(
        text,
        &selected_findings,
        config,
        &resolved_keys,
        &BTreeMap::new(),
    )
}

fn tokenization_selections(
    config: &TransformationConfig,
    selected_findings: &[Finding],
) -> Vec<(usize, String)> {
    selected_findings
        .iter()
        .enumerate()
        .filter_map(|(index, finding)| match config.strategy_for(finding) {
            TransformationStrategy::Tokenize(_) => Some((index, config.strategy_path_for(finding))),
            _ => None,
        })
        .collect()
}

/// Return the stateful provider items required by a validated transformation.
pub fn required_tokenization_items(
    text: &str,
    findings: &[Finding],
    config: &TransformationConfig,
    context: Option<&PrivacyContext>,
) -> Result<Vec<TokenizeItem>, PrivacyError> {
    let selected = select_findings(text, findings, config)?;
    let selections = tokenization_selections(config, &selected);
    if selections.is_empty() {
        return Ok(Vec::new());
    }
    if context.is_none() {
        return Err(PrivacyError::token_provider_required(
            selections[0].1.clone(),
        ));
    }
    // Reject malformed reserved prefixes before contacting a token provider.
    // Otherwise tokenize could create a document that strict restore cannot read.
    let existing_tokens = parse_tokens(text)?;
    let mut items = Vec::with_capacity(selections.len());
    for (index, path) in selections {
        let finding = &selected[index];
        if existing_tokens.iter().any(|token| {
            finding.byte_range.start < token.end && token.start < finding.byte_range.end
        }) {
            return Err(PrivacyError::key_error(
                PrivacyErrorCode::InvalidToken,
                path,
                "tokenization cannot select an existing canonical token",
            ));
        }
        let TransformationStrategy::Tokenize(tokenize) = config.strategy_for(finding) else {
            return Err(PrivacyError::internal(
                "tokenization selection changed unexpectedly",
            ));
        };
        items.push(TokenizeItem {
            id: index.to_string(),
            exact_value: finding.matched_text.clone(),
            token_ref: tokenize.token_ref.clone(),
        });
    }
    Ok(items)
}

fn validate_tokenize_results(
    items: &[TokenizeItem],
    results: Vec<TokenizeResult>,
) -> Result<BTreeMap<String, (String, String)>, PrivacyError> {
    // The first item with an id is the one a lookup by id has always returned.
    let mut expected: BTreeMap<&str, &TokenizeItem> = BTreeMap::new();
    for item in items {
        expected.entry(item.id.as_str()).or_insert(item);
    }
    let mut validated = BTreeMap::new();
    for result in results {
        let Some(item) = expected.get(result.id.as_str()).copied() else {
            return Err(PrivacyError::invalid_token_material());
        };
        if result.payload.is_empty() || result.resolved_version.trim().is_empty() {
            return Err(PrivacyError::invalid_token_material());
        }
        let envelope = encode_token(&item.token_ref, &result.resolved_version, &result.payload);
        if validated
            .insert(result.id, (envelope, result.resolved_version))
            .is_some()
        {
            return Err(PrivacyError::invalid_token_material());
        }
    }
    if validated.len() != expected.len() {
        return Err(PrivacyError::invalid_token_material());
    }
    Ok(validated)
}

/// Complete a transformation using already resolved provider responses.
pub fn transform_with_provider_results(
    text: &str,
    findings: &[Finding],
    config: &TransformationConfig,
    context: Option<&PrivacyContext>,
    resolved_keys: Vec<ResolvedKeyBinding>,
    token_results: Vec<TokenizeResult>,
) -> Result<TransformResult, PrivacyError> {
    let selected = select_findings(text, findings, config)?;
    let keys = validate_resolved_keys(key_selectors(config, &selected), resolved_keys)?;
    let items = required_tokenization_items(text, findings, config, context)?;
    let tokens = validate_tokenize_results(&items, token_results)?;
    apply_transformations(text, &selected, config, &keys, &tokens)
}

const TOKEN_PREFIX: &str = "DFTOKENv";

#[derive(Clone)]
struct ParsedToken {
    start: usize,
    end: usize,
    token_ref: String,
    resolved_version: String,
    payload: Vec<u8>,
    envelope: String,
}

fn encode_token(token_ref: &str, version: &str, payload: &[u8]) -> String {
    let encoder = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let body = format!(
        "{}.{}.{}",
        encoder.encode(token_ref.as_bytes()),
        encoder.encode(version.as_bytes()),
        encoder.encode(payload)
    );
    format!("DFTOKENv1({}):{body}", body.len())
}

fn decode_canonical_component(value: &str) -> Result<Vec<u8>, PrivacyError> {
    if value.is_empty() {
        return Err(PrivacyError::invalid_token());
    }
    let decoder = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let decoded = decoder
        .decode(value)
        .map_err(|_| PrivacyError::invalid_token())?;
    if decoded.is_empty() || decoder.encode(&decoded) != value {
        return Err(PrivacyError::invalid_token());
    }
    Ok(decoded)
}

fn parse_token_at(text: &str, start: usize) -> Result<ParsedToken, PrivacyError> {
    let tail = &text[start + TOKEN_PREFIX.len()..];
    let open = tail
        .bytes()
        .take(21)
        .position(|b| !b.is_ascii_digit())
        .filter(|&index| tail.as_bytes()[index] == b'(')
        .ok_or_else(PrivacyError::invalid_token)?;
    let version_text = &tail[..open];
    if version_text.is_empty() || !version_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(PrivacyError::invalid_token());
    }
    if version_text != "1" {
        return Err(PrivacyError::unsupported_token_version());
    }
    let after_open = &tail[open + 1..];
    let close = after_open
        .bytes()
        .take(21)
        .position(|b| !b.is_ascii_digit())
        .filter(|&index| after_open.as_bytes().get(index..index + 2) == Some(b"):"))
        .ok_or_else(PrivacyError::invalid_token)?;
    let length_text = &after_open[..close];
    if length_text.is_empty() || !length_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(PrivacyError::invalid_token());
    }
    if length_text.len() > 1 && length_text.starts_with('0') {
        return Err(PrivacyError::invalid_token());
    }
    let body_length = length_text
        .bytes()
        .try_fold(0usize, |length, digit| {
            length
                .checked_mul(10)?
                .checked_add(usize::from(digit - b'0'))
        })
        .ok_or_else(PrivacyError::invalid_token)?;
    let body_start = start + TOKEN_PREFIX.len() + open + 1 + close + 2;
    let body_end = body_start
        .checked_add(body_length)
        .ok_or_else(PrivacyError::invalid_token)?;
    if body_end > text.len() || !text.is_char_boundary(body_end) {
        return Err(PrivacyError::invalid_token());
    }
    let body = &text[body_start..body_end];
    let mut components = body.split('.');
    let token_ref_bytes = decode_canonical_component(components.next().unwrap_or_default())?;
    let version_bytes = decode_canonical_component(components.next().unwrap_or_default())?;
    let payload = decode_canonical_component(components.next().unwrap_or_default())?;
    if components.next().is_some() {
        return Err(PrivacyError::invalid_token());
    }
    let token_ref =
        String::from_utf8(token_ref_bytes).map_err(|_| PrivacyError::invalid_token())?;
    let resolved_version =
        String::from_utf8(version_bytes).map_err(|_| PrivacyError::invalid_token())?;
    if token_ref.trim().is_empty() || resolved_version.trim().is_empty() {
        return Err(PrivacyError::invalid_token());
    }
    Ok(ParsedToken {
        start,
        end: body_end,
        token_ref,
        resolved_version,
        payload,
        envelope: text[start..body_end].to_owned(),
    })
}

fn parse_tokens(text: &str) -> Result<Vec<ParsedToken>, PrivacyError> {
    let mut tokens = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = text[cursor..].find(TOKEN_PREFIX) {
        let start = cursor + relative;
        let token = parse_token_at(text, start)?;
        cursor = token.end;
        tokens.push(token);
    }
    Ok(tokens)
}

/// Parse and deduplicate all canonical tokens before a provider restore call.
pub fn required_restore_items(
    text: &str,
    _context: &PrivacyContext,
) -> Result<Vec<RestoreItem>, PrivacyError> {
    let tokens = parse_tokens(text)?;
    let mut ids = BTreeMap::<String, String>::new();
    let mut items = Vec::new();
    for token in tokens {
        if ids.contains_key(&token.envelope) {
            continue;
        }
        let id = items.len().to_string();
        ids.insert(token.envelope, id.clone());
        items.push(RestoreItem {
            id,
            token_ref: token.token_ref,
            resolved_version: token.resolved_version,
            payload: token.payload,
        });
    }
    Ok(items)
}

/// Apply complete, validated provider restoration results atomically.
pub fn restore_with_results(
    text: &str,
    context: &PrivacyContext,
    results: Vec<RestoredValue>,
) -> Result<RestoreResult, PrivacyError> {
    let tokens = parse_tokens(text)?;
    let items = required_restore_items(text, context)?;
    let expected = items
        .iter()
        .map(|item| item.id.clone())
        .collect::<BTreeSet<_>>();
    let mut values = BTreeMap::new();
    for result in results {
        if !expected.contains(&result.id) || values.insert(result.id, result.value).is_some() {
            return Err(PrivacyError::invalid_token_material());
        }
    }
    if values.len() != expected.len() {
        return Err(PrivacyError::invalid_token_material());
    }
    let mut envelope_ids = BTreeMap::new();
    for token in &tokens {
        if !envelope_ids.contains_key(&token.envelope) {
            let id = envelope_ids.len().to_string();
            envelope_ids.insert(token.envelope.clone(), id);
        }
    }
    let mut output = String::with_capacity(text.len());
    let mut restorations = Vec::with_capacity(tokens.len());
    let mut cursor = 0;
    // Tokens are ordered and disjoint, so running counts replace a recount of
    // every prefix for every token.
    let mut source_codepoints = 0;
    let mut output_codepoints = 0;
    for token in tokens {
        let unchanged = text[cursor..token.start].chars().count();
        output.push_str(&text[cursor..token.start]);
        source_codepoints += unchanged;
        output_codepoints += unchanged;
        let output_byte_start = output.len();
        let output_codepoint_start = output_codepoints;
        let source_codepoint_start = source_codepoints;
        source_codepoints += text[token.start..token.end].chars().count();
        let id = envelope_ids
            .get(&token.envelope)
            .ok_or_else(PrivacyError::invalid_token_material)?;
        let value = values
            .get(id)
            .ok_or_else(PrivacyError::invalid_token_material)?;
        output.push_str(value);
        output_codepoints += value.chars().count();
        restorations.push(Restoration {
            source_byte_range: TextRange {
                start: token.start,
                end: token.end,
            },
            source_codepoint_range: TextRange {
                start: source_codepoint_start,
                end: source_codepoints,
            },
            output_byte_range: TextRange {
                start: output_byte_start,
                end: output.len(),
            },
            output_codepoint_range: TextRange {
                start: output_codepoint_start,
                end: output_codepoints,
            },
            token_ref: token.token_ref,
            resolved_token_version: token.resolved_version,
        });
        cursor = token.end;
    }
    output.push_str(&text[cursor..]);
    Ok(RestoreResult {
        text: output,
        restorations,
    })
}

fn select_findings(
    text: &str,
    findings: &[Finding],
    config: &TransformationConfig,
) -> Result<Vec<Finding>, PrivacyError> {
    let mut offsets = TextIndex::new(text);
    for (finding_index, finding) in findings.iter().enumerate() {
        if let Err(kind) = validate_finding_with_index(text, finding, &mut offsets) {
            return Err(PrivacyError::invalid_finding(finding_index, kind));
        }
    }

    let selected = select_validated_findings(findings, config);
    let eligible: Vec<_> = findings
        .iter()
        .enumerate()
        .filter(|(_, finding)| config.includes(finding) && !config.allows(finding))
        .collect();
    let required: Vec<_> = eligible
        .iter()
        .map(|(_, finding)| finding.byte_range)
        .collect();
    let selected_ranges: Vec<_> = selected.iter().map(|finding| finding.byte_range).collect();
    if let Some(&uncovered) = coverage::uncovered(&required, &selected_ranges).first() {
        return Err(PrivacyError::review_conflict(eligible[uncovered].0));
    }
    Ok(selected)
}

fn select_validated_findings(findings: &[Finding], config: &TransformationConfig) -> Vec<Finding> {
    // Selection works on references; only the findings that survive are cloned.
    let mut selected_findings: Vec<&Finding> = Vec::with_capacity(findings.len());
    let mut duplicate_indices = BTreeMap::new();
    let mut native_ssn_ranges = BTreeSet::new();
    for finding in findings
        .iter()
        .filter(|finding| config.includes(finding) && !config.allows(finding))
    {
        if finding.entity_type == Label::Ssn.as_str()
            && finding.detector_name == Label::Ssn.detector_name()
        {
            native_ssn_ranges.insert((finding.byte_range.start, finding.byte_range.end));
        }
        // Validation against the same text makes the byte range determine both
        // the matched text and the code-point range. Preserve encounter order
        // within each group: mixed confidence is not a sortable preference.
        let identity = (
            finding.entity_type.as_str(),
            finding.byte_range.start,
            finding.byte_range.end,
        );
        match duplicate_indices.entry(identity) {
            std::collections::btree_map::Entry::Occupied(entry) => {
                let existing: &mut &Finding = &mut selected_findings[*entry.get()];
                if duplicate_preference(finding, existing).is_lt() {
                    *existing = finding;
                }
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(selected_findings.len());
                selected_findings.push(finding);
            }
        }
    }
    // An eligible native SSN supersedes a generic PERSON claim on the same
    // value. Different spans retain the existing overlap policy.
    selected_findings.retain(|finding| {
        finding.entity_type != "PERSON"
            || !native_ssn_ranges.contains(&(finding.byte_range.start, finding.byte_range.end))
    });
    selected_findings.sort_by(|left, right| {
        (
            left.codepoint_range.start,
            left.codepoint_range.end,
            &left.entity_type,
        )
            .cmp(&(
                right.codepoint_range.start,
                right.codepoint_range.end,
                &right.entity_type,
            ))
    });
    resolve_overlaps(selected_findings)
        .into_iter()
        .cloned()
        .collect()
}

fn key_selectors(config: &TransformationConfig, selected_findings: &[Finding]) -> Vec<KeySelector> {
    let mut selectors = BTreeMap::new();
    for finding in selected_findings {
        if let TransformationStrategy::Pseudonymize(pseudonymize) = config.strategy_for(finding) {
            selectors
                .entry(pseudonymize.clone())
                .or_insert_with(|| KeySelector {
                    config: pseudonymize.clone(),
                    path: config.strategy_path_for(finding),
                });
        }
    }
    selectors.into_values().collect()
}

fn validate_resolved_key(selector: &KeySelector, key: &ResolvedKey) -> Result<(), PrivacyError> {
    if key.key().len() != 32 || key.resolved_version().trim().is_empty() {
        return Err(PrivacyError::invalid_key_material(selector.path.clone()));
    }
    Ok(())
}

fn validate_resolved_keys(
    selectors: Vec<KeySelector>,
    bindings: Vec<ResolvedKeyBinding>,
) -> Result<BTreeMap<PseudonymizeConfig, ResolvedKey>, PrivacyError> {
    let expected = selectors
        .iter()
        .map(|selector| (selector.config.clone(), selector))
        .collect::<BTreeMap<_, _>>();
    let mut resolved = BTreeMap::new();
    for binding in bindings {
        let Some(selector) = expected.get(&binding.selector.config) else {
            return Err(PrivacyError::invalid_key_material(binding.selector.path));
        };
        validate_resolved_key(selector, &binding.key)?;
        if resolved
            .insert(binding.selector.config, binding.key)
            .is_some()
        {
            return Err(PrivacyError::invalid_key_material(selector.path.clone()));
        }
    }
    for selector in selectors {
        if !resolved.contains_key(&selector.config) {
            return Err(PrivacyError::provider_required(selector.path));
        }
    }
    Ok(resolved)
}

fn apply_transformations(
    text: &str,
    selected_findings: &[Finding],
    config: &TransformationConfig,
    resolved_keys: &BTreeMap<PseudonymizeConfig, ResolvedKey>,
    tokens: &BTreeMap<String, (String, String)>,
) -> Result<TransformResult, PrivacyError> {
    let mut output = String::with_capacity(text.len());
    let mut transformations = Vec::with_capacity(selected_findings.len());
    let mut source_byte_cursor = 0;
    let mut output_codepoints = 0;

    for (finding_index, finding) in selected_findings.iter().enumerate() {
        let unchanged = &text[source_byte_cursor..finding.byte_range.start];
        output.push_str(unchanged);
        output_codepoints += unchanged.chars().count();
        let output_byte_start = output.len();
        let output_codepoint_start = output_codepoints;
        let strategy = config.strategy_for(finding);
        let mut key_ref = None;
        let mut resolved_key_version = None;
        let mut token_ref = None;
        let mut resolved_token_version = None;
        let replacement = match strategy {
            TransformationStrategy::Redact => format!("[{}]", finding.entity_type),
            TransformationStrategy::Remove => String::new(),
            TransformationStrategy::Mask(config) => {
                let codepoint_count = finding.matched_text.chars().count();
                finding
                    .matched_text
                    .chars()
                    .enumerate()
                    .map(|(index, source)| {
                        let revealed = match config.reveal {
                            MaskReveal::None => false,
                            MaskReveal::First(count) => {
                                index < count.min(codepoint_count.saturating_sub(1))
                            }
                            MaskReveal::Last(count) => {
                                index
                                    >= codepoint_count.saturating_sub(
                                        count.min(codepoint_count.saturating_sub(1)),
                                    )
                            }
                        };
                        if revealed { source } else { config.character }
                    })
                    .collect()
            }
            TransformationStrategy::Pseudonymize(pseudonymize) => {
                let selector_path = config.strategy_path_for(finding);
                let resolved = resolved_keys
                    .get(pseudonymize)
                    .ok_or_else(|| PrivacyError::provider_required(selector_path))?;
                let mut mac = Hmac::<Sha256>::new_from_slice(resolved.key())
                    .map_err(|_| PrivacyError::internal("could not initialize HMAC-SHA-256"))?;
                mac.update(finding.matched_text.as_bytes());
                key_ref = Some(pseudonymize.key_ref.clone());
                resolved_key_version = Some(resolved.resolved_version.clone());
                base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())
            }
            TransformationStrategy::Tokenize(tokenize) => {
                let (envelope, version) =
                    tokens.get(&finding_index.to_string()).ok_or_else(|| {
                        PrivacyError::token_provider_required(config.strategy_path_for(finding))
                    })?;
                token_ref = Some(tokenize.token_ref.clone());
                resolved_token_version = Some(version.clone());
                envelope.clone()
            }
        };
        output.push_str(&replacement);

        output_codepoints += replacement.chars().count();
        transformations.push(Transformation {
            entity_type: finding.entity_type.clone(),
            source_byte_range: finding.byte_range,
            source_codepoint_range: finding.codepoint_range,
            confidence: finding.confidence,
            detector_name: finding.detector_name.clone(),
            detector_version: finding.detector_version.clone(),
            strategy: strategy.clone(),
            replacement,
            output_byte_range: TextRange {
                start: output_byte_start,
                end: output.len(),
            },
            output_codepoint_range: TextRange {
                start: output_codepoint_start,
                end: output_codepoints,
            },
            key_ref,
            resolved_key_version,
            token_ref,
            resolved_token_version,
        });
        source_byte_cursor = finding.byte_range.end;
    }

    output.push_str(&text[source_byte_cursor..]);
    Ok(TransformResult {
        text: output,
        transformations,
    })
}

impl<P: KeyProvider, T> PrivacyManager<P, T> {
    /// Transform caller-supplied findings after atomically resolving every
    /// distinct key selected by the request.
    pub async fn transform(
        &self,
        text: &str,
        findings: &[Finding],
        config: &TransformationConfig,
    ) -> Result<TransformResult, PrivacyError> {
        let selected_findings = select_findings(text, findings, config)?;
        let selectors = key_selectors(config, &selected_findings);
        let mut resolved = BTreeMap::new();
        for selector in selectors {
            if !self.provider.is_configured() {
                return Err(PrivacyError::provider_required(selector.path));
            }
            let key = self
                .provider
                .resolve_key(selector.clone())
                .await
                .map_err(|error| PrivacyError::from_provider_error(selector.path.clone(), error))?;
            validate_resolved_key(&selector, &key)?;
            resolved.insert(selector.config, key);
        }
        let selections = tokenization_selections(config, &selected_findings);
        if let Some((_, path)) = selections.into_iter().next() {
            return Err(PrivacyError::token_provider_required(path));
        }
        apply_transformations(
            text,
            &selected_findings,
            config,
            &resolved,
            &BTreeMap::new(),
        )
    }

    /// Scan and transform after atomically resolving every selected key.
    pub async fn scan_and_transform(
        &self,
        text: &str,
        config: &ScanAndTransformConfig,
    ) -> Result<TransformResult, PrivacyError> {
        self.transform(
            text,
            &scanner_transform_findings(
                text,
                &scan_with_config(text, config.scan_config()),
                config.transformation_config(),
            ),
            config.transformation_config(),
        )
        .await
        .map_err(|error| error.prefixed("/transform"))
    }
}

impl<P: KeyProvider, T: TokenProvider> PrivacyManager<P, T> {
    /// Transform after resolving keys, then atomically creating every token.
    pub async fn transform_with_context(
        &self,
        text: &str,
        findings: &[Finding],
        config: &TransformationConfig,
        context: Option<&PrivacyContext>,
    ) -> Result<TransformResult, PrivacyError> {
        let selected = select_findings(text, findings, config)?;
        let mut keys = Vec::new();
        for selector in key_selectors(config, &selected) {
            if !self.provider.is_configured() {
                return Err(PrivacyError::provider_required(selector.path));
            }
            let key = self
                .provider
                .resolve_key(selector.clone())
                .await
                .map_err(|error| PrivacyError::from_provider_error(selector.path.clone(), error))?;
            validate_resolved_key(&selector, &key)?;
            keys.push(ResolvedKeyBinding::new(selector, key));
        }
        let items = required_tokenization_items(text, findings, config, context)?;
        let token_results = if items.is_empty() {
            Vec::new()
        } else {
            if !self.token_provider.is_configured() {
                let path = tokenization_selections(config, &selected)
                    .into_iter()
                    .next()
                    .map(|(_, path)| path)
                    .unwrap_or_else(|| "/context/scope".to_owned());
                return Err(PrivacyError::token_provider_required(path));
            }
            let scope = context
                .ok_or_else(|| PrivacyError::token_provider_required("/context/scope"))?
                .scope();
            self.token_provider
                .tokenize_batch(scope, items.clone())
                .await
                .map_err(PrivacyError::from_token_provider_error)?
        };
        transform_with_provider_results(text, findings, config, context, keys, token_results)
    }

    /// Scan and transform with request-level provider authorization context.
    pub async fn scan_and_transform_with_context(
        &self,
        text: &str,
        config: &ScanAndTransformConfig,
        context: Option<&PrivacyContext>,
    ) -> Result<TransformResult, PrivacyError> {
        self.transform_with_context(
            text,
            &scanner_transform_findings(
                text,
                &scan_with_config(text, config.scan_config()),
                config.transformation_config(),
            ),
            config.transformation_config(),
            context,
        )
        .await
        .map_err(|error| error.prefixed("/transform"))
    }

    /// Restore every canonical token in a document as one atomic operation.
    pub async fn restore(
        &self,
        text: &str,
        context: &PrivacyContext,
    ) -> Result<RestoreResult, PrivacyError> {
        let items = required_restore_items(text, context)?;
        if items.is_empty() {
            return Ok(RestoreResult {
                text: text.to_owned(),
                restorations: Vec::new(),
            });
        }
        if !self.token_provider.is_configured() {
            return Err(PrivacyError::token_provider_required("/restore"));
        }
        let results = self
            .token_provider
            .restore_batch(context.scope(), items)
            .await
            .map_err(PrivacyError::from_token_provider_error)?;
        restore_with_results(text, context, results)
    }
}

/// Scan text and transform the resulting findings in one explicit convenience operation.
pub fn scan_and_transform(
    text: &str,
    config: &ScanAndTransformConfig,
) -> Result<TransformResult, PrivacyError> {
    transform(
        text,
        &scanner_transform_findings(
            text,
            &scan_with_config(text, config.scan_config()),
            config.transformation_config(),
        ),
        config.transformation_config(),
    )
    .map_err(|error| error.prefixed("/transform"))
}

/// Scan and normalize overlapping detector coverage for a combined transformation.
/// Provider-backed bindings use these same findings when preparing their batches.
pub fn findings_for_scan_and_transform(
    text: &str,
    config: &ScanAndTransformConfig,
) -> Vec<Finding> {
    scanner_transform_findings(
        text,
        &scan_with_config(text, config.scan_config()),
        config.transformation_config(),
    )
}

/// Preserve all scanner coverage when neighboring detectors partially overlap.
/// Explicit `transform` still requires the caller to review supplied conflicts.
fn scanner_transform_findings(
    text: &str,
    findings: &[Finding],
    config: &TransformationConfig,
) -> Vec<Finding> {
    let mut eligible: Vec<_> = findings
        .iter()
        .filter(|f| config.includes(f) && !config.allows(f))
        .cloned()
        .collect();
    eligible.sort_by_key(|f| (f.byte_range.start, f.byte_range.end));
    let mut merged: Vec<Finding> = Vec::new();
    for finding in eligible {
        if let Some(previous) = merged
            .last_mut()
            .filter(|previous| previous.byte_range.end > finding.byte_range.start)
        {
            let start = previous.byte_range.start;
            let end = previous.byte_range.end.max(finding.byte_range.end);
            let cp_start = previous.codepoint_range.start;
            let cp_end = previous
                .codepoint_range
                .end
                .max(finding.codepoint_range.end);
            if (denylist::is_explicit_deny(&finding) && !denylist::is_explicit_deny(previous))
                || (!denylist::is_explicit_deny(previous)
                    && overlap_preference(&finding, previous).is_lt())
            {
                *previous = finding;
            }
            previous.byte_range = TextRange { start, end };
            previous.codepoint_range = TextRange {
                start: cp_start,
                end: cp_end,
            };
            previous.matched_text = text[start..end].to_owned();
        } else {
            merged.push(finding);
        }
    }
    merged
}

fn duplicate_preference(candidate: &Finding, existing: &Finding) -> std::cmp::Ordering {
    let deny_order =
        denylist::is_explicit_deny(existing).cmp(&denylist::is_explicit_deny(candidate));
    if !deny_order.is_eq() {
        return deny_order;
    }
    if let (Some(candidate_confidence), Some(existing_confidence)) =
        (candidate.confidence, existing.confidence)
    {
        let confidence_order = existing_confidence.total_cmp(&candidate_confidence);
        if !confidence_order.is_eq() {
            return confidence_order;
        }
    }

    (&candidate.detector_name, &candidate.detector_version)
        .cmp(&(&existing.detector_name, &existing.detector_version))
}

// Input is validated, deduplicated, and sorted in source order.
fn resolve_overlaps(mut findings: Vec<&Finding>) -> Vec<&Finding> {
    if findings
        .windows(2)
        .all(|pair| pair[0].byte_range.end <= pair[1].byte_range.start)
    {
        return findings;
    }

    // Containment agrees with descending code-point length on validated ranges.
    // Within one length, confidence is comparable only if all values are present
    // or all are absent. Mixing them can make the preference cyclic, so retain
    // the original pairwise selection in that case.
    let mut confidence_by_length = BTreeMap::new();
    for finding in &findings {
        let length = finding.codepoint_range.end - finding.codepoint_range.start;
        let has_confidence = finding.confidence.is_some();
        let previous = confidence_by_length.entry(length).or_insert(has_confidence);
        if *previous != has_confidence {
            return resolve_overlaps_pairwise(findings);
        }
    }

    findings.sort_by(|left, right| overlap_preference(left, right));
    let mut selected: BTreeMap<usize, &Finding> = BTreeMap::new();
    for finding in findings {
        let start = finding.byte_range.start;
        // Accepted intervals never overlap. The closest predecessor and
        // successor suffice, and tree insertion avoids shifting a sorted Vec.
        let overlaps_previous = selected
            .range(..=start)
            .next_back()
            .is_some_and(|(_, previous)| previous.byte_range.end > start);
        let overlaps_next = selected
            .range(start..)
            .next()
            .is_some_and(|(&next_start, _)| next_start < finding.byte_range.end);
        if !overlaps_previous && !overlaps_next {
            selected.insert(start, finding);
        }
    }
    selected.into_values().collect()
}

fn resolve_overlaps_pairwise(mut remaining: Vec<&Finding>) -> Vec<&Finding> {
    let mut selected = Vec::with_capacity(remaining.len());
    while !remaining.is_empty() {
        let mut preferred_index = 0;
        for candidate_index in 1..remaining.len() {
            if overlap_preference(remaining[candidate_index], remaining[preferred_index]).is_lt() {
                preferred_index = candidate_index;
            }
        }

        let preferred = remaining.remove(preferred_index);
        remaining.retain(|finding| !findings_overlap(preferred, finding));
        selected.push(preferred);
    }

    selected.sort_by(|left, right| {
        left.byte_range
            .start
            .cmp(&right.byte_range.start)
            .then_with(|| left.byte_range.end.cmp(&right.byte_range.end))
            .then_with(|| left.entity_type.cmp(&right.entity_type))
    });
    selected
}

fn findings_overlap(left: &Finding, right: &Finding) -> bool {
    left.byte_range.start < right.byte_range.end && right.byte_range.start < left.byte_range.end
}

fn overlap_preference(left: &Finding, right: &Finding) -> std::cmp::Ordering {
    let left_contains_right = left.byte_range.start <= right.byte_range.start
        && left.byte_range.end >= right.byte_range.end;
    let right_contains_left = right.byte_range.start <= left.byte_range.start
        && right.byte_range.end >= left.byte_range.end;
    match (left_contains_right, right_contains_left) {
        (true, false) => return std::cmp::Ordering::Less,
        (false, true) => return std::cmp::Ordering::Greater,
        _ => {}
    }

    let left_length = left.codepoint_range.end - left.codepoint_range.start;
    let right_length = right.codepoint_range.end - right.codepoint_range.start;
    let length_order = right_length.cmp(&left_length);
    if !length_order.is_eq() {
        return length_order;
    }

    if let (Some(left_confidence), Some(right_confidence)) = (left.confidence, right.confidence) {
        let confidence_order = right_confidence.total_cmp(&left_confidence);
        if !confidence_order.is_eq() {
            return confidence_order;
        }
    }

    left.codepoint_range
        .start
        .cmp(&right.codepoint_range.start)
        .then_with(|| left.entity_type.cmp(&right.entity_type))
        .then_with(|| left.detector_name.cmp(&right.detector_name))
        .then_with(|| left.detector_version.cmp(&right.detector_version))
}

#[cfg(test)]
fn validate_finding(text: &str, finding: &Finding) -> Result<(), FindingValidationError> {
    validate_finding_with_index(text, finding, &mut TextIndex::new(text))
}

fn validate_finding_with_index(
    text: &str,
    finding: &Finding,
    offsets: &mut TextIndex<'_>,
) -> Result<(), FindingValidationError> {
    if finding.entity_type.is_empty()
        || !finding
            .entity_type
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(FindingValidationError::InvalidEntityType);
    }
    if finding.byte_range.start >= finding.byte_range.end {
        return Err(FindingValidationError::EmptyOrReversedByteRange);
    }
    if finding.byte_range.end > text.len() {
        return Err(FindingValidationError::ByteRangeOutOfBounds);
    }
    if !text.is_char_boundary(finding.byte_range.start)
        || !text.is_char_boundary(finding.byte_range.end)
    {
        return Err(FindingValidationError::InvalidUtf8Boundary);
    }
    if finding.codepoint_range.start >= finding.codepoint_range.end {
        return Err(FindingValidationError::EmptyOrReversedCodepointRange);
    }

    let Some(codepoint_start_byte) =
        offsets.byte_offset_at_codepoint(finding.codepoint_range.start)
    else {
        return Err(FindingValidationError::CodepointRangeOutOfBounds);
    };
    let Some(codepoint_end_byte) = offsets.byte_offset_at_codepoint(finding.codepoint_range.end)
    else {
        return Err(FindingValidationError::CodepointRangeOutOfBounds);
    };
    if codepoint_start_byte != finding.byte_range.start
        || codepoint_end_byte != finding.byte_range.end
    {
        return Err(FindingValidationError::InconsistentRanges);
    }
    if text[finding.byte_range.start..finding.byte_range.end] != finding.matched_text {
        return Err(FindingValidationError::MatchedTextMismatch);
    }
    if finding
        .confidence
        .is_some_and(|confidence| !confidence.is_finite() || !(0.0..=1.0).contains(&confidence))
    {
        return Err(FindingValidationError::InvalidConfidence);
    }
    Ok(())
}

#[cfg(test)]
fn byte_offset_at_codepoint(text: &str, codepoint_offset: usize) -> Option<usize> {
    text.char_indices()
        .map(|(byte_offset, _)| byte_offset)
        .chain(std::iter::once(text.len()))
        .nth(codepoint_offset)
}

fn finalize(text: &str, mut candidates: Vec<Candidate>) -> Vec<Finding> {
    candidates.sort_by(|left, right| {
        left.start_byte
            .cmp(&right.start_byte)
            .then_with(|| right.end_byte.cmp(&left.end_byte))
            .then_with(|| left.label.cmp(&right.label))
    });

    candidates.dedup_by(|left, right| {
        left.label == right.label
            && left.start_byte == right.start_byte
            && left.end_byte == right.end_byte
    });

    let is_ascii = text.is_ascii();
    let mut offsets = TextIndex::new(text);

    candidates
        .into_iter()
        .map(|candidate| {
            debug_assert!(text.is_char_boundary(candidate.start_byte));
            debug_assert!(text.is_char_boundary(candidate.end_byte));

            let start = if is_ascii {
                candidate.start_byte
            } else {
                offsets.codepoint_offset(candidate.start_byte)
            };

            let end = if is_ascii {
                candidate.end_byte
            } else {
                offsets.codepoint_offset(candidate.end_byte)
            };

            Finding {
                entity_type: candidate.label.as_str().to_owned(),
                matched_text: text[candidate.start_byte..candidate.end_byte].to_owned(),
                byte_range: TextRange {
                    start: candidate.start_byte,
                    end: candidate.end_byte,
                },
                codepoint_range: TextRange { start, end },
                confidence: None,
                detector_name: candidate.label.detector_name().to_owned(),
                detector_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            }
        })
        .collect()
}

static PHONE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        (?:
            (?:\+?1[\s.-]?)?
            (?:\(\d{3}\)|\d{3})
            [\s.-]?\d{3}[\s.-]?\d{4}
          |
            \+\d(?:[\s.-]?\d){6,14}
        )",
    )
    .expect("phone regex is valid")
});

fn has_phone_boundaries(text: &str, start: usize, end: usize) -> bool {
    let bytes = text.as_bytes();

    let before_is_alphanumeric = start > 0 && bytes[start - 1].is_ascii_alphanumeric();
    let after_is_alphanumeric = end < bytes.len() && bytes[end].is_ascii_alphanumeric();

    !before_is_alphanumeric && !after_is_alphanumeric
}

fn is_valid_phone(candidate: &str) -> bool {
    let digits: String = candidate
        .bytes()
        .filter(|byte| byte.is_ascii_digit())
        .map(char::from)
        .collect();

    if candidate.starts_with('+') {
        return (7..=15).contains(&digits.len());
    }

    let national_number = match digits.len() {
        10 => digits.as_str(),
        11 if digits.starts_with('1') => &digits[1..],
        _ => return false,
    };

    follows_nanp_rule(national_number.as_bytes())
}

/// Checks the 1st and 4th digits of a 10-digit North American number: the area
/// code must start 2-9 and the exchange must start 1-9.
///
/// The area-code check is a special case to stop Unix timestamps, such as
/// `1800005580`, being detected as phone numbers. It only works while timestamps
/// start with 1, which is true until 2033.
///
/// The exchange check is looser than the North American Numbering Plan, which
/// forbids a leading 0 or 1. Fictional and form data routinely use
/// `(555) 123-4567`, and the area-code check already carries the timestamp
/// protection, so rejecting exchanges that start with 1 loses real hits. This is
/// not full phone number validation; Google's libphonenumber does that.
fn follows_nanp_rule(national_number: &[u8]) -> bool {
    let is_valid_area_start = |digit: u8| (b'2'..=b'9').contains(&digit);
    let is_valid_exchange_start = |digit: u8| (b'1'..=b'9').contains(&digit);
    is_valid_area_start(national_number[0]) && is_valid_exchange_start(national_number[3])
}

/// Byte length of the line break that starts at `index`, or 0 when there is
/// none: LF, CR, VT, FF, NEL (U+0085), U+2028 or U+2029. In valid UTF-8 these
/// byte sequences cannot occur inside another character.
fn line_break_len(bytes: &[u8], index: usize) -> usize {
    match bytes[index] {
        b'\n' | b'\r' | 0x0b | 0x0c => 1,
        0xc2 if bytes.get(index + 1) == Some(&0x85) => 2,
        0xe2 if bytes.get(index + 1) == Some(&0x80)
            && matches!(bytes.get(index + 2), Some(0xa8 | 0xa9)) =>
        {
            3
        }
        _ => 0,
    }
}

/// `PHONE_RE` accepts any whitespace between digits, so a number at the end of
/// a line would otherwise absorb digits that start the next line. Each line is
/// matched on its own: no finding contains a line break, and the number on
/// either side of the break is still reported.
fn detect_phone(text: &str, candidates: &mut Vec<Candidate>) {
    let bytes = text.as_bytes();
    let mut line_start = 0;
    let mut index = 0;
    while index < bytes.len() {
        let line_break = line_break_len(bytes, index);
        if line_break == 0 {
            index += 1;
            continue;
        }
        detect_phone_in_line(text, line_start, index, candidates);
        index += line_break;
        line_start = index;
    }
    detect_phone_in_line(text, line_start, bytes.len(), candidates);
}

fn detect_phone_in_line(
    text: &str,
    line_start: usize,
    line_end: usize,
    candidates: &mut Vec<Candidate>,
) {
    for matched in PHONE_RE.find_iter(&text[line_start..line_end]) {
        let (start, end) = (line_start + matched.start(), line_start + matched.end());
        if !has_phone_boundaries(text, start, end) {
            continue;
        }

        let before = &text[..start];
        let context = before
            .chars()
            .rev()
            .take(48)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
            .to_ascii_lowercase();
        if continues_number(text.as_bytes(), start, end)
            || ["steuer-id", "steuerid", "tax-id", "imei"]
                .iter()
                .any(|label| {
                    context
                        .trim_end_matches([' ', ':', '#', '-'])
                        .ends_with(label)
                })
            || !is_valid_phone(matched.as_str())
        {
            continue;
        }

        candidates.push(Candidate {
            label: Label::Phone,
            start_byte: start,
            end_byte: end,
        });
    }
}

/// Characters of one dot-separated run of a local part, and of a domain label.
const EMAIL_LOCAL_CLASS: &str = r"[\p{L}\p{M}\p{N}!#$%&'*+/=?^_`{|}~-]";
const EMAIL_DOMAIN: &str =
    r"(?:[\p{L}\p{M}\p{N}](?:[\p{L}\p{M}\p{N}-]{0,61}[\p{L}\p{M}\p{N}])?\.)+[\p{L}\p{M}]{2,}";

static EMAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i){EMAIL_LOCAL_CLASS}+(?:\.{EMAIL_LOCAL_CLASS}+)*@{EMAIL_DOMAIN}"
    ))
    .expect("email regex is valid")
});

/// The rest of an address whose local part is already under way: the remaining
/// local-part characters, then `@` and a domain.
static EMAIL_CONTINUATION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^{EMAIL_LOCAL_CLASS}*(?:\.{EMAIL_LOCAL_CLASS}+)*@{EMAIL_DOMAIN}"
    ))
    .expect("email continuation regex is valid")
});

fn detect_email(text: &str, candidates: &mut Vec<Candidate>) {
    detect_email_with_context(text, candidates, false);
}

fn detect_email_with_context(text: &str, candidates: &mut Vec<Candidate>, text_context: bool) {
    // Only non-ASCII letters can join an address to its surroundings, so ASCII
    // text keeps the matcher's own boundaries.
    let is_ascii = text.is_ascii();
    let mut search_start = 0;
    while let Some(matched) = EMAIL_RE.find_at(text, search_start) {
        let (matched_start, end) = if is_ascii {
            (matched.start(), matched.end())
        } else {
            email_context::script_bounds(text, matched.start(), matched.end())
        };
        // The next search resumes at the reported end, so letters removed from
        // this domain can begin the following address.
        search_start = end;
        // A match never starts on a dot, so an address written after dots
        // (`see [1].alice@example.com`, `me...alice@example.com`) is reported
        // from its first local-part character instead of being dropped.
        // Neighbor and wrapping-quote checks look at the matcher's own end.
        let neighbor_start = email_start_after_neighbor(text, matched_start, matched.end());
        let start = if text_context {
            // Text field syntax is removed from the span; explicit ENV/SQL
            // slices keep their punctuation.
            let Some(start) =
                email_context::text_candidate_start(text, neighbor_start, matched.end())
            else {
                continue;
            };
            start
        } else {
            neighbor_start
        };
        candidates.push(Candidate {
            label: Label::Email,
            start_byte: start,
            end_byte: end,
        });
    }
}

/// Keep a recognized neighboring value out of the next email's local part without
/// removing punctuation from the supported email alphabet.
fn email_start_after_neighbor(text: &str, start: usize, end: usize) -> usize {
    let bytes = text.as_bytes();
    let Some(at) = text[start..end].find('@').map(|offset| start + offset) else {
        return start;
    };
    // PHONE_RE accepts at most 30 characters (15 digits, 14 separators and
    // '+'); Unicode digits/whitespace can occupy up to four UTF-8 bytes each.
    let mut context_start = start.saturating_sub(30 * 4);
    while !text.is_char_boundary(context_start) {
        context_start += 1;
    }
    let mut contact_end = start;
    for phone in PHONE_RE.find_iter(&text[context_start..at]) {
        let phone_start = context_start + phone.start();
        let phone_end = context_start + phone.end();
        if phone_start <= start
            && phone_end > start
            && has_phone_boundaries(text, phone_start, phone_end)
            && is_valid_phone(phone.as_str())
        {
            contact_end = contact_end.max(phone_end);
        }
    }
    for neighbor_start in context_start..=start {
        if !bytes[neighbor_start].is_ascii_hexdigit()
            || (neighbor_start > 0 && bytes[neighbor_start - 1].is_ascii_alphanumeric())
        {
            continue;
        }
        let ssn = ssn_parts_at(bytes, neighbor_start)
            .filter(|(_, area, group, serial)| is_valid_ssn(*area, *group, *serial))
            .map(|(end, _, _, _)| end);
        let ipv4 = ipv4_end_at(bytes, neighbor_start).filter(|&end| {
            is_valid_ipv4(bytes, neighbor_start, end)
                && !is_part_of_longer_ipv4(bytes, neighbor_start, end)
        });
        let mut ipv6_end = neighbor_start;
        while ipv6_end < bytes.len()
            && ipv6_end - neighbor_start <= MAX_IPV6_HEX_COLON_LENGTH
            && (bytes[ipv6_end].is_ascii_hexdigit() || bytes[ipv6_end] == b':')
        {
            ipv6_end += 1;
        }
        let ipv6 = (ipv6_end > neighbor_start && is_valid_ipv6(bytes, neighbor_start, ipv6_end))
            .then_some(ipv6_end);
        for end in [
            ssn,
            ipv4,
            ipv6,
            date_at(bytes, neighbor_start),
            zip_end_at(bytes, neighbor_start),
            card_end_at(bytes, neighbor_start),
        ]
        .into_iter()
        .flatten()
        {
            if end > start && end < at && has_ip_boundaries(bytes, neighbor_start, end) {
                contact_end = contact_end.max(end);
            }
        }
    }
    if contact_end > start
        && contact_end + 1 < at
        && matches!(
            bytes[contact_end],
            b'/' | b'-' | b'.' | b'=' | b'_' | b'|' | b'+' | b'&' | b'?' | b';' | b'\'' | b'#'
        )
        && EMAIL_RE
            .find_at(text, contact_end + 1)
            .is_some_and(|email| email.start() == contact_end + 1 && email.end() == end)
    {
        contact_end + 1
    } else {
        start
    }
}

fn digits_value(digits: &[u8]) -> u16 {
    digits
        .iter()
        .fold(0, |value, digit| value * 10 + u16::from(*digit - b'0'))
}

/// Whether any byte of a little-endian word is an ASCII digit. Each lane is
/// masked to seven bits first, so the arithmetic never carries between bytes.
fn word_has_ascii_digit(word: u64) -> bool {
    const LOW_BITS: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    const HIGH_BITS: u64 = 0x8080_8080_8080_8080;
    const LANES: u64 = 0x0101_0101_0101_0101;
    let low = word & LOW_BITS;
    // High bit set per lane: byte <= b'9', then byte >= b'0'; ASCII lanes only.
    let at_most_nine = (LANES * (0x7f + u64::from(b'9') + 1)).wrapping_sub(low);
    let at_least_zero = low + LANES * (0x80 - u64::from(b'0'));
    at_most_nine & at_least_zero & !word & HIGH_BITS != 0
}

fn next_ascii_digit(bytes: &[u8], from: usize) -> Option<usize> {
    let mut index = from;
    while let Some(chunk) = bytes.get(index..index + 8) {
        let word = u64::from_le_bytes(chunk.try_into().ok()?);
        if word_has_ascii_digit(word) {
            break;
        }
        index += 8;
    }
    bytes
        .get(index..)?
        .iter()
        .position(u8::is_ascii_digit)
        .map(|offset| index + offset)
}

/// The next ASCII digit at or after `from` that does not continue an ASCII
/// alphanumeric word. Digit detectors start candidates only there.
fn next_digit_word_start(bytes: &[u8], mut from: usize) -> Option<usize> {
    loop {
        let digit = next_ascii_digit(bytes, from)?;
        if digit == 0 || !bytes[digit - 1].is_ascii_alphanumeric() {
            return Some(digit);
        }
        // Every later position in this word also follows an alphanumeric byte.
        from = bytes[digit..]
            .iter()
            .position(|byte| !byte.is_ascii_alphanumeric())
            .map_or(bytes.len(), |offset| digit + offset);
    }
}

fn is_valid_ssn(area: u16, group: u16, serial: u16) -> bool {
    area != 0 && area != 666 && area < 900 && group != 0 && serial != 0
}

fn ssn_parts_at(bytes: &[u8], start: usize) -> Option<(usize, u16, u16, u16)> {
    if start + 11 <= bytes.len()
        && bytes[start + 3] == b'-'
        && bytes[start + 6] == b'-'
        && bytes[start..start + 3]
            .iter()
            .all(|byte| byte.is_ascii_digit())
        && bytes[start + 4..start + 6]
            .iter()
            .all(|byte| byte.is_ascii_digit())
        && bytes[start + 7..start + 11]
            .iter()
            .all(|byte| byte.is_ascii_digit())
    {
        return Some((
            start + 11,
            digits_value(&bytes[start..start + 3]),
            digits_value(&bytes[start + 4..start + 6]),
            digits_value(&bytes[start + 7..start + 11]),
        ));
    }

    if start + 9 <= bytes.len()
        && bytes[start..start + 9]
            .iter()
            .all(|byte| byte.is_ascii_digit())
    {
        return Some((
            start + 9,
            digits_value(&bytes[start..start + 3]),
            digits_value(&bytes[start + 3..start + 5]),
            digits_value(&bytes[start + 5..start + 9]),
        ));
    }

    None
}

fn detect_ssn(text: &str, candidates: &mut Vec<Candidate>) {
    let bytes = text.as_bytes();
    let mut start = 0;

    while start < bytes.len() {
        // Positions that are not a digit-word start are rejected unexamined.
        let Some(next) = next_digit_word_start(bytes, start) else {
            break;
        };
        start = next;

        let Some((end, area, group, serial)) = ssn_parts_at(bytes, start) else {
            start += 1;
            continue;
        };

        if end < bytes.len() && bytes[end].is_ascii_alphanumeric() {
            start += 1;
            continue;
        }

        if is_valid_ssn(area, group, serial) {
            candidates.push(Candidate {
                label: Label::Ssn,
                start_byte: start,
                end_byte: end,
            });
            start = end;
        } else {
            start += 1;
        }
    }
}

fn passes_luhn(digits: &[u8]) -> bool {
    let mut sum = 0_u32;

    for (position, digit) in digits.iter().rev().enumerate() {
        let mut value = u32::from(*digit - b'0');

        if position % 2 == 1 {
            value *= 2;
            if value > 9 {
                value -= 9;
            }
        }

        sum += value;
    }

    sum % 10 == 0
}

fn has_supported_card_prefix(digits: &[u8]) -> bool {
    match digits {
        [b'4', ..] => true,                                           // Visa
        [b'3', b'4' | b'7', ..] => true,                              // American Express
        [b'5', second, ..] if (b'1'..=b'5').contains(second) => true, // Mastercard
        [b'2', _, _, _, ..] => (2221..=2720).contains(&digits_value(&digits[..4])),
        [b'6', b'0', b'1', b'1', ..] => true, // Discover 6011
        [b'6', b'5', ..] => true,             // Discover 65
        [b'6', b'4', third, ..] if (b'4'..=b'9').contains(third) => true, // Discover 644–649
        [b'6', b'2', ..] => true,             // UnionPay (Luhn-validated subset)
        [b'3', b'5', _, _, ..] => (3528..=3589).contains(&digits_value(&digits[..4])), // JCB
        [b'3', b'0', third, ..] if (b'0'..=b'5').contains(third) => true, // Diners
        [b'3', b'6' | b'8' | b'9', ..] => true, // Diners
        [b'5', b'0', ..] | [b'5', b'6'..=b'9', ..] | [b'6', b'3', ..] | [b'6', b'6'..=b'9', ..] => {
            true
        } // Maestro
        _ => false,
    }
}

/// A card number has at most 19 digits; they are copied into a fixed buffer
/// rather than a per-candidate allocation.
fn card_parts_at(bytes: &[u8], start: usize) -> (usize, [u8; 19], usize) {
    let mut end = start;
    let mut last_digit_end = start;
    let mut digits = [0; 19];
    let mut count = 0;
    let mut previous_was_separator = false;

    while end < bytes.len() {
        let byte = bytes[end];

        if byte.is_ascii_digit() {
            if previous_was_separator && numeric_neighbor_at(bytes, end) {
                break;
            }
            if count == digits.len() {
                break;
            }

            digits[count] = byte;
            count += 1;
            end += 1;
            last_digit_end = end;
            previous_was_separator = false;
        } else if (byte == b' ' || byte == b'-') && !previous_was_separator {
            end += 1;
            previous_was_separator = true;
        } else {
            break;
        }
    }

    (last_digit_end, digits, count)
}

/// An independently valid adjacent value is not another card digit group.
fn numeric_neighbor_at(bytes: &[u8], start: usize) -> bool {
    if let Some(end) = ipv4_end_at(bytes, start) {
        if has_ip_boundaries(bytes, start, end) && is_valid_ipv4(bytes, start, end) {
            return true;
        }
    }
    if let Some((end, area, group, serial)) = ssn_parts_at(bytes, start) {
        if is_valid_ssn(area, group, serial)
            && (end == bytes.len() || !bytes[end].is_ascii_alphanumeric())
        {
            return true;
        }
    }
    date_at(bytes, start).is_some()
}

/// A contiguous digit run after `3.` or `3,` may be a decimal fraction.
/// Comma-separated fields are ambiguous without structured input context.
fn follows_decimal_separator(bytes: &[u8], start: usize) -> bool {
    start >= 2 && matches!(bytes[start - 1], b'.' | b',') && bytes[start - 2].is_ascii_digit()
}

/// Whether a phone-shaped run directly after `<digit>.` or `<digit>,` is part
/// of a number rather than a phone. Only an unsigned run of digits and dots
/// can be: a candidate starting with `+` is a phone candidate of its own,
/// including the EPP form `2,+1.2025550143`. After a dot, an unseparated or
/// dotted run continues that number (`3.14159265358`, `7.202.555.0143`).
/// After a comma the run is a separate field, as in the CSV row
/// `2,2025550143`, so only a single-dot decimal (`6,306.2723362`) is a number
/// and phone validation decides the rest.
fn continues_number(bytes: &[u8], start: usize, end: usize) -> bool {
    if !follows_decimal_separator(bytes, start) {
        return false;
    }
    let candidate = &bytes[start..end];
    let is_unsigned_number = candidate
        .iter()
        .all(|byte| byte.is_ascii_digit() || *byte == b'.');
    let dots = candidate.iter().filter(|byte| **byte == b'.').count();
    is_unsigned_number && (bytes[start - 1] == b'.' || dots == 1)
}

/// The end of a card that spans the whole separated digit run at `start`.
fn card_end_at(bytes: &[u8], start: usize) -> Option<usize> {
    let (end, digit_buffer, digit_count) = card_parts_at(bytes, start);
    let digits = &digit_buffer[..digit_count];

    if end == start
        || (end < bytes.len() && bytes[end].is_ascii_alphanumeric())
        || (follows_decimal_separator(bytes, start) && end - start == digits.len())
    {
        return None;
    }

    let groups: Vec<_> = bytes[start..end]
        .split(|b| !b.is_ascii_digit())
        .filter(|g| !g.is_empty())
        .map(|g| g.len())
        .collect();
    let phone_zip = groups == [3, 3, 4, 5];
    (!phone_zip
        && (13..=19).contains(&digits.len())
        && has_supported_card_prefix(digits)
        && passes_luhn(digits))
    .then_some(end)
}

/// Digit-group lengths a formatted card is written in: one contiguous group,
/// 4-4-4-1, 4-4-4-4, 4-4-4-4 followed by one to three digits, 4-6-5 or 4-6-4.
fn has_card_grouping(groups: &[usize]) -> bool {
    match groups {
        [single] => (13..=19).contains(single),
        [4, 4, 4, 1] | [4, 4, 4, 4] | [4, 6, 5] | [4, 6, 4] => true,
        [4, 4, 4, 4, last] => (1..=3).contains(last),
        _ => false,
    }
}

/// A card followed by more digit groups, such as a CVV or an expiry spoken in
/// the same breath: `4111 1111 1111 1111 123`. The card ends at a separator,
/// keeps a card grouping, and is used only when no later group in the run
/// starts a whole-run card, so every card the whole-run rule finds is kept.
fn leading_card_end_at(bytes: &[u8], start: usize) -> Option<usize> {
    let (end, digit_buffer, digit_count) = card_parts_at(bytes, start);
    if digit_count < 14 {
        return None;
    }
    // Separator positions inside the run, with the digit-group lengths before each.
    let mut boundaries = [(0, 0); 19];
    let mut boundary_count = 0;
    let mut groups = [0; 19];
    let mut group_count = 0;
    let mut digits = 0;
    for (position, byte) in bytes.iter().enumerate().take(end).skip(start) {
        if byte.is_ascii_digit() {
            if position == start || !bytes[position - 1].is_ascii_digit() {
                group_count += 1;
            }
            groups[group_count - 1] += 1;
            digits += 1;
        } else {
            boundaries[boundary_count] = (position, group_count);
            boundary_count += 1;
            if card_end_at(bytes, position + 1).is_some() {
                return None;
            }
        }
    }
    debug_assert_eq!(digits, digit_count);
    boundaries[..boundary_count]
        .iter()
        .rev()
        .find_map(|&(position, kept_groups)| {
            let kept = &groups[..kept_groups];
            let card_digits: usize = kept.iter().sum();
            let digits = &digit_buffer[..card_digits];
            ((13..=19).contains(&card_digits)
                && has_card_grouping(kept)
                && !(follows_decimal_separator(bytes, start) && kept.len() == 1)
                && has_supported_card_prefix(digits)
                && passes_luhn(digits))
            .then_some(position)
        })
}

/// Consume a maximal run of single digits separated by one space or hyphen.
/// Mixed-width groups use the ordinary card parser. Overlong single-digit runs
/// cannot be one card and must not be retried at every suffix.
fn isolated_digit_run(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let mut cursor = start;
    let mut count = 0;
    loop {
        if bytes.get(cursor + 1).is_some_and(u8::is_ascii_digit) {
            return None;
        }
        count += 1;
        cursor += 1;
        if bytes.get(cursor).is_some_and(|b| matches!(b, b' ' | b'-'))
            && bytes.get(cursor + 1).is_some_and(u8::is_ascii_digit)
        {
            cursor += 1;
        } else {
            return Some((cursor, count));
        }
    }
}

fn detect_credit_card(text: &str, candidates: &mut Vec<Candidate>) {
    let bytes = text.as_bytes();
    let mut ibans = german::iban_ranges(text).peekable();
    let mut start = 0;

    while start < bytes.len() {
        // Positions that are not a digit-word start are rejected unexamined.
        let Some(next) = next_digit_word_start(bytes, start) else {
            break;
        };
        start = next;

        let isolated_run = if bytes.get(start + 1).is_none_or(|b| !b.is_ascii_digit()) {
            isolated_digit_run(bytes, start)
        } else {
            None
        };
        if let Some((end, count)) = isolated_run {
            if !(13..=19).contains(&count) {
                start = end;
                continue;
            }
        }
        let context_end = bytes[..start]
            .iter()
            .rposition(|b| !matches!(b, b' ' | b'\t' | b':' | b'#' | b'-'))
            .map_or(0, |i| i + 1);
        if context_end >= 4
            && bytes[context_end - 4..context_end].eq_ignore_ascii_case(b"IMEI")
            && (context_end == 4 || !bytes[context_end - 5].is_ascii_alphanumeric())
        {
            start += 1;
            continue;
        }
        if let Some(end) = card_end_at(bytes, start).or_else(|| leading_card_end_at(bytes, start)) {
            while ibans.peek().is_some_and(|iban| iban.end <= start) {
                ibans.next();
            }
            if ibans
                .peek()
                .is_some_and(|iban| iban.start <= start && end <= iban.end)
            {
                start = end;
                continue;
            }
            candidates.push(Candidate {
                label: Label::CreditCard,
                start_byte: start,
                end_byte: end,
            });
            start = end;
        } else {
            start = isolated_run.map_or(start + 1, |(end, _)| end);
        }
    }
}

fn is_leap_year(year: u16) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_valid_date(year: u16, month: u8, day: u8) -> bool {
    year >= 1000 && (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)
}

fn fixed_digits_at(bytes: &[u8], start: usize, width: usize) -> Option<u16> {
    let end = start.checked_add(width)?;

    if end <= bytes.len() && bytes[start..end].iter().all(|byte| byte.is_ascii_digit()) {
        Some(digits_value(&bytes[start..end]))
    } else {
        None
    }
}

fn numeric_date_at(bytes: &[u8], start: usize) -> Option<(usize, u16, u8, u8)> {
    if start + 10 <= bytes.len() && bytes[start + 4] == b'-' && bytes[start + 7] == b'-' {
        let year = fixed_digits_at(bytes, start, 4)?;
        let month = fixed_digits_at(bytes, start + 5, 2)? as u8;
        let day = fixed_digits_at(bytes, start + 8, 2)? as u8;

        return Some((start + 10, year, month, day));
    }

    if start + 10 <= bytes.len()
        && (bytes[start + 2] == b'/' || bytes[start + 2] == b'-')
        && bytes[start + 5] == bytes[start + 2]
    {
        let month = fixed_digits_at(bytes, start, 2)? as u8;
        let day = fixed_digits_at(bytes, start + 3, 2)? as u8;
        let year = fixed_digits_at(bytes, start + 6, 4)?;

        return Some((start + 10, year, month, day));
    }

    None
}

// Full name, then abbreviation, keyed by the shared three-letter prefix. May
// has no separate abbreviation.
fn month_by_prefix(prefix: [u8; 3]) -> Option<(&'static [u8], u8)> {
    Some(match &prefix {
        b"jan" => (b"january", 1),
        b"feb" => (b"february", 2),
        b"mar" => (b"march", 3),
        b"apr" => (b"april", 4),
        b"may" => (b"may", 5),
        b"jun" => (b"june", 6),
        b"jul" => (b"july", 7),
        b"aug" => (b"august", 8),
        b"sep" => (b"september", 9),
        b"oct" => (b"october", 10),
        b"nov" => (b"november", 11),
        b"dec" => (b"december", 12),
        _ => return None,
    })
}

fn month_name_at(bytes: &[u8], start: usize) -> Option<(usize, u8)> {
    let prefix = bytes.get(start..start.checked_add(3)?)?;
    let (name, month) = month_by_prefix([
        prefix[0].to_ascii_lowercase(),
        prefix[1].to_ascii_lowercase(),
        prefix[2].to_ascii_lowercase(),
    ])?;
    let ends_word = |end: usize| end == bytes.len() || !bytes[end].is_ascii_alphabetic();
    let full_end = start + name.len();
    if bytes
        .get(start..full_end)
        .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
        && ends_word(full_end)
    {
        return Some((full_end, month));
    }
    ends_word(start + 3).then_some((start + 3, month))
}

#[cfg(test)]
mod month_name_tests {
    // The previous ordered table scan, kept as the reference for the lookup.
    fn reference(bytes: &[u8], start: usize) -> Option<(usize, u8)> {
        const NAMES: [(&[u8], u8); 23] = [
            (b"january", 1),
            (b"jan", 1),
            (b"february", 2),
            (b"feb", 2),
            (b"march", 3),
            (b"mar", 3),
            (b"april", 4),
            (b"apr", 4),
            (b"may", 5),
            (b"june", 6),
            (b"jun", 6),
            (b"july", 7),
            (b"jul", 7),
            (b"august", 8),
            (b"aug", 8),
            (b"september", 9),
            (b"sep", 9),
            (b"october", 10),
            (b"oct", 10),
            (b"november", 11),
            (b"nov", 11),
            (b"december", 12),
            (b"dec", 12),
        ];
        NAMES.into_iter().find_map(|(name, month)| {
            let end = start + name.len();
            (end <= bytes.len()
                && bytes[start..end].eq_ignore_ascii_case(name)
                && (end == bytes.len() || !bytes[end].is_ascii_alphabetic()))
            .then_some((end, month))
        })
    }

    #[test]
    fn prefix_lookup_matches_the_ordered_table() {
        let words = [
            "January",
            "jan",
            "JAN.",
            "janu",
            "February",
            "feb",
            "Febr",
            "march",
            "Mar",
            "marc",
            "April",
            "apr",
            "May",
            "mayday",
            "may1",
            "June",
            "jun",
            "junE",
            "July",
            "jul",
            "julyx",
            "August",
            "aug",
            "Sept",
            "September",
            "sep",
            "SEPTEMBER",
            "October",
            "oct",
            "nov",
            "November",
            "Dec",
            "december",
            "decembers",
            "de",
            "j",
            "",
            "monday",
            "decade",
            "mai",
            "ja",
            "feé",
        ];
        for word in words {
            for suffix in ["", " ", "1", "x", ",", "é"] {
                let text = format!("{word}{suffix}");
                for start in 0..=text.len() {
                    assert_eq!(
                        super::month_name_at(text.as_bytes(), start),
                        reference(text.as_bytes(), start),
                        "{text:?} at {start}"
                    );
                }
            }
        }
    }
}

fn named_date_at(bytes: &[u8], start: usize) -> Option<(usize, u16, u8, u8)> {
    let (mut cursor, month) = month_name_at(bytes, start)?;

    if bytes.get(cursor) != Some(&b' ') {
        return None;
    }
    cursor += 1;

    let day_start = cursor;
    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() && cursor - day_start < 2 {
        cursor += 1;
    }

    if cursor == day_start || (cursor < bytes.len() && bytes[cursor].is_ascii_digit()) {
        return None;
    }

    let day = digits_value(&bytes[day_start..cursor]) as u8;

    if bytes.get(cursor) != Some(&b',') {
        return None;
    }
    cursor += 1;

    if bytes.get(cursor) != Some(&b' ') {
        return None;
    }
    cursor += 1;

    let year = fixed_digits_at(bytes, cursor, 4)?;
    Some((cursor + 4, year, month, day))
}

fn date_parts_at(bytes: &[u8], start: usize) -> Option<(usize, u16, u8, u8)> {
    numeric_date_at(bytes, start).or_else(|| named_date_at(bytes, start))
}

// Numeric dates contain `-` or `/`; named dates place `,` after the day.
static DATE_SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[-/,]").expect("date separator regex is valid"));

/// Return the end of an accepted date beginning exactly at `start`.
fn date_at(bytes: &[u8], start: usize) -> Option<usize> {
    if (!bytes[start].is_ascii_digit() && !bytes[start].is_ascii_alphabetic())
        || (start > 0 && bytes[start - 1].is_ascii_alphanumeric())
    {
        return None;
    }
    let (end, year, month, day) = date_parts_at(bytes, start)?;
    if end < bytes.len()
        && bytes[end].is_ascii_alphanumeric()
        && !(bytes[end] == b'T' && bytes.get(end + 1).is_some_and(u8::is_ascii_digit))
    {
        return None;
    }
    is_valid_date(year, month, day).then_some(end)
}

/// Every start `date_at` can accept, derived from the separators it requires:
/// `YYYY-` places `-` four bytes in, `MM/` and `MM-` two bytes in, and
/// `<month> <day>,` is the alphabetic word before the space that precedes a
/// one- or two-digit day.
fn date_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = Vec::new();
    for separator in DATE_SEPARATOR.find_iter(text) {
        let at = separator.start();
        if bytes[at] == b',' {
            for day_digits in 1..=2 {
                let Some(space) = at.checked_sub(day_digits + 1) else {
                    continue;
                };
                if bytes[space] == b' ' && bytes[space + 1..at].iter().all(u8::is_ascii_digit) {
                    let name_start = bytes[..space]
                        .iter()
                        .rposition(|byte| !byte.is_ascii_alphabetic())
                        .map_or(0, |delimiter| delimiter + 1);
                    if name_start < space {
                        starts.push(name_start);
                    }
                }
            }
        } else {
            if bytes[at] == b'-' {
                starts.extend(at.checked_sub(4));
            }
            starts.extend(at.checked_sub(2));
        }
    }
    starts.sort_unstable();
    starts.dedup();
    starts
}

fn detect_date(text: &str, candidates: &mut Vec<Candidate>) {
    let bytes = text.as_bytes();
    // Accepted dates are consumed, so a later start inside one is skipped.
    let mut consumed = 0;
    for start in date_starts(text) {
        if start < consumed {
            continue;
        }
        if let Some(end) = date_at(bytes, start) {
            candidates.push(Candidate {
                label: Label::Date,
                start_byte: start,
                end_byte: end,
            });
            consumed = end;
        }
    }
}

#[cfg(test)]
mod date_start_tests {
    use super::*;

    // The previous walk over every byte, kept as the reference.
    fn reference(text: &str) -> Vec<Candidate> {
        let bytes = text.as_bytes();
        let mut candidates = Vec::new();
        let mut start = 0;
        while start < bytes.len() {
            if let Some(end) = date_at(bytes, start) {
                candidates.push(Candidate {
                    label: Label::Date,
                    start_byte: start,
                    end_byte: end,
                });
                start = end;
            } else {
                start += 1;
            }
        }
        candidates
    }

    #[test]
    fn separator_starts_match_the_whole_text_walk() {
        let dates = [
            "2024-02-29",
            "2023-02-29",
            "12/31/2024",
            "12-31-2024",
            "13/01/2024",
            "01/02-2024",
            "March 5, 2026",
            "Sept 5, 2026",
            "sep 15, 2026",
            "May 1, 2026",
            "December 31, 1999",
            "Dec 32, 1999",
            "June 123, 2026",
            "June 12,2026",
            "June  12, 2026",
            "2024-01-01T10:00:00Z",
            "2024-01-01-2024-01-02",
            "12/12/2024/12/12/2024",
            "1-2-3-4",
            "x2024-01-01",
            "2024-01-011",
            "May 5, 2024-05-05",
            "1March 5, 2026",
            "Ümarch 5, 2026",
        ];
        for date in dates {
            for (before, after) in [
                ("", ""),
                (" ", "."),
                ("é", "中"),
                ("on ", ", then"),
                ("(", ")"),
            ] {
                let text = format!("due {before}{date}{after} and {date}");
                let mut found = Vec::new();
                detect_date(&text, &mut found);
                assert_eq!(found, reference(&text), "{text}");
            }
        }
    }
}

fn zip_end_at(bytes: &[u8], start: usize) -> Option<usize> {
    let five_digit_end = start + 5;

    if five_digit_end > bytes.len()
        || !bytes[start..five_digit_end]
            .iter()
            .all(|byte| byte.is_ascii_digit())
    {
        return None;
    }

    if bytes.get(five_digit_end) == Some(&b'-') {
        if five_digit_end + 1 < bytes.len() && date_at(bytes, five_digit_end + 1).is_some() {
            return Some(five_digit_end);
        }
        let zip_plus_four_end = five_digit_end + 5;

        if zip_plus_four_end <= bytes.len()
            && bytes[five_digit_end + 1..zip_plus_four_end]
                .iter()
                .all(|byte| byte.is_ascii_digit())
        {
            return Some(zip_plus_four_end);
        }

        return None;
    }

    Some(five_digit_end)
}

fn detect_zip_code(text: &str, candidates: &mut Vec<Candidate>) {
    let bytes = text.as_bytes();
    let mut start = 0;

    while start < bytes.len() {
        // Positions that are not a digit-word start are rejected unexamined.
        let Some(next) = next_digit_word_start(bytes, start) else {
            break;
        };
        start = next;

        let Some(end) = zip_end_at(bytes, start) else {
            start += 1;
            continue;
        };

        if end < bytes.len() && bytes[end].is_ascii_alphanumeric() {
            start += 1;
            continue;
        }

        if (start > 0 && matches!(bytes[start - 1], b'$' | b'-' | b'.'))
            || (bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit))
        {
            start += 1;
            continue;
        }
        candidates.push(Candidate {
            label: Label::ZipCode,
            start_byte: start,
            end_byte: end,
        });
        start = end;
    }
}

fn ipv4_end_at(bytes: &[u8], start: usize) -> Option<usize> {
    let mut end = start;

    for group in 0..4 {
        let group_start = end;

        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }

        if !(1..=3).contains(&(end - group_start)) {
            return None;
        }

        if group < 3 {
            if bytes.get(end) != Some(&b'.') {
                return None;
            }
            end += 1;
        }
    }

    Some(end)
}

// Reference for the run-cached IPv6 end in `detect_ip_address_in`.
#[cfg(test)]
fn ipv6_end_at(bytes: &[u8], start: usize) -> Option<usize> {
    if !bytes[start].is_ascii_hexdigit() && bytes[start] != b':' {
        return None;
    }

    let mut end = start;
    let mut has_colon = false;

    while end < bytes.len() && (bytes[end].is_ascii_hexdigit() || bytes[end] == b':') {
        has_colon |= bytes[end] == b':';
        end += 1;
    }

    if has_colon && bytes.get(end) == Some(&b'.') {
        while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
            end += 1;
        }
    }
    has_colon.then_some(end)
}

fn has_ip_boundaries(bytes: &[u8], start: usize, end: usize) -> bool {
    (start == 0 || !bytes[start - 1].is_ascii_alphanumeric())
        && (end == bytes.len() || !bytes[end].is_ascii_alphanumeric())
}

fn is_part_of_longer_ipv4(bytes: &[u8], start: usize, end: usize) -> bool {
    (start >= 2 && bytes[start - 1] == b'.' && bytes[start - 2].is_ascii_digit())
        || (bytes.get(end) == Some(&b'.')
            && bytes.get(end + 1).is_some_and(|byte| byte.is_ascii_digit()))
}

fn is_valid_ipv4(bytes: &[u8], start: usize, end: usize) -> bool {
    let Ok(candidate) = std::str::from_utf8(&bytes[start..end]) else {
        return false;
    };

    candidate.parse::<Ipv4Addr>().is_ok()
}

// Eight four-digit groups and seven colons; hexadecimal-and-colon text any
// longer cannot parse, so it is rejected without validating the whole run.
const MAX_IPV6_HEX_COLON_LENGTH: usize = 45;

fn is_valid_ipv6(bytes: &[u8], start: usize, end: usize) -> bool {
    if end - start > MAX_IPV6_HEX_COLON_LENGTH {
        return false;
    }
    let Ok(candidate) = std::str::from_utf8(&bytes[start..end]) else {
        return false;
    };

    // Ambiguous short hex pairs resemble source-language paths or clock times.
    // Keep loopback and complete addresses, but exclude bare :: and short pairs.
    let groups: Vec<_> = candidate
        .split(':')
        .filter(|part| !part.is_empty())
        .collect();
    let plausible = candidate == "::1"
        || candidate.contains('.')
        || groups.len() >= 3
        || (groups.len() >= 2 && groups.iter().any(|part| part.len() >= 3));
    plausible && candidate.parse::<Ipv6Addr>().is_ok()
}

// IPv4 addresses contain a period and IPv6 addresses a colon.
static IP_SEPARATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[.:]").expect("IP separator regex is valid"));

fn ip_segment_byte(byte: u8) -> bool {
    byte.is_ascii_hexdigit() || matches!(byte, b'.' | b':')
}

fn detect_ip_address(text: &str, candidates: &mut Vec<Candidate>) {
    let bytes = text.as_bytes();
    let mut search = 0;
    // Every candidate start and address lies in one maximal run of hexadecimal
    // digits, periods and colons. Runs without a separator cannot hold an
    // address, so only runs around a separator are walked.
    while let Some(separator) = IP_SEPARATOR.find_at(text, search) {
        let separator = separator.start();
        let segment_start = bytes[..separator]
            .iter()
            .rposition(|byte| !ip_segment_byte(*byte))
            .map_or(0, |delimiter| delimiter + 1);
        let segment_end = bytes[separator..]
            .iter()
            .position(|byte| !ip_segment_byte(*byte))
            .map_or(bytes.len(), |delimiter| separator + delimiter);
        detect_ip_address_in(bytes, segment_start, segment_end, candidates);
        search = segment_end;
    }
}

fn detect_ip_address_in(
    bytes: &[u8],
    segment_start: usize,
    segment_end: usize,
    candidates: &mut Vec<Candidate>,
) {
    let mut start = segment_start;
    // A date's final component can look like an IPv6 hextet after ':' joins
    // the next field. Date syntax is at most "September 30, 2024" (18 bytes).
    for date_start in segment_start.saturating_sub(18)..=segment_start {
        if let Some(end) = date_at(bytes, date_start).filter(|end| *end > segment_start) {
            start = end;
            break;
        }
    }
    // The hexadecimal-and-colon run containing `start` and its last colon. Every
    // start inside one run shares its end, so the run is scanned once, not once
    // per start; without this a long run of `a:` takes quadratic time.
    let mut run_end = segment_start;
    let mut last_colon = None;

    while start < segment_end {
        if (!bytes[start].is_ascii_hexdigit() && bytes[start] != b':')
            || (start > 0 && bytes[start - 1].is_ascii_alphanumeric())
        {
            start += 1;
            continue;
        }

        if let Some(end) = ipv4_end_at(bytes, start) {
            if has_ip_boundaries(bytes, start, end)
                && !is_part_of_longer_ipv4(bytes, start, end)
                && is_valid_ipv4(bytes, start, end)
            {
                candidates.push(Candidate {
                    label: Label::IpAddress,
                    start_byte: start,
                    end_byte: end,
                });
                start = end;
                continue;
            }
        }

        if start >= run_end {
            run_end = bytes[start..]
                .iter()
                .position(|byte| !byte.is_ascii_hexdigit() && *byte != b':')
                .map_or(bytes.len(), |offset| start + offset);
            last_colon = bytes[start..run_end]
                .iter()
                .rposition(|byte| *byte == b':')
                .map(|offset| start + offset);
        }
        let ipv6_end =
            (run_end > start && last_colon.is_some_and(|colon| colon >= start)).then_some(run_end);
        if let Some(mut end) = ipv6_end {
            // An IPv4-mapped address must be validated and redacted as a whole.
            if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
                while end < segment_end && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
                    end += 1;
                }
            }
            if has_ip_boundaries(bytes, start, end) && is_valid_ipv6(bytes, start, end) {
                candidates.push(Candidate {
                    label: Label::IpAddress,
                    start_byte: start,
                    end_byte: end,
                });
                start = end;
                continue;
            }
        }

        start += 1;
    }
}

#[cfg(test)]
mod leading_card_tests {
    use super::*;

    fn cards(text: &str) -> Vec<&str> {
        scan(text)
            .into_iter()
            .filter(|finding| finding.entity_type == "CREDIT_CARD")
            .map(|finding| &text[finding.byte_range.start..finding.byte_range.end])
            .collect()
    }

    #[test]
    fn detects_a_card_followed_by_a_cvv_or_expiry() {
        for (text, card) in [
            ("card 4111 1111 1111 1111 123 ok", "4111 1111 1111 1111"),
            ("card 4111 1111 1111 1111 12/25 ok", "4111 1111 1111 1111"),
            ("card 4111-1111-1111-1111 1225 123", "4111-1111-1111-1111"),
            ("card 4111111111111111 123", "4111111111111111"),
            ("card 4222 2222 2222 2 123", "4222 2222 2222 2"),
            ("amex 3782 822463 10005 1234", "3782 822463 10005"),
        ] {
            assert_eq!(cards(text), [card], "{text}");
        }
        let text = "card 4111 1111 1111 1111 123";
        let redacted = transform(
            text,
            &scan(text),
            &TransformationConfig::new(TransformationStrategy::Redact),
        )
        .unwrap();
        assert_eq!(redacted.text, "card [CREDIT_CARD] 123");
    }

    #[test]
    fn leading_cards_need_a_separator_a_card_grouping_and_a_valid_number() {
        for text in [
            // No separator: a longer contiguous number is not cut.
            "id 4111111111111111123",
            // Luhn fails for every leading part.
            "card 4111 1111 1111 1112 123",
            // `4096 1024 2048 109` passes Luhn, but 4-4-4-3 is a number list.
            "sizes 4096 1024 2048 109 256 128",
            // A contiguous leading part after a decimal stays suppressed.
            "ratio 3.4111111111111111 123",
        ] {
            assert!(cards(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn whole_run_cards_later_in_the_run_take_precedence() {
        // `4008 4111 1111 1111` passes Luhn, but the whole-run card that starts
        // at the second group was already found and must not be cut short.
        assert_eq!(
            cards("ref 4008 4111 1111 1111 1111"),
            ["4111 1111 1111 1111"]
        );
        assert_eq!(
            cards("card 4111 1111 1111 1111 110"),
            ["4111 1111 1111 1111 110"]
        );
    }

    #[test]
    fn leading_cards_preserve_unicode_offsets_and_structured_ranges() {
        let text = "👋 e\u{301} card 4111 1111 1111 1111 12/25 中";
        let config = ScanConfig::new()
            .with_entities(vec!["CREDIT_CARD".into()])
            .unwrap();
        let findings = scan_with_config(text, &config);
        assert_eq!(findings.len(), 1);
        let finding = &findings[0];
        assert_eq!(finding.matched_text, "4111 1111 1111 1111");
        assert_eq!(finding.byte_range, TextRange { start: 14, end: 33 });
        assert_eq!(finding.codepoint_range, TextRange { start: 10, end: 29 });
        assert_eq!(
            utf16_range(text, finding.byte_range).unwrap(),
            TextRange { start: 11, end: 30 }
        );
        let data = serde_json::json!({"card": text});
        let structured =
            structured::scan(&data, &structured::StructuredScanConfig::default()).unwrap();
        let cards: Vec<_> = structured
            .findings
            .iter()
            .filter(|located| located.finding.entity_type == "CREDIT_CARD")
            .collect();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].path, "/card");
        assert_eq!(&cards[0].finding, finding);
    }

    #[test]
    fn card_groupings() {
        for groups in [
            &[16][..],
            &[4, 4, 4, 4],
            &[4, 4, 4, 1],
            &[4, 4, 4, 4, 1],
            &[4, 4, 4, 4, 3],
            &[4, 6, 5],
            &[4, 6, 4],
        ] {
            assert!(has_card_grouping(groups), "{groups:?}");
        }
        for groups in [
            &[][..],
            &[12],
            &[4, 4, 4, 3],
            &[4, 4, 4, 2],
            &[4, 4, 4, 4, 4],
            &[4, 4, 4, 3, 3],
            &[4, 4, 5],
            &[3, 4, 4, 4],
            &[4, 6, 6],
        ] {
            assert!(!has_card_grouping(groups), "{groups:?}");
        }
    }
}

#[cfg(test)]
mod digit_start_tests {
    use super::*;

    #[test]
    fn word_digit_test_is_exact_for_every_byte_in_every_lane() {
        for lane in 0..8 {
            for byte in 0..=u8::MAX {
                let mut word = [b'x'; 8];
                word[lane] = byte;
                assert_eq!(
                    word_has_ascii_digit(u64::from_le_bytes(word)),
                    byte.is_ascii_digit(),
                    "lane {lane} byte {byte:#04x}"
                );
            }
        }
    }

    #[test]
    fn digit_word_starts_match_a_byte_by_byte_walk() {
        let text = "a1 22 b33 4é5 中6 x-7 ..8\n9999999999 ab12cd 0 ~~~~~~~~~~~~~~~~1";
        let bytes = text.as_bytes();
        let expected: Vec<_> = (0..bytes.len())
            .filter(|&index| {
                bytes[index].is_ascii_digit()
                    && (index == 0 || !bytes[index - 1].is_ascii_alphanumeric())
            })
            .collect();
        for from in 0..=bytes.len() {
            let found = next_digit_word_start(bytes, from);
            assert_eq!(
                found,
                expected.iter().copied().find(|&index| index >= from),
                "{from}"
            );
        }
    }
}

#[cfg(test)]
mod ip_segment_tests {
    use super::*;

    // The previous detector: a fresh IPv6 run scan for every start.
    fn reference(bytes: &[u8]) -> Vec<Candidate> {
        let mut candidates = Vec::new();
        let mut start = 0;
        while start < bytes.len() {
            if (!bytes[start].is_ascii_hexdigit() && bytes[start] != b':')
                || (start > 0 && bytes[start - 1].is_ascii_alphanumeric())
            {
                start += 1;
                continue;
            }
            if let Some(end) = ipv4_end_at(bytes, start) {
                if has_ip_boundaries(bytes, start, end)
                    && !is_part_of_longer_ipv4(bytes, start, end)
                    && is_valid_ipv4(bytes, start, end)
                {
                    candidates.push(Candidate {
                        label: Label::IpAddress,
                        start_byte: start,
                        end_byte: end,
                    });
                    start = end;
                    continue;
                }
            }
            if let Some(end) = ipv6_end_at(bytes, start) {
                if has_ip_boundaries(bytes, start, end) && is_valid_ipv6(bytes, start, end) {
                    candidates.push(Candidate {
                        label: Label::IpAddress,
                        start_byte: start,
                        end_byte: end,
                    });
                    start = end;
                    continue;
                }
            }
            start += 1;
        }
        candidates
    }

    #[test]
    fn cached_runs_match_the_per_start_scan() {
        for text in [
            "::1 fe80::1 a:b ::ffff:1.2.3.4 1:2:3:4:5:6:7:8 1:2:3:4:5:6:7:8:9",
            ":::: a::b::c ff:: ::ff 2001:db8::1:: :a: x:1 1.2.3.4:5 ab:cd.ef",
            "0000:0000:0000:0000:0000:0000:0000:0001 00000:1::",
        ] {
            let mut found = Vec::new();
            detect_ip_address(text, &mut found);
            assert_eq!(found, reference(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn long_colon_runs_are_linear() {
        // Previously quadratic: 400 KB of `a:` took over 30 seconds.
        for text in ["a:".repeat(200_000), ":".repeat(400_000)] {
            let mut found = Vec::new();
            detect_ip_address(&text, &mut found);
            let expected = Vec::new();
            assert_eq!(found, expected);
        }
    }

    #[test]
    fn separator_runs_match_the_whole_text_walk() {
        let addresses = [
            "192.168.0.1",
            "10.0.0.256",
            "1.2.3",
            "1.2.3.4.5",
            "::1",
            "2001:db8::ff00:42:8329",
            "fe80::1%eth0",
            "::ffff:192.0.2.1",
            "12:34:56",
            "a:b",
            "deadbeef",
            "1.2.3.4:8080",
            "[2001:db8::1]:443",
            "3.5",
            "v1.2.3.4",
            "1.2.3.4a",
            ":::",
            "ab.cd",
        ];
        for address in addresses {
            for (before, after) in [
                ("", ""),
                (" ", "."),
                ("x", ""),
                ("é", "中"),
                ("ip=", ","),
                ("(", ")"),
                ("..", "::"),
            ] {
                let text = format!("host {before}{address}{after} cafe {address}");
                let mut found = Vec::new();
                detect_ip_address(&text, &mut found);
                let mut reference = Vec::new();
                detect_ip_address_in(text.as_bytes(), 0, text.len(), &mut reference);
                assert_eq!(found, reference, "{text}");
            }
        }
    }
}

#[cfg(test)]
mod selection_tests;

#[cfg(test)]
mod scan_selection_tests;

#[cfg(test)]
mod tests {
    mod synthetic_fixtures {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/synthetic_fixtures.rs"
        ));
    }
    use super::{
        Finding, FindingValidationError, KeyProvider, KeyProviderError, KeyProviderErrorKind,
        KeyProviderFuture, KeySelector, MAX_REGEX_PATTERN_BYTES, MAX_REGEX_RULES, MaskConfig,
        MaskConfigError, MaskReveal, NoKeyProvider, PrivacyContext, PrivacyError, PrivacyErrorCode,
        PrivacyErrorReason, PrivacyManager, RegexAllowRule, ResolvedKey, RestoreProviderFuture,
        RestoredValue, ScanAndTransformConfig, TextRange, TokenProvider, TokenProviderError,
        TokenProviderErrorKind, TokenizeProviderFuture, TokenizeResult, TransformationConfig,
        TransformationStrategy, parse_scan_and_transform_config, parse_transformation_config,
        required_restore_items, restore_with_results, scan, scan_and_transform, transform,
        utf16_range,
    };
    use futures::executor::block_on;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    #[test]
    fn utf16_ranges_match_javascript_string_offsets() {
        let text = "👋 jane@example.com";

        assert_eq!(
            utf16_range(text, TextRange { start: 5, end: 21 }),
            Ok(TextRange { start: 3, end: 19 })
        );
    }

    #[test]
    fn utf16_ranges_reject_invalid_byte_boundaries() {
        assert!(utf16_range("👋", TextRange { start: 1, end: 4 }).is_err());
    }

    #[derive(Default)]
    struct TestKeyProvider {
        responses: BTreeMap<(String, Option<String>), (Vec<u8>, String)>,
        failure: Option<KeyProviderErrorKind>,
        calls: Mutex<Vec<(String, Option<String>)>>,
        order: Option<Arc<Mutex<Vec<&'static str>>>>,
    }

    impl TestKeyProvider {
        fn with_key(
            mut self,
            key_ref: &str,
            requested_version: Option<&str>,
            key: Vec<u8>,
            resolved_version: &str,
        ) -> Self {
            self.responses.insert(
                (key_ref.to_owned(), requested_version.map(str::to_owned)),
                (key, resolved_version.to_owned()),
            );
            self
        }

        fn failing(kind: KeyProviderErrorKind) -> Self {
            Self {
                failure: Some(kind),
                ..Self::default()
            }
        }

        fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }

        fn with_order(mut self, order: Arc<Mutex<Vec<&'static str>>>) -> Self {
            self.order = Some(order);
            self
        }
    }

    impl KeyProvider for TestKeyProvider {
        fn resolve_key(&self, selector: KeySelector) -> KeyProviderFuture<'_> {
            if let Some(order) = &self.order {
                order.lock().unwrap().push("key");
            }
            let identity = (
                selector.key_ref().to_owned(),
                selector.key_version().map(str::to_owned),
            );
            self.calls.lock().unwrap().push(identity.clone());
            let response = self.responses.get(&identity).cloned();
            let failure = self.failure;
            Box::pin(async move {
                if let Some(kind) = failure {
                    return Err(KeyProviderError::new(kind));
                }
                let (key, version) = response
                    .ok_or_else(|| KeyProviderError::new(KeyProviderErrorKind::NotFound))?;
                Ok(ResolvedKey::new(key, version))
            })
        }
    }

    type TokenRecord = (String, String, String, String);

    #[derive(Clone, Default)]
    struct TestTokenProvider {
        next: Arc<AtomicUsize>,
        records: Arc<Mutex<BTreeMap<Vec<u8>, TokenRecord>>>,
        tokenize_calls: Arc<Mutex<Vec<(String, usize)>>>,
        order: Option<Arc<Mutex<Vec<&'static str>>>>,
    }

    impl TokenProvider for TestTokenProvider {
        fn tokenize_batch(
            &self,
            scope: &str,
            items: Vec<super::TokenizeItem>,
        ) -> TokenizeProviderFuture<'_> {
            if let Some(order) = &self.order {
                order.lock().unwrap().push("token");
            }
            let scope = scope.to_owned();
            let records = Arc::clone(&self.records);
            let next = Arc::clone(&self.next);
            self.tokenize_calls
                .lock()
                .unwrap()
                .push((scope.clone(), items.len()));
            Box::pin(async move {
                Ok(items
                    .into_iter()
                    .map(|item| {
                        let payload = next.fetch_add(1, Ordering::SeqCst).to_be_bytes().to_vec();
                        records.lock().unwrap().insert(
                            payload.clone(),
                            (
                                scope.clone(),
                                item.token_ref().to_owned(),
                                "active-7".to_owned(),
                                item.exact_value().to_owned(),
                            ),
                        );
                        TokenizeResult::new(item.id(), payload, "active-7")
                    })
                    .collect())
            })
        }

        fn restore_batch(
            &self,
            scope: &str,
            items: Vec<super::RestoreItem>,
        ) -> RestoreProviderFuture<'_> {
            let scope = scope.to_owned();
            let records = Arc::clone(&self.records);
            Box::pin(async move {
                let records = records.lock().unwrap();
                items
                    .into_iter()
                    .map(|item| {
                        let Some((bound_scope, token_ref, version, value)) =
                            records.get(item.payload())
                        else {
                            return Err(TokenProviderError::new(TokenProviderErrorKind::NotFound));
                        };
                        if bound_scope != &scope
                            || token_ref != item.token_ref()
                            || version != item.resolved_version()
                        {
                            return Err(TokenProviderError::new(
                                TokenProviderErrorKind::AccessDenied,
                            ));
                        }
                        Ok(RestoredValue::new(item.id(), value))
                    })
                    .collect()
            })
        }
    }

    impl TestTokenProvider {
        fn with_order(mut self, order: Arc<Mutex<Vec<&'static str>>>) -> Self {
            self.order = Some(order);
            self
        }
    }

    #[test]
    fn german_fixtures_use_existing_key_and_token_providers() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "german",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("german").unwrap();
        for line in include_str!("../../../fixtures/german.jsonl").lines() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            if row["sample"] != true {
                continue;
            }
            let text = row["text"].as_str().unwrap();
            let entities: Vec<_> = row["entities"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["label"].clone())
                .collect();
            for strategy in [
                json!({"strategy":"pseudonymize","key_ref":"german"}),
                json!({"strategy":"tokenize","token_ref":"german"}),
            ] {
                let config = parse_scan_and_transform_config(&json!({"scan":row["config"],"transform":{"default":strategy,"entities":entities}})).unwrap();
                let result = block_on(manager.scan_and_transform_with_context(
                    text,
                    &config,
                    Some(&context),
                ))
                .unwrap();
                assert_eq!(result.transformations.len(), entities.len());
                assert_ne!(result.text, text);
                if strategy["strategy"] == "tokenize" {
                    assert_eq!(
                        block_on(manager.restore(&result.text, &context))
                            .unwrap()
                            .text,
                        text
                    );
                }
            }
        }
    }

    #[test]
    fn private_key_fixtures_use_existing_key_and_token_providers() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "german",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("german").unwrap();
        for line in include_str!("../../../fixtures/private-key.jsonl").lines() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            if row["sample"] != true {
                continue;
            }
            let text = row["text"].as_str().unwrap();
            let entities: Vec<_> = row["entities"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["label"].clone())
                .collect();
            for strategy in [
                json!({"strategy":"pseudonymize","key_ref":"german"}),
                json!({"strategy":"tokenize","token_ref":"german"}),
            ] {
                let config = parse_scan_and_transform_config(&json!({"scan":row["config"],"transform":{"default":strategy,"entities":entities}})).unwrap();
                let result = block_on(manager.scan_and_transform_with_context(
                    text,
                    &config,
                    Some(&context),
                ))
                .unwrap();
                assert_eq!(result.transformations.len(), entities.len());
                assert_ne!(result.text, text);
                if strategy["strategy"] == "tokenize" {
                    assert_eq!(
                        block_on(manager.restore(&result.text, &context))
                            .unwrap()
                            .text,
                        text
                    );
                }
            }
        }
    }

    #[test]
    fn uuid_provider_round_trip() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "uuid",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("uuid").unwrap();
        let text = "👋 550e8400-e29b-41d4-a716-446655440000";
        for strategy in [
            json!({"strategy":"pseudonymize","key_ref":"uuid"}),
            json!({"strategy":"tokenize","token_ref":"uuid"}),
        ] {
            let config = parse_scan_and_transform_config(&json!({"scan":{"detect_uuid":true},"transform":{"default":strategy,"entities":["UUID"]}})).unwrap();
            let result =
                block_on(manager.scan_and_transform_with_context(text, &config, Some(&context)))
                    .unwrap();
            assert_eq!(result.transformations.len(), 1);
            assert_ne!(result.text, text);
            if strategy["strategy"] == "tokenize" {
                assert_eq!(
                    block_on(manager.restore(&result.text, &context))
                        .unwrap()
                        .text,
                    text
                );
            }
        }
    }

    #[test]
    fn labelled_account_numbers_use_existing_key_and_token_providers() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "account",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("account").unwrap();
        for text in [
            "👋 account number: 00123456",
            "👋 account ending in 1234",
            "👋 account number: XXXX1234",
        ] {
            for strategy in [
                json!({"strategy":"pseudonymize","key_ref":"account"}),
                json!({"strategy":"tokenize","token_ref":"account"}),
            ] {
                let config = parse_scan_and_transform_config(&json!({
                    "transform":{"default":strategy,"entities":["ACCOUNT_NUMBER"]}
                }))
                .unwrap();
                let result = block_on(manager.scan_and_transform_with_context(
                    text,
                    &config,
                    Some(&context),
                ))
                .unwrap();
                assert_eq!(result.transformations.len(), 1);
                assert!(!result.text.contains("1234"));
                assert!(result.text.starts_with("👋 account"));
                if strategy["strategy"] == "tokenize" {
                    assert_eq!(
                        block_on(manager.restore(&result.text, &context))
                            .unwrap()
                            .text,
                        text
                    );
                }
            }
        }
    }

    #[test]
    fn labelled_street_addresses_use_existing_key_and_token_providers() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "street",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("street").unwrap();
        let text = "👋 Street address: 12 Willow Road, Unit 4B, Anytown";
        for strategy in [
            json!({"strategy":"pseudonymize","key_ref":"street"}),
            json!({"strategy":"tokenize","token_ref":"street"}),
        ] {
            let config = parse_scan_and_transform_config(
                &json!({"transform":{"default":strategy,"entities":["STREET_ADDRESS"]}}),
            )
            .unwrap();
            let result =
                block_on(manager.scan_and_transform_with_context(text, &config, Some(&context)))
                    .unwrap();
            assert_eq!(result.transformations.len(), 1);
            assert!(!result.text.contains("Willow"));
            assert!(result.text.ends_with(", Anytown"));
            if strategy["strategy"] == "tokenize" {
                assert_eq!(
                    block_on(manager.restore(&result.text, &context))
                        .unwrap()
                        .text,
                    text
                );
            }
        }
    }

    #[test]
    fn us_routing_number_fixtures_use_existing_key_and_token_providers() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "german",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("german").unwrap();
        for line in include_str!("../../../fixtures/us-routing-number.jsonl").lines() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            if row["sample"] != true {
                continue;
            }
            let text = row["text"].as_str().unwrap();
            let expected_count = row["entities"].as_array().unwrap().len();
            let entities = vec!["US_ROUTING_NUMBER"];
            for strategy in [
                json!({"strategy":"pseudonymize","key_ref":"german"}),
                json!({"strategy":"tokenize","token_ref":"german"}),
            ] {
                let config = parse_scan_and_transform_config(&json!({"scan":row["config"],"transform":{"default":strategy,"entities":entities}})).unwrap();
                let result = block_on(manager.scan_and_transform_with_context(
                    text,
                    &config,
                    Some(&context),
                ))
                .unwrap();
                assert_eq!(result.transformations.len(), expected_count);
                assert_ne!(result.text, text);
                if strategy["strategy"] == "tokenize" {
                    assert_eq!(
                        block_on(manager.restore(&result.text, &context))
                            .unwrap()
                            .text,
                        text
                    );
                }
            }
        }
    }

    #[test]
    fn credential_uri_fixtures_use_existing_key_and_token_providers() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "german",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("german").unwrap();
        for line in include_str!("../../../fixtures/credential-uri.jsonl").lines() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            if row["sample"] != true {
                continue;
            }
            let text = row["text"].as_str().unwrap();
            let expected_count = row["entities"].as_array().unwrap().len();
            let entities = vec!["CREDENTIAL_URI"];
            for strategy in [
                json!({"strategy":"pseudonymize","key_ref":"german"}),
                json!({"strategy":"tokenize","token_ref":"german"}),
            ] {
                let config = parse_scan_and_transform_config(&json!({"scan":row["config"],"transform":{"default":strategy,"entities":entities}})).unwrap();
                let result = block_on(manager.scan_and_transform_with_context(
                    text,
                    &config,
                    Some(&context),
                ))
                .unwrap();
                assert_eq!(result.transformations.len(), expected_count);
                assert_ne!(result.text, text);
                if strategy["strategy"] == "tokenize" {
                    assert_eq!(
                        block_on(manager.restore(&result.text, &context))
                            .unwrap()
                            .text,
                        text
                    );
                }
            }
        }
    }

    #[test]
    fn npi_fixtures_use_existing_key_and_token_providers() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "german",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("german").unwrap();
        for line in include_str!("../../../fixtures/npi.jsonl").lines() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            if row["sample"] != true {
                continue;
            }
            let text = row["text"].as_str().unwrap();
            let expected_count = row["entities"].as_array().unwrap().len();
            let entities = vec!["NPI"];
            for strategy in [
                json!({"strategy":"pseudonymize","key_ref":"german"}),
                json!({"strategy":"tokenize","token_ref":"german"}),
            ] {
                let config = parse_scan_and_transform_config(&json!({"scan":row["config"],"transform":{"default":strategy,"entities":entities}})).unwrap();
                let result = block_on(manager.scan_and_transform_with_context(
                    text,
                    &config,
                    Some(&context),
                ))
                .unwrap();
                assert_eq!(result.transformations.len(), expected_count);
                assert_ne!(result.text, text);
                if strategy["strategy"] == "tokenize" {
                    assert_eq!(
                        block_on(manager.restore(&result.text, &context))
                            .unwrap()
                            .text,
                        text
                    );
                }
            }
        }
    }

    #[test]
    fn api_key_fixtures_use_existing_key_and_token_providers() {
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "german",
            None,
            vec![7; 32],
            "1",
        ))
        .with_token_provider(TestTokenProvider::default());
        let context = PrivacyContext::new("german").unwrap();
        for line in include_str!("../../../fixtures/api-key.jsonl").lines() {
            let row: serde_json::Value =
                synthetic_fixtures::expand(serde_json::from_str(line).unwrap());
            if row["sample"] != true {
                continue;
            }
            let text = row["text"].as_str().unwrap();
            for strategy in [
                json!({"strategy":"pseudonymize","key_ref":"german"}),
                json!({"strategy":"tokenize","token_ref":"german"}),
            ] {
                let config = parse_scan_and_transform_config(&json!({"scan":row["config"],"transform":{"default":strategy,"entities":["API_KEY"]}})).unwrap();
                let result = block_on(manager.scan_and_transform_with_context(
                    text,
                    &config,
                    Some(&context),
                ))
                .unwrap();
                assert_eq!(
                    result.transformations.len(),
                    row["entities"].as_array().unwrap().len()
                );
                assert_ne!(result.text, text);
                if strategy["strategy"] == "tokenize" {
                    assert_eq!(
                        block_on(manager.restore(&result.text, &context))
                            .unwrap()
                            .text,
                        text
                    );
                }
            }
        }
    }

    fn config(strategy: TransformationStrategy) -> TransformationConfig {
        TransformationConfig::new(strategy)
    }

    fn assert_transformation_source(transformation: &super::Transformation, finding: &Finding) {
        assert_eq!(transformation.entity_type, finding.entity_type);
        assert_eq!(transformation.source_byte_range, finding.byte_range);
        assert_eq!(
            transformation.source_codepoint_range,
            finding.codepoint_range
        );
        assert_eq!(transformation.confidence, finding.confidence);
        assert_eq!(transformation.detector_name, finding.detector_name);
        assert_eq!(transformation.detector_version, finding.detector_version);
    }

    fn expected_finding(
        entity_type: &str,
        matched_text: &str,
        byte_range: (usize, usize),
        codepoint_range: (usize, usize),
        detector_name: &str,
    ) -> Finding {
        Finding {
            entity_type: entity_type.to_owned(),
            matched_text: matched_text.to_owned(),
            byte_range: TextRange {
                start: byte_range.0,
                end: byte_range.1,
            },
            codepoint_range: TextRange {
                start: codepoint_range.0,
                end: codepoint_range.1,
            },
            confidence: None,
            detector_name: detector_name.to_owned(),
            detector_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        }
    }

    fn expected_ascii_finding(
        entity_type: &str,
        matched_text: &str,
        start: usize,
        end: usize,
        detector_name: &str,
    ) -> Finding {
        expected_finding(
            entity_type,
            matched_text,
            (start, end),
            (start, end),
            detector_name,
        )
    }

    fn supplied_ascii_finding(
        text: &str,
        entity_type: &str,
        start: usize,
        end: usize,
        confidence: Option<f32>,
        detector_name: &str,
    ) -> Finding {
        Finding {
            entity_type: entity_type.to_owned(),
            matched_text: text[start..end].to_owned(),
            byte_range: TextRange { start, end },
            codepoint_range: TextRange { start, end },
            confidence,
            detector_name: detector_name.to_owned(),
            detector_version: Some("1".to_owned()),
        }
    }

    #[test]
    fn empty_input_has_no_entities() {
        assert!(scan("").is_empty());
    }

    #[test]
    fn detects_email_without_trailing_punctuation() {
        assert_eq!(
            scan("Contact jane@example.com."),
            vec![expected_ascii_finding(
                "EMAIL",
                "jane@example.com",
                8,
                24,
                "datafog-core/email",
            )]
        );
    }

    #[test]
    fn reports_email_byte_and_codepoint_ranges() {
        let text = "👋 jane@example.com";
        assert_eq!(
            scan(text),
            vec![expected_finding(
                "EMAIL",
                "jane@example.com",
                (5, 21),
                (2, 18),
                "datafog-core/email",
            )]
        );

        let finding = &scan(text)[0];
        assert_eq!(
            &text[finding.byte_range.start..finding.byte_range.end],
            finding.matched_text
        );
        assert_eq!(
            text.chars()
                .skip(finding.codepoint_range.start)
                .take(finding.codepoint_range.end - finding.codepoint_range.start)
                .collect::<String>(),
            finding.matched_text
        );
    }

    #[test]
    fn detects_north_american_phone_number() {
        assert_eq!(
            scan("Call (212) 555-0100."),
            vec![expected_ascii_finding(
                "PHONE",
                "(212) 555-0100",
                5,
                19,
                "datafog-core/phone",
            )]
        );
    }

    #[test]
    fn detects_international_phone_number() {
        assert_eq!(
            scan("Intl +44 20 7946 0958"),
            vec![expected_ascii_finding(
                "PHONE",
                "+44 20 7946 0958",
                5,
                21,
                "datafog-core/phone",
            )]
        );
    }

    #[test]
    fn rejects_short_or_embedded_phone_candidates() {
        assert!(scan("Call 555-0100").is_empty());
        assert!(scan("order212-555-0100x").is_empty());
    }

    #[test]
    fn detects_phone_numbers_following_nanp_rule() {
        for phone in [
            "2125550100",
            "212-555-0100",
            "212.555.0100",
            "1-212-555-0100",
            "12125550100",
            "9995550100",
            "2122220100",
        ] {
            let text = format!("Call {phone}.");
            assert_eq!(
                scan(&text),
                vec![expected_ascii_finding(
                    "PHONE",
                    phone,
                    5,
                    5 + phone.len(),
                    "datafog-core/phone",
                )],
                "{text}"
            );
        }
    }

    #[test]
    fn rejects_phone_candidates_breaking_nanp_rule() {
        for text in [
            "Call 0125550100.",       // area code starts with 0
            "Call (112) 555-0100.",   // area code starts with 1
            "Call 212-055-0100.",     // exchange code starts with 0
            "\"start\": 1800005580,", // Unix timestamp
            "\"end\": 1800021600",    // Unix timestamp
        ] {
            assert!(scan(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn accepts_exchange_codes_starting_with_one() {
        // The NANP forbids it, but (555) 123-4567 style data is everywhere and
        // the area-code check still carries the timestamp protection.
        for phone in ["Call (555) 123-4567.", "Call 1-212-155-0100."] {
            assert_eq!(scan(phone).len(), 1, "{phone}");
        }
    }

    #[test]
    fn preserves_permissive_plus_phone_detection() {
        for phone in [
            "+1234567",
            "+1-555-1002",
            "+1-112-555-0100",
            "+1-212-155-0100",
            "+44 20 7946 0958",
            "+999222333444555",
        ] {
            let text = format!("Call {phone}.");
            assert_eq!(
                scan(&text),
                vec![expected_ascii_finding(
                    "PHONE",
                    phone,
                    5,
                    5 + phone.len(),
                    "datafog-core/phone",
                )],
                "{text}"
            );
        }
    }

    #[test]
    fn rejects_plus_phone_candidates_outside_length_or_boundary_rules() {
        for text in [
            "Call +123456.",
            "Call +9992223334445556.",
            "order+44 20 7946 0958",
            "Call +44 20 7946 0958x",
        ] {
            assert!(scan(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn reports_phone_ranges_in_unicode_text() {
        for phone in ["212-555-0100", "1-212-555-0100", "+1-555-1002"] {
            let text = format!("☎👋 {phone}。");
            let findings = scan(&text);
            assert_eq!(
                findings,
                vec![expected_finding(
                    "PHONE",
                    phone,
                    (8, 8 + phone.len()),
                    (3, 3 + phone.len()),
                    "datafog-core/phone",
                )],
                "{text}"
            );
            let finding = &findings[0];
            assert_eq!(
                &text[finding.byte_range.start..finding.byte_range.end],
                phone
            );
            assert_eq!(
                text.chars()
                    .skip(finding.codepoint_range.start)
                    .take(finding.codepoint_range.end - finding.codepoint_range.start)
                    .collect::<String>(),
                phone
            );
            assert_eq!(
                utf16_range(&text, finding.byte_range).unwrap(),
                TextRange {
                    start: 4,
                    end: 4 + phone.len(),
                }
            );
        }
        assert!(scan("☎👋 1800005580。").is_empty());
    }

    #[test]
    fn detects_dashed_ssn() {
        assert_eq!(
            scan("SSN: 123-45-6789"),
            vec![expected_ascii_finding(
                "SSN",
                "123-45-6789",
                5,
                16,
                "datafog-core/ssn",
            )]
        );
    }

    #[test]
    fn detects_undashed_ssn() {
        assert_eq!(scan("123456789")[0].entity_type, "SSN");
    }

    #[test]
    fn rejects_invalid_or_embedded_ssn_candidates() {
        assert!(scan("000-12-3456").is_empty());
        assert!(scan("666-12-3456").is_empty());
        assert!(scan("900-12-3456").is_empty());
        assert!(scan("123-00-4567").is_empty());
        assert!(scan("123-45-0000").is_empty());
        assert!(scan("ref123-45-6789x").is_empty());
    }

    #[test]
    fn detects_formatted_credit_card() {
        assert_eq!(
            scan("Card: 4111-1111-1111-1111"),
            vec![expected_ascii_finding(
                "CREDIT_CARD",
                "4111-1111-1111-1111",
                6,
                25,
                "datafog-core/credit-card",
            )]
        );
    }

    #[test]
    fn detects_supported_card_issuers() {
        assert_eq!(scan("5555 5555 5555 4444")[0].entity_type, "CREDIT_CARD");
        assert_eq!(scan("378282246310005")[0].entity_type, "CREDIT_CARD");
        assert_eq!(scan("6011111111111117")[0].entity_type, "CREDIT_CARD");
    }

    #[test]
    fn detects_credit_card_after_separator_without_leading_digit() {
        for prefix in [".", ",", "no.", "no,"] {
            for digits in ["4222222222222", "4111111111111111", "4111111111111111110"] {
                let text = format!("{prefix}{digits}");
                assert_eq!(
                    scan(&text),
                    vec![expected_ascii_finding(
                        "CREDIT_CARD",
                        digits,
                        prefix.len(),
                        prefix.len() + digits.len(),
                        "datafog-core/credit-card",
                    )],
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn detects_formatted_credit_card_after_digit_and_separator() {
        for prefix in ["3.", "3,"] {
            for card in [
                "4222-2222-22222",
                "4111-1111-1111-1111",
                "4111 1111 1111 1111",
                "4111-1111-1111-1111110",
            ] {
                let text = format!("{prefix}{card}");
                assert_eq!(
                    scan(&text)
                        .into_iter()
                        .filter(|finding| finding.entity_type == "CREDIT_CARD")
                        .collect::<Vec<_>>(),
                    vec![expected_ascii_finding(
                        "CREDIT_CARD",
                        card,
                        prefix.len(),
                        prefix.len() + card.len(),
                        "datafog-core/credit-card",
                    )],
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn rejects_invalid_credit_card_candidates() {
        assert!(scan("4111-1111-1111-1112").is_empty()); // bad Luhn checksum
        assert!(scan("1234-5678-9012-3452").is_empty()); // unsupported prefix
        assert!(scan("x4111-1111-1111-1111y").is_empty()); // embedded
        for fraction in [
            "4222222222222",
            "4111111111111111",
            "4111111111111111110",
            "41111111111111111100",
        ] {
            for separator in [".", ","] {
                let text = format!("3{separator}{fraction}");
                assert!(scan(&text).is_empty(), "{text}"); // decimal fraction
            }
        }
    }

    #[test]
    fn detects_numeric_and_named_dates() {
        assert_eq!(
            scan("Date: 2024-02-29"),
            vec![expected_ascii_finding(
                "DATE",
                "2024-02-29",
                6,
                16,
                "datafog-core/date",
            )]
        );

        assert_eq!(scan("12/27/1988")[0].entity_type, "DATE");
        assert_eq!(scan("Jan 15, 2024")[0].entity_type, "DATE");
    }

    #[test]
    fn rejects_invalid_or_unsupported_dates() {
        assert!(scan("2023-02-29").is_empty());
        assert!(scan("2024-02-30").is_empty());
        assert!(scan("12/27/88").is_empty());
        assert!(scan("27/12/2024").is_empty());
        assert!(scan("version2024-02-29x").is_empty());
    }

    #[test]
    fn detects_five_digit_and_plus_four_zip_codes() {
        assert_eq!(
            scan("ZIP: 94105-1234"),
            vec![expected_ascii_finding(
                "ZIP_CODE",
                "94105-1234",
                5,
                15,
                "datafog-core/zip-code",
            )]
        );

        assert_eq!(scan("94105")[0].entity_type, "ZIP_CODE");
    }

    #[test]
    fn rejects_invalid_or_embedded_zip_codes() {
        assert!(scan("1234").is_empty());
        assert!(scan("123456").is_empty());
        assert!(scan("x94105").is_empty());
        assert!(scan("94105x").is_empty());
        assert!(scan("94105-123").is_empty());
    }

    #[test]
    fn detects_ipv4_and_ipv6_addresses() {
        assert_eq!(
            scan("IPv4: 192.168.1.10"),
            vec![expected_ascii_finding(
                "IP_ADDRESS",
                "192.168.1.10",
                6,
                18,
                "datafog-core/ip-address",
            )]
        );

        assert_eq!(scan("2001:db8::1")[0].entity_type, "IP_ADDRESS");
        assert_eq!(scan("[2001:db8::1]:443")[0].matched_text, "2001:db8::1");
        assert_eq!(scan("192.168.1.10:8080")[0].matched_text, "192.168.1.10");
    }

    #[test]
    fn rejects_invalid_or_embedded_ip_addresses() {
        assert!(scan("256.1.1.1").is_empty());
        assert!(scan("1.2.3.4.5").is_empty());
        assert!(scan("2001:db8::zzzz").is_empty());
        assert!(scan("host192.168.1.10name").is_empty());
    }

    #[test]
    fn redacts_explicit_findings_and_reports_output_ranges() {
        let text = "Contact jane@example.com";
        let findings = scan(text);

        let result = transform(text, &findings, &config(TransformationStrategy::Redact)).unwrap();

        assert_eq!(result.text, "Contact [EMAIL]");
        assert_eq!(result.transformations.len(), 1);
        let transformation = &result.transformations[0];
        assert_transformation_source(transformation, &findings[0]);
        assert_eq!(transformation.strategy, TransformationStrategy::Redact);
        assert_eq!(transformation.replacement, "[EMAIL]");
        assert_eq!(
            transformation.output_byte_range,
            TextRange { start: 8, end: 15 }
        );
        assert_eq!(
            transformation.output_codepoint_range,
            TextRange { start: 8, end: 15 }
        );
    }

    #[test]
    fn parses_pseudonymization_and_requires_a_runtime_provider() {
        let config = parse_transformation_config(&json!({
            "default": {
                "strategy": "pseudonymize",
                "key_ref": "customers/email",
                "key_version": "7"
            }
        }))
        .unwrap();
        let text = "Email jane@example.com";
        let error = transform(text, &scan(text), &config).unwrap_err();

        assert_eq!(error.code(), PrivacyErrorCode::KeyProviderRequired);
        assert_eq!(error.path(), Some("/default/key_ref"));

        for invalid in [
            json!({"default": {"strategy": "pseudonymize"}}),
            json!({"default": {"strategy": "pseudonymize", "key_ref": " "}}),
            json!({
                "default": {
                    "strategy": "pseudonymize",
                    "key_ref": "customers/email",
                    "key_version": ""
                }
            }),
            json!({
                "default": {
                    "strategy": "pseudonymize",
                    "key_ref": "customers/email",
                    "algorithm": "sha512"
                }
            }),
        ] {
            assert!(parse_transformation_config(&invalid).is_err());
        }
    }

    #[test]
    fn pseudonymizes_exact_utf8_with_full_padded_base64_hmac_sha256() {
        let config = parse_transformation_config(&json!({
            "default": {
                "strategy": "pseudonymize",
                "key_ref": "customers/email",
                "key_version": "7"
            }
        }))
        .unwrap();
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "customers/email",
            Some("7"),
            (0_u8..32).collect(),
            "7",
        ));

        let result = block_on(manager.transform(
            "Email jane@example.com",
            &scan("Email jane@example.com"),
            &config,
        ))
        .unwrap();

        assert_eq!(
            result.text,
            "Email lIdYiXR1nTA9XURAF5GmA62F/aknbUP3Q2B31wnZ2hA="
        );
        let record = &result.transformations[0];
        assert_eq!(record.replacement.len(), 44);
        assert_eq!(record.key_ref.as_deref(), Some("customers/email"));
        assert_eq!(record.resolved_key_version.as_deref(), Some("7"));
        assert_eq!(record.entity_type, "EMAIL");
        assert_eq!(record.source_byte_range, TextRange { start: 6, end: 22 });
        assert_eq!(manager.provider().call_count(), 1);
    }

    #[test]
    fn the_key_alone_defines_linkage_scope_across_entity_types() {
        let text = "jane@example.com jane@example.com";
        let mut findings = scan(text);
        findings[1].entity_type = "CUSTOM_IDENTIFIER".to_owned();
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "pseudonymize", "key_ref": "shared"}
        }))
        .unwrap();
        let manager = PrivacyManager::new(TestKeyProvider::default().with_key(
            "shared",
            None,
            vec![42; 32],
            "2026-08-27",
        ));

        let result = block_on(manager.transform(text, &findings, &config)).unwrap();

        assert_eq!(result.transformations.len(), 2);
        assert_eq!(
            result.transformations[0].replacement,
            result.transformations[1].replacement
        );
        assert_eq!(manager.provider().call_count(), 1);
    }

    #[test]
    fn exact_input_and_key_material_changes_produce_different_pseudonyms() {
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "pseudonymize", "key_ref": "key"}
        }))
        .unwrap();
        let lower = "jane@example.com";
        let upper = "Jane@example.com";
        let lower_finding = supplied_ascii_finding(lower, "EMAIL", 0, lower.len(), None, "test");
        let upper_finding = supplied_ascii_finding(upper, "EMAIL", 0, upper.len(), None, "test");
        let manager_a =
            PrivacyManager::new(TestKeyProvider::default().with_key("key", None, vec![1; 32], "1"));
        let manager_b =
            PrivacyManager::new(TestKeyProvider::default().with_key("key", None, vec![2; 32], "2"));

        let lower_a = block_on(manager_a.transform(lower, &[lower_finding], &config)).unwrap();
        let upper_a =
            block_on(manager_a.transform(upper, &[upper_finding.clone()], &config)).unwrap();
        let upper_b = block_on(manager_b.transform(upper, &[upper_finding], &config)).unwrap();

        assert_ne!(
            lower_a.transformations[0].replacement,
            upper_a.transformations[0].replacement
        );
        assert_ne!(
            upper_a.transformations[0].replacement,
            upper_b.transformations[0].replacement
        );
    }

    #[test]
    fn multiple_selected_keys_are_deduplicated_and_resolved_before_application() {
        let text = "jane@example.com jane@example.com (212) 555-0100";
        let findings = scan(text);
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "pseudonymize", "key_ref": "email-key"},
            "overrides": {
                "PHONE": {"strategy": "pseudonymize", "key_ref": "phone-key", "key_version": "9"}
            }
        }))
        .unwrap();
        let manager = PrivacyManager::new(
            TestKeyProvider::default()
                .with_key("email-key", None, vec![3; 32], "4")
                .with_key("phone-key", Some("9"), vec![4; 32], "9"),
        );

        let result = block_on(manager.transform(text, &findings, &config)).unwrap();

        assert_eq!(result.transformations.len(), 3);
        assert_eq!(manager.provider().call_count(), 2);
        assert_eq!(
            result.transformations[0].resolved_key_version.as_deref(),
            Some("4")
        );
        assert_eq!(
            result.transformations[1].resolved_key_version.as_deref(),
            Some("4")
        );
        assert_eq!(
            result.transformations[2].resolved_key_version.as_deref(),
            Some("9")
        );
    }

    #[test]
    fn invalid_or_unavailable_keys_fail_closed_without_provider_retries() {
        let text = "Email jane@example.com";
        let findings = scan(text);
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "pseudonymize", "key_ref": "key"}
        }))
        .unwrap();
        let invalid_manager =
            PrivacyManager::new(TestKeyProvider::default().with_key("key", None, vec![0; 31], "1"));
        let unavailable_manager =
            PrivacyManager::new(TestKeyProvider::failing(KeyProviderErrorKind::Unavailable));

        let invalid = block_on(invalid_manager.transform(text, &findings, &config)).unwrap_err();
        let unavailable =
            block_on(unavailable_manager.transform(text, &findings, &config)).unwrap_err();

        assert_eq!(invalid.code(), PrivacyErrorCode::InvalidKeyMaterial);
        assert_eq!(unavailable.code(), PrivacyErrorCode::KeyProviderUnavailable);
        assert_eq!(unavailable_manager.provider().call_count(), 1);
    }

    #[test]
    fn unused_pseudonymization_keys_are_not_resolved() {
        let text = "Email support@example.com";
        let findings = scan(text);
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "pseudonymize", "key_ref": "key"},
            "allow": {"exact": {"EMAIL": ["support@example.com"]}}
        }))
        .unwrap();
        let manager = PrivacyManager::new(TestKeyProvider::failing(
            KeyProviderErrorKind::ProviderError,
        ));

        let result = block_on(manager.transform(text, &findings, &config)).unwrap();

        assert_eq!(result.text, text);
        assert!(result.transformations.is_empty());
        assert_eq!(manager.provider().call_count(), 0);
    }

    #[test]
    fn resolved_key_debug_output_redacts_material() {
        let key = ResolvedKey::new(vec![7; 32], "1");
        let debug = format!("{key:?}");

        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("7, 7"));
    }

    #[test]
    fn entity_override_replaces_the_default_strategy() {
        let text = "Email jane@example.com or call (212) 555-0100";
        let findings = scan(text);
        let config = TransformationConfig::new(TransformationStrategy::Redact)
            .with_override(
                "PHONE",
                TransformationStrategy::Mask(MaskConfig::new('*', MaskReveal::Last(4)).unwrap()),
            )
            .unwrap();

        let result = transform(text, &findings, &config).unwrap();

        assert_eq!(result.text, "Email [EMAIL] or call **********0100");
        assert_eq!(
            result.transformations[0].strategy,
            TransformationStrategy::Redact
        );
        assert!(matches!(
            result.transformations[1].strategy,
            TransformationStrategy::Mask(_)
        ));
    }

    #[test]
    fn entity_selection_transforms_only_exact_selected_types() {
        let text = "Email jane@example.com or call (212) 555-0100";
        let findings = scan(text);
        let config = TransformationConfig::new(TransformationStrategy::Redact)
            .with_entities(vec!["PHONE".to_owned()])
            .unwrap();

        let result = transform(text, &findings, &config).unwrap();

        assert_eq!(result.text, "Email jane@example.com or call [PHONE]");
        assert_eq!(result.transformations.len(), 1);
        assert_eq!(result.transformations[0].entity_type, "PHONE");
    }

    #[test]
    fn exact_allowlist_is_entity_scoped_and_applied_before_overlap_resolution() {
        let text = "212-555-0100@example.com";
        let email = supplied_ascii_finding(text, "EMAIL", 0, text.len(), Some(0.9), "email");
        let phone = supplied_ascii_finding(text, "PHONE", 0, 12, Some(0.8), "phone");
        let config = TransformationConfig::new(TransformationStrategy::Redact)
            .with_exact_allowlist("EMAIL", vec![text.to_owned(), text.to_owned()])
            .unwrap();

        let result = transform(text, &[email, phone], &config).unwrap();

        assert_eq!(result.text, "[PHONE]@example.com");
        assert_eq!(result.transformations.len(), 1);
        assert_eq!(result.transformations[0].entity_type, "PHONE");
    }

    #[test]
    fn entity_selection_happens_before_overlap_resolution() {
        let text = "Acme Corporation";
        let unselected_outer = supplied_ascii_finding(
            text,
            "ORGANIZATION",
            0,
            text.len(),
            Some(0.9),
            "organization",
        );
        let selected_inner = supplied_ascii_finding(text, "PERSON", 0, 4, Some(0.8), "person");
        let config = TransformationConfig::new(TransformationStrategy::Redact)
            .with_entities(vec!["PERSON".to_owned()])
            .unwrap();

        let result = transform(text, &[unselected_outer, selected_inner], &config).unwrap();

        assert_eq!(result.text, "[PERSON] Corporation");
    }

    #[test]
    fn regex_allowlists_use_full_match_and_explicit_case_sensitivity() {
        let text = "allowed@example.com ADMIN@EXAMPLE.COM";
        let lower = supplied_ascii_finding(text, "EMAIL", 0, 19, None, "test");
        let upper = supplied_ascii_finding(text, "EMAIL", 20, text.len(), None, "test");
        let sensitive = TransformationConfig::new(TransformationStrategy::Redact)
            .with_regex_allowlist("EMAIL", vec![RegexAllowRule::new(r".*@example\.com", true)])
            .unwrap();

        let result = transform(text, &[lower.clone(), upper.clone()], &sensitive).unwrap();
        assert_eq!(result.text, "allowed@example.com [EMAIL]");

        let insensitive = TransformationConfig::new(TransformationStrategy::Redact)
            .with_regex_allowlist(
                "EMAIL",
                vec![
                    RegexAllowRule::new(r".*@example\.com", false),
                    RegexAllowRule::new(r".*@example\.com", false),
                ],
            )
            .unwrap();
        let explicit = transform(text, &[lower, upper], &insensitive).unwrap();
        let convenience =
            scan_and_transform(text, &ScanAndTransformConfig::new(insensitive)).unwrap();
        assert_eq!(explicit.text, text);
        assert_eq!(convenience, explicit);
    }

    #[test]
    fn configuration_errors_expose_stable_machine_readable_fields() {
        let error = TransformationConfig::new(TransformationStrategy::Redact)
            .with_entities(Vec::new())
            .unwrap_err();

        assert_eq!(error.code(), PrivacyErrorCode::InvalidConfiguration);
        assert_eq!(error.reason(), Some(PrivacyErrorReason::EmptyValue));
        assert_eq!(error.path(), Some("/entities"));
        assert_eq!(error.finding_index(), None);
    }

    #[test]
    fn canonical_serialized_envelope_drives_selection_overrides_and_allowlists() {
        let text = "Email support@example.com or call (212) 555-0100";
        let findings = scan(text);
        let config = parse_transformation_config(&json!({
            "default": { "strategy": "redact" },
            "entities": ["EMAIL", "PHONE"],
            "overrides": {
                "PHONE": {
                    "strategy": "mask",
                    "reveal": { "direction": "last", "count": 4 }
                }
            },
            "allow": {
                "exact": { "EMAIL": ["support@example.com"] },
                "regex": {}
            }
        }))
        .unwrap();

        let result = transform(text, &findings, &config).unwrap();
        let convenience = scan_and_transform(text, &ScanAndTransformConfig::new(config)).unwrap();

        assert_eq!(
            result.text,
            "Email support@example.com or call **********0100"
        );
        assert_eq!(result.transformations.len(), 1);
        assert_eq!(result.transformations[0].entity_type, "PHONE");
        assert_eq!(convenience, result);
    }

    #[test]
    fn serialized_configuration_rejects_unknown_fields_and_null() {
        let unknown = parse_transformation_config(&json!({
            "default": { "strategy": "redact" },
            "overides": {}
        }))
        .unwrap_err();
        assert_eq!(unknown.reason(), Some(PrivacyErrorReason::UnknownField));
        assert_eq!(unknown.path(), Some("/overides"));

        let explicit_null = parse_transformation_config(&json!({
            "default": { "strategy": "redact" },
            "allow": null
        }))
        .unwrap_err();
        assert_eq!(
            explicit_null.reason(),
            Some(PrivacyErrorReason::InvalidType)
        );
        assert_eq!(explicit_null.path(), Some("/allow"));
    }

    #[test]
    fn serialized_configuration_distinguishes_empty_structure_from_empty_semantics() {
        let accepted = parse_transformation_config(&json!({
            "default": { "strategy": "redact" },
            "overrides": {},
            "allow": { "exact": {}, "regex": {} }
        }));
        assert!(accepted.is_ok());

        let duplicate_entity = parse_transformation_config(&json!({
            "default": { "strategy": "redact" },
            "entities": ["EMAIL", "EMAIL"]
        }))
        .unwrap_err();
        assert_eq!(
            duplicate_entity.reason(),
            Some(PrivacyErrorReason::DuplicateValue)
        );
        assert_eq!(duplicate_entity.path(), Some("/entities/1"));

        let empty_allowlist = parse_transformation_config(&json!({
            "default": { "strategy": "redact" },
            "allow": { "exact": { "EMAIL": [] } }
        }))
        .unwrap_err();
        assert_eq!(
            empty_allowlist.reason(),
            Some(PrivacyErrorReason::EmptyValue)
        );
        assert_eq!(empty_allowlist.path(), Some("/allow/exact/EMAIL"));
    }

    #[test]
    fn exact_allowlists_compare_unicode_values_without_normalizing_them() {
        let text = "Name José";
        let finding = Finding {
            entity_type: "PERSON".to_owned(),
            matched_text: "José".to_owned(),
            byte_range: TextRange { start: 5, end: 10 },
            codepoint_range: TextRange { start: 5, end: 9 },
            confidence: None,
            detector_name: "test".to_owned(),
            detector_version: None,
        };
        let config = TransformationConfig::new(TransformationStrategy::Redact)
            .with_exact_allowlist("PERSON", vec!["José".to_owned()])
            .unwrap();

        let result = transform(text, &[finding], &config).unwrap();

        assert_eq!(result.text, text);
        assert!(result.transformations.is_empty());
    }

    #[test]
    fn scan_and_transform_uses_the_divided_configuration_envelope() {
        let config = parse_scan_and_transform_config(&json!({
            "scan": { "locale": "en-US" },
            "transform": {
                "default": { "strategy": "redact" },
                "entities": ["EMAIL"]
            }
        }))
        .unwrap();

        assert_eq!(config.scan_config().locale(), Some("en-US"));
        assert_eq!(
            scan_and_transform("Email jane@example.com", &config)
                .unwrap()
                .text,
            "Email [EMAIL]"
        );

        let error = parse_scan_and_transform_config(&json!({
            "transform": { "default": { "strategy": "redact", "extra": true } }
        }))
        .unwrap_err();
        assert_eq!(error.path(), Some("/transform/default/extra"));
    }

    #[test]
    fn valid_configuration_for_unselected_entities_remains_dormant() {
        let config = parse_transformation_config(&json!({
            "default": { "strategy": "redact" },
            "entities": ["EMAIL"],
            "overrides": { "PHONE": { "strategy": "remove" } },
            "allow": {
                "exact": { "PERSON": ["Jane Example"] },
                "regex": {
                    "CUSTOM": [{ "pattern": "value-[0-9]+" }]
                }
            }
        }))
        .unwrap();

        let text = "Email jane@example.com or call (212) 555-0100";
        let result = transform(text, &scan(text), &config).unwrap();

        assert_eq!(result.text, "Email [EMAIL] or call (212) 555-0100");
        assert_eq!(result.transformations.len(), 1);
    }

    #[test]
    fn regex_allowlist_limits_reject_the_complete_configuration() {
        let too_many = (0..=MAX_REGEX_RULES)
            .map(|index| RegexAllowRule::new(format!("value-{index}"), true))
            .collect();
        let error = TransformationConfig::new(TransformationStrategy::Redact)
            .with_regex_allowlist("CUSTOM", too_many)
            .unwrap_err();
        assert_eq!(error.reason(), Some(PrivacyErrorReason::LimitExceeded));
        assert_eq!(error.path(), Some("/allow/regex"));

        let error = TransformationConfig::new(TransformationStrategy::Redact)
            .with_regex_allowlist(
                "CUSTOM",
                vec![RegexAllowRule::new(
                    "x".repeat(MAX_REGEX_PATTERN_BYTES + 1),
                    true,
                )],
            )
            .unwrap_err();
        assert_eq!(error.reason(), Some(PrivacyErrorReason::LimitExceeded));

        let error = TransformationConfig::new(TransformationStrategy::Redact)
            .with_regex_allowlist("CUSTOM", vec![RegexAllowRule::new("(", true)])
            .unwrap_err();
        assert_eq!(error.reason(), Some(PrivacyErrorReason::InvalidRegex));

        let aggregate = (0..11)
            .map(|index| RegexAllowRule::new(format!("{}-{index}", "x".repeat(950)), true))
            .collect();
        let error = TransformationConfig::new(TransformationStrategy::Redact)
            .with_regex_allowlist("CUSTOM", aggregate)
            .unwrap_err();
        assert_eq!(error.reason(), Some(PrivacyErrorReason::LimitExceeded));
        assert_eq!(error.path(), Some("/allow/regex"));

        let error = TransformationConfig::new(TransformationStrategy::Redact)
            .with_regex_allowlist("CUSTOM", vec![RegexAllowRule::new(r"\w{1000}", true)])
            .unwrap_err();
        assert_eq!(error.reason(), Some(PrivacyErrorReason::LimitExceeded));
    }

    #[test]
    fn fully_masks_every_codepoint_including_punctuation() {
        let text = "Email jane@example.com";
        let findings = scan(text);
        let strategy = TransformationStrategy::Mask(MaskConfig::default());

        let result = transform(text, &findings, &config(strategy.clone())).unwrap();

        assert_eq!(result.text, "Email ****************");
        assert_eq!(result.transformations[0].strategy, strategy);
        assert_eq!(result.transformations[0].replacement, "****************");
    }

    #[test]
    fn partial_masking_reveals_the_requested_edge() {
        let text = "Email jane@example.com";
        let findings = scan(text);

        let reveal_first =
            TransformationStrategy::Mask(MaskConfig::new('*', MaskReveal::First(4)).unwrap());
        let reveal_last =
            TransformationStrategy::Mask(MaskConfig::new('*', MaskReveal::Last(4)).unwrap());

        assert_eq!(
            transform(text, &findings, &config(reveal_first))
                .unwrap()
                .text,
            "Email jane************"
        );
        assert_eq!(
            transform(text, &findings, &config(reveal_last))
                .unwrap()
                .text,
            "Email ************.com"
        );
    }

    #[test]
    fn reveal_counts_handle_zero_and_the_finding_length() {
        let text = "Email jane@example.com";
        let findings = scan(text);
        let reveal_none =
            TransformationStrategy::Mask(MaskConfig::new('*', MaskReveal::First(0)).unwrap());
        let reveal_all = TransformationStrategy::Mask(
            MaskConfig::new('*', MaskReveal::Last(usize::MAX)).unwrap(),
        );

        assert_eq!(
            transform(text, &findings, &config(reveal_none))
                .unwrap()
                .text,
            "Email ****************"
        );
        assert_eq!(
            transform(text, &findings, &config(reveal_all))
                .unwrap()
                .text,
            "Email *ane@example.com"
        );
    }

    #[test]
    fn masking_rejects_whitespace_and_control_characters() {
        for character in [' ', '\n', '\0'] {
            assert_eq!(
                MaskConfig::new(character, MaskReveal::None),
                Err(MaskConfigError::InvalidCharacter)
            );
        }
        assert!(MaskConfig::new('•', MaskReveal::None).is_ok());
    }

    #[test]
    fn multibyte_mask_character_reports_exact_output_ranges() {
        let text = "A é👋 Z";
        let finding = Finding {
            entity_type: "CUSTOM".to_owned(),
            matched_text: "é👋".to_owned(),
            byte_range: TextRange { start: 2, end: 8 },
            codepoint_range: TextRange { start: 2, end: 4 },
            confidence: None,
            detector_name: "test".to_owned(),
            detector_version: None,
        };
        let strategy =
            TransformationStrategy::Mask(MaskConfig::new('•', MaskReveal::None).unwrap());

        let result = transform(text, &[finding], &config(strategy)).unwrap();

        assert_eq!(result.text, "A •• Z");
        assert_eq!(
            result.transformations[0].output_byte_range,
            TextRange { start: 2, end: 8 }
        );
        assert_eq!(
            result.transformations[0].output_codepoint_range,
            TextRange { start: 2, end: 4 }
        );
    }

    #[test]
    fn removal_deletes_only_the_finding_and_records_the_deletion_point() {
        let text = "Email jane@example.com today";
        let findings = scan(text);

        let result = transform(text, &findings, &config(TransformationStrategy::Remove)).unwrap();

        assert_eq!(result.text, "Email  today");
        assert_eq!(result.transformations[0].replacement, "");
        assert_eq!(
            result.transformations[0].output_byte_range,
            TextRange { start: 6, end: 6 }
        );
        assert_eq!(
            result.transformations[0].output_codepoint_range,
            TextRange { start: 6, end: 6 }
        );
    }

    #[test]
    fn rejects_a_finding_whose_matched_text_differs_from_the_source() {
        let text = "Contact jane@example.com";
        let mut findings = scan(text);
        findings[0].matched_text = "other@example.com".to_owned();

        assert_eq!(
            transform(text, &findings, &config(TransformationStrategy::Redact)),
            Err(PrivacyError::invalid_finding(
                0,
                FindingValidationError::MatchedTextMismatch,
            ))
        );
    }

    #[test]
    fn rejects_malformed_ranges_and_confidence() {
        let text = "👋 jane@example.com";
        let original = scan(text).remove(0);

        let cases = [
            (
                Finding {
                    byte_range: TextRange { start: 5, end: 5 },
                    ..original.clone()
                },
                FindingValidationError::EmptyOrReversedByteRange,
            ),
            (
                Finding {
                    byte_range: TextRange { start: 5, end: 99 },
                    ..original.clone()
                },
                FindingValidationError::ByteRangeOutOfBounds,
            ),
            (
                Finding {
                    byte_range: TextRange { start: 1, end: 21 },
                    ..original.clone()
                },
                FindingValidationError::InvalidUtf8Boundary,
            ),
            (
                Finding {
                    codepoint_range: TextRange { start: 2, end: 2 },
                    ..original.clone()
                },
                FindingValidationError::EmptyOrReversedCodepointRange,
            ),
            (
                Finding {
                    codepoint_range: TextRange { start: 2, end: 99 },
                    ..original.clone()
                },
                FindingValidationError::CodepointRangeOutOfBounds,
            ),
            (
                Finding {
                    codepoint_range: TextRange { start: 1, end: 17 },
                    ..original.clone()
                },
                FindingValidationError::InconsistentRanges,
            ),
            (
                Finding {
                    confidence: Some(f32::NAN),
                    ..original.clone()
                },
                FindingValidationError::InvalidConfidence,
            ),
            (
                Finding {
                    confidence: Some(-0.1),
                    ..original.clone()
                },
                FindingValidationError::InvalidConfidence,
            ),
            (
                Finding {
                    confidence: Some(1.1),
                    ..original.clone()
                },
                FindingValidationError::InvalidConfidence,
            ),
        ];

        for (finding, expected_kind) in cases {
            assert_eq!(
                transform(text, &[finding], &config(TransformationStrategy::Redact)),
                Err(PrivacyError::invalid_finding(0, expected_kind))
            );
        }
    }

    #[test]
    fn collapses_duplicate_findings_and_retains_higher_confidence() {
        let text = "Email jane@example.com";
        let mut lower_confidence = scan(text).remove(0);
        lower_confidence.confidence = Some(0.7);
        lower_confidence.detector_name = "z-detector".to_owned();
        let mut higher_confidence = lower_confidence.clone();
        higher_confidence.confidence = Some(0.9);
        higher_confidence.detector_name = "a-detector".to_owned();

        let result = transform(
            text,
            &[lower_confidence, higher_confidence.clone()],
            &config(TransformationStrategy::Redact),
        )
        .unwrap();

        assert_eq!(result.text, "Email [EMAIL]");
        assert_eq!(result.transformations.len(), 1);
        assert_transformation_source(&result.transformations[0], &higher_confidence);
    }

    #[test]
    fn containing_overlap_wins_even_when_the_inner_finding_has_higher_confidence() {
        let text = "Acme Corporation announced";
        let outer = supplied_ascii_finding(
            text,
            "ORGANIZATION",
            0,
            16,
            Some(0.6),
            "organization-detector",
        );
        let inner = supplied_ascii_finding(text, "PERSON", 0, 4, Some(0.99), "person-detector");

        let result = transform(
            text,
            &[inner, outer.clone()],
            &config(TransformationStrategy::Redact),
        )
        .unwrap();

        assert_eq!(result.text, "[ORGANIZATION] announced");
        assert_eq!(result.transformations.len(), 1);
        assert_transformation_source(&result.transformations[0], &outer);
    }

    #[test]
    fn scan_and_transform_redacts_unicode_input_with_exact_output_ranges() {
        let text = "👋 jane@example.com and jane@example.com";

        let config = ScanAndTransformConfig::new(config(TransformationStrategy::Redact));
        let result = scan_and_transform(text, &config).unwrap();

        assert_eq!(result.text, "👋 [EMAIL] and [EMAIL]");
        assert_eq!(result.transformations.len(), 2);
        assert_eq!(
            result.transformations[0].output_byte_range,
            TextRange { start: 5, end: 12 }
        );
        assert_eq!(
            result.transformations[0].output_codepoint_range,
            TextRange { start: 2, end: 9 }
        );
        assert_eq!(
            &result.text[result.transformations[1].output_byte_range.start
                ..result.transformations[1].output_byte_range.end],
            "[EMAIL]"
        );
        assert_eq!(result.transformations[0].replacement, "[EMAIL]");
        assert_eq!(result.transformations[1].replacement, "[EMAIL]");
    }

    #[test]
    fn equal_length_overlaps_use_confidence_when_both_findings_provide_it() {
        let text = "123456789";
        let lower = supplied_ascii_finding(text, "ALPHA", 0, 9, Some(0.7), "a");
        let higher = supplied_ascii_finding(text, "ZETA", 0, 9, Some(0.9), "z");

        let result = transform(
            text,
            &[lower, higher.clone()],
            &config(TransformationStrategy::Redact),
        )
        .unwrap();

        assert_eq!(result.text, "[ZETA]");
        assert_transformation_source(&result.transformations[0], &higher);
    }

    #[test]
    fn missing_confidence_does_not_rank_as_zero() {
        let text = "123456789";
        let unscored = supplied_ascii_finding(text, "ALPHA", 0, 9, None, "z");
        let scored = supplied_ascii_finding(text, "ZETA", 0, 9, Some(0.99), "a");

        let result = transform(
            text,
            &[scored, unscored.clone()],
            &config(TransformationStrategy::Redact),
        )
        .unwrap();

        assert_eq!(result.text, "[ALPHA]");
        assert_transformation_source(&result.transformations[0], &unscored);
    }

    #[test]
    fn equal_partial_overlaps_require_review_instead_of_exposing_the_suffix() {
        let text = "abcdef";
        let earlier = supplied_ascii_finding(text, "ZETA", 0, 4, None, "z");
        let later = supplied_ascii_finding(text, "ALPHA", 2, 6, None, "a");

        let failure = transform(
            text,
            &[later, earlier.clone()],
            &config(TransformationStrategy::Redact),
        )
        .unwrap_err();
        assert_eq!(failure.code(), PrivacyErrorCode::ReviewConflict);
        assert_eq!(failure.finding_index(), Some(0));
    }

    #[test]
    fn every_transform_selector_rejects_lost_coverage_before_provider_work() {
        let text = "abcdef";
        let first = supplied_ascii_finding(text, "ALPHA", 0, 4, None, "first");
        let second = supplied_ascii_finding(text, "ZETA", 2, 6, None, "second");
        let findings = [first, second];
        let redaction = config(TransformationStrategy::Redact);
        let context = PrivacyContext::new("synthetic").unwrap();
        for failure in [
            transform(text, &findings, &redaction).unwrap_err(),
            crate::required_key_selectors(text, &findings, &redaction).unwrap_err(),
            crate::transform_with_resolved_keys(text, &findings, &redaction, vec![]).unwrap_err(),
            crate::required_tokenization_items(text, &findings, &redaction, Some(&context))
                .unwrap_err(),
            crate::transform_with_provider_results(
                text,
                &findings,
                &redaction,
                Some(&context),
                vec![],
                vec![],
            )
            .unwrap_err(),
        ] {
            assert_eq!(failure.code(), PrivacyErrorCode::ReviewConflict);
            assert_eq!(failure.finding_index(), Some(1));
            assert_eq!(failure.path(), Some("/findings/1"));
            assert!(!failure.to_string().contains(text));
        }
        let tokens = TestTokenProvider::default();
        let manager =
            PrivacyManager::new(TestKeyProvider::default()).with_token_provider(tokens.clone());
        let pseudonymize = parse_transformation_config(
            &json!({"default":{"strategy":"pseudonymize","key_ref":"unqueried"}}),
        )
        .unwrap();
        assert_eq!(
            block_on(manager.transform(text, &findings, &pseudonymize))
                .unwrap_err()
                .code(),
            PrivacyErrorCode::ReviewConflict
        );
        let tokenize = parse_transformation_config(
            &json!({"default":{"strategy":"tokenize","token_ref":"unqueried"}}),
        )
        .unwrap();
        assert_eq!(
            block_on(manager.transform_with_context(text, &findings, &tokenize, Some(&context)))
                .unwrap_err()
                .code(),
            PrivacyErrorCode::ReviewConflict
        );
        assert_eq!(manager.provider.call_count(), 0);
        assert!(tokens.tokenize_calls.lock().unwrap().is_empty());
        let data = json!({"a":"xy", "z":text});
        let located = vec![
            crate::structured::StructuredFinding {
                path: "/a".to_owned(),
                finding: supplied_ascii_finding("xy", "ALPHA", 0, 2, None, "first"),
            },
            crate::structured::StructuredFinding {
                path: "/z".to_owned(),
                finding: findings[0].clone(),
            },
            crate::structured::StructuredFinding {
                path: "/z".to_owned(),
                finding: findings[1].clone(),
            },
        ];
        let failure =
            block_on(manager.transform_structured(&data, &located, &pseudonymize, Some(&context)))
                .unwrap_err();
        assert_eq!(failure.code(), PrivacyErrorCode::ReviewConflict);
        assert_eq!(failure.finding_index(), Some(2));
        assert_eq!(failure.path(), Some("/findings/2/finding"));
        assert_eq!(manager.provider.call_count(), 0);
        assert!(tokens.tokenize_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn empty_findings_leave_text_unchanged() {
        let result = transform("plain text", &[], &config(TransformationStrategy::Redact)).unwrap();

        assert_eq!(result.text, "plain text");
        assert!(result.transformations.is_empty());
    }

    #[test]
    fn tokenization_round_trips_unicode_with_fresh_tokens_and_exact_ranges() {
        let text = "👋 jane@example.com 中e\u{301} jane@example.com 🎉";
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "tokenize", "token_ref": "customers/default"}
        }))
        .unwrap();
        let context = PrivacyContext::new("tenant/α").unwrap();
        let provider = TestTokenProvider::default();
        let manager = PrivacyManager::<NoKeyProvider, _>::token_provider_only(provider.clone());

        let transformed =
            block_on(manager.transform_with_context(text, &scan(text), &config, Some(&context)))
                .unwrap();

        assert_eq!(transformed.transformations.len(), 2);
        assert_ne!(
            transformed.transformations[0].replacement,
            transformed.transformations[1].replacement,
        );
        assert!(transformed.transformations.iter().all(|record| {
            record.strategy
                == TransformationStrategy::Tokenize(
                    super::TokenizeConfig::new("customers/default").unwrap(),
                )
                && record.token_ref.as_deref() == Some("customers/default")
                && record.resolved_token_version.as_deref() == Some("active-7")
                && record.key_ref.is_none()
        }));
        assert_eq!(
            provider.tokenize_calls.lock().unwrap().as_slice(),
            &[("tenant/α".to_owned(), 2)]
        );

        let restored = block_on(manager.restore(&transformed.text, &context)).unwrap();
        assert_eq!(restored.text, text);
        assert_eq!(restored.restorations.len(), 2);
        for record in &restored.restorations {
            assert!(
                transformed.text[record.source_byte_range.start..record.source_byte_range.end]
                    .starts_with("DFTOKENv1(")
            );
            assert_eq!(
                &restored.text[record.output_byte_range.start..record.output_byte_range.end],
                "jane@example.com",
            );
            assert_eq!(
                record.source_codepoint_range,
                TextRange {
                    start: transformed.text[..record.source_byte_range.start]
                        .chars()
                        .count(),
                    end: transformed.text[..record.source_byte_range.end]
                        .chars()
                        .count(),
                },
            );
            assert_eq!(
                record.output_codepoint_range,
                TextRange {
                    start: restored.text[..record.output_byte_range.start]
                        .chars()
                        .count(),
                    end: restored.text[..record.output_byte_range.end]
                        .chars()
                        .count(),
                },
            );
            assert_eq!(record.token_ref, "customers/default");
            assert_eq!(record.resolved_token_version, "active-7");
        }
    }

    #[test]
    fn restoration_is_atomic_and_scope_bound() {
        let text = "jane@example.com";
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "tokenize", "token_ref": "customers/default"}
        }))
        .unwrap();
        let context = PrivacyContext::new("tenant-a").unwrap();
        let manager =
            PrivacyManager::<NoKeyProvider, _>::token_provider_only(TestTokenProvider::default());
        let transformed =
            block_on(manager.transform_with_context(text, &scan(text), &config, Some(&context)))
                .unwrap();

        let error =
            block_on(manager.restore(&transformed.text, &PrivacyContext::new("tenant-b").unwrap()))
                .unwrap_err();
        assert_eq!(error.code(), PrivacyErrorCode::TokenAccessDenied);

        let mut tampered = transformed.text.clone();
        let payload_start = tampered.rfind('.').unwrap() + 1;
        let replacement = if &tampered[payload_start..payload_start + 1] == "A" {
            "B"
        } else {
            "A"
        };
        tampered.replace_range(payload_start..payload_start + 1, replacement);
        let error = block_on(manager.restore(&tampered, &context)).unwrap_err();
        assert!(matches!(
            error.code(),
            PrivacyErrorCode::TokenNotFound | PrivacyErrorCode::InvalidToken
        ));
    }

    #[test]
    fn restore_rejects_malformed_versions_and_incomplete_provider_results() {
        let context = PrivacyContext::new("tenant").unwrap();
        assert_eq!(
            required_restore_items("DFTOKENv1(999):abc", &context)
                .unwrap_err()
                .code(),
            PrivacyErrorCode::InvalidToken
        );
        assert_eq!(
            required_restore_items("DFTOKENv1(008):YQ.Yg.Yw", &context)
                .unwrap_err()
                .code(),
            PrivacyErrorCode::InvalidToken
        );
        assert_eq!(
            required_restore_items("DFTOKENv2(3):abc", &context)
                .unwrap_err()
                .code(),
            PrivacyErrorCode::UnsupportedTokenVersion
        );
        let token = super::encode_token("profile", "1", b"payload");
        let error = restore_with_results(&token, &context, Vec::new()).unwrap_err();
        assert_eq!(error.code(), PrivacyErrorCode::InvalidTokenMaterial);
        let ordinary = restore_with_results("ordinary text", &context, Vec::new()).unwrap();
        assert_eq!(ordinary.text, "ordinary text");
        assert!(ordinary.restorations.is_empty());
    }

    #[test]
    fn token_provider_responses_require_complete_unique_ids_but_allow_reordering() {
        let text = "jane@example.com jane@example.com";
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "tokenize", "token_ref": "profile"}
        }))
        .unwrap();
        let findings = scan(text);
        let context = PrivacyContext::new("tenant").unwrap();

        for invalid in [
            Vec::new(),
            vec![TokenizeResult::new("unexpected", vec![1], "1")],
            vec![
                TokenizeResult::new("0", vec![1], "1"),
                TokenizeResult::new("0", vec![2], "1"),
            ],
        ] {
            let error = super::transform_with_provider_results(
                text,
                &findings,
                &config,
                Some(&context),
                Vec::new(),
                invalid,
            )
            .unwrap_err();
            assert_eq!(error.code(), PrivacyErrorCode::InvalidTokenMaterial);
        }

        let result = super::transform_with_provider_results(
            text,
            &findings,
            &config,
            Some(&context),
            Vec::new(),
            vec![
                TokenizeResult::new("1", vec![2], "1"),
                TokenizeResult::new("0", vec![1], "1"),
            ],
        )
        .unwrap();
        assert_eq!(result.transformations.len(), 2);
    }

    #[test]
    fn token_provider_failures_have_sanitized_stable_categories() {
        for (kind, expected) in [
            (
                TokenProviderErrorKind::NotFound,
                PrivacyErrorCode::TokenNotFound,
            ),
            (
                TokenProviderErrorKind::Expired,
                PrivacyErrorCode::TokenExpired,
            ),
            (
                TokenProviderErrorKind::AccessDenied,
                PrivacyErrorCode::TokenAccessDenied,
            ),
            (
                TokenProviderErrorKind::Unavailable,
                PrivacyErrorCode::TokenProviderUnavailable,
            ),
            (
                TokenProviderErrorKind::ProviderError,
                PrivacyErrorCode::TokenProviderError,
            ),
        ] {
            let error =
                super::PrivacyError::from_token_provider_error(TokenProviderError::new(kind));
            assert_eq!(error.code(), expected);
            assert!(error.path().is_none());
        }
    }

    #[test]
    fn mixed_requests_resolve_keys_before_creating_tokens() {
        let text = "jane@example.com 2125550100";
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "tokenize", "token_ref": "profile"},
            "overrides": {
                "EMAIL": {"strategy": "pseudonymize", "key_ref": "email-key"}
            }
        }))
        .unwrap();
        let order = Arc::new(Mutex::new(Vec::new()));
        let key_provider = TestKeyProvider::default()
            .with_key("email-key", None, vec![7; 32], "1")
            .with_order(Arc::clone(&order));
        let token_provider = TestTokenProvider::default().with_order(Arc::clone(&order));
        let manager = PrivacyManager::new(key_provider).with_token_provider(token_provider);
        let result = block_on(manager.transform_with_context(
            text,
            &scan(text),
            &config,
            Some(&PrivacyContext::new("tenant").unwrap()),
        ))
        .unwrap();

        assert_eq!(order.lock().unwrap().as_slice(), &["key", "token"]);
        assert_eq!(result.transformations.len(), 2);
    }

    #[test]
    fn token_requests_and_results_redact_sensitive_debug_values() {
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "tokenize", "token_ref": "profile"}
        }))
        .unwrap();
        let context = PrivacyContext::new("secret-scope").unwrap();
        let items = super::required_tokenization_items(
            "jane@example.com",
            &scan("jane@example.com"),
            &config,
            Some(&context),
        )
        .unwrap();
        assert!(!format!("{context:?}").contains("secret-scope"));
        assert!(!format!("{:?}", items[0]).contains("jane@example.com"));
        assert!(
            !format!("{:?}", TokenizeResult::new("0", b"secret".to_vec(), "1")).contains("secret")
        );
    }

    #[test]
    fn token_configuration_is_strict_and_dormant_when_unselected() {
        for invalid in [
            json!({"default": {"strategy": "tokenize"}}),
            json!({"default": {"strategy": "tokenize", "token_ref": " "}}),
            json!({"default": {"strategy": "tokenize", "token_ref": "profile", "ttl": 30}}),
        ] {
            assert!(parse_transformation_config(&invalid).is_err());
        }
        let config = parse_transformation_config(&json!({
            "default": {"strategy": "redact"},
            "overrides": {"PHONE": {"strategy": "tokenize", "token_ref": "profile"}}
        }))
        .unwrap();
        let result = transform("jane@example.com", &scan("jane@example.com"), &config).unwrap();
        assert_eq!(result.text, "[EMAIL]");
    }

    #[test]
    fn optional_manager_capabilities_fail_only_when_selected() {
        let context = PrivacyContext::new("tenant").unwrap();
        let manager = PrivacyManager::new(NoKeyProvider);
        let ordinary = block_on(manager.restore("ordinary text", &context)).unwrap();
        assert_eq!(ordinary.text, "ordinary text");

        let config = parse_transformation_config(&json!({
            "default": {"strategy": "tokenize", "token_ref": "profile"}
        }))
        .unwrap();
        let error = block_on(manager.transform_with_context(
            "jane@example.com",
            &scan("jane@example.com"),
            &config,
            Some(&context),
        ))
        .unwrap_err();
        assert_eq!(error.code(), PrivacyErrorCode::TokenProviderRequired);

        let token = super::encode_token("profile", "1", b"payload");
        let error = block_on(manager.restore(&token, &context)).unwrap_err();
        assert_eq!(error.code(), PrivacyErrorCode::TokenProviderRequired);
    }

    #[test]
    fn tokenization_rejects_nested_tokens_and_restoration_is_not_recursive() {
        let context = PrivacyContext::new("tenant").unwrap();
        let inner = super::encode_token("profile", "1", b"inner");
        let finding = supplied_ascii_finding(&inner, "CUSTOM", 0, inner.len(), None, "custom");
        let config = TransformationConfig::new(TransformationStrategy::Tokenize(
            super::TokenizeConfig::new("profile").unwrap(),
        ));
        let error = super::required_tokenization_items(&inner, &[finding], &config, Some(&context))
            .unwrap_err();
        assert_eq!(error.code(), PrivacyErrorCode::InvalidToken);

        let outer = super::encode_token("profile", "1", b"outer");
        let restored = restore_with_results(
            &outer,
            &context,
            vec![RestoredValue::new("0", inner.clone())],
        )
        .unwrap();
        assert_eq!(restored.text, inner);
        assert_eq!(restored.restorations.len(), 1);
    }

    // Smaller error types reach callers as `PrivacyError`, whose code maps to
    // the catalog.
    #[test]
    fn smaller_error_types_report_their_catalog_codes() {
        use crate::errors::Code;

        let settings = |strategy: serde_json::Value| {
            let config = json!({"default": strategy});
            parse_transformation_config(&config)
                .unwrap_err()
                .code()
                .code()
        };
        assert_eq!(
            settings(json!({"strategy": "mask", "character": " "})),
            Code::ScanInvalidSettings
        );
        assert_eq!(
            settings(json!({"strategy": "pseudonymize", "key_ref": " "})),
            Code::ScanInvalidSettings
        );
        assert_eq!(
            settings(json!({
                "strategy": "pseudonymize",
                "key_ref": "customers/email",
                "key_version": " "
            })),
            Code::ScanInvalidSettings
        );

        for kind in [
            FindingValidationError::EmptyOrReversedByteRange,
            FindingValidationError::ByteRangeOutOfBounds,
            FindingValidationError::InvalidUtf8Boundary,
            FindingValidationError::EmptyOrReversedCodepointRange,
            FindingValidationError::CodepointRangeOutOfBounds,
            FindingValidationError::InconsistentRanges,
            FindingValidationError::MatchedTextMismatch,
            FindingValidationError::InvalidEntityType,
            FindingValidationError::InvalidConfidence,
        ] {
            let error = PrivacyError::invalid_finding(0, kind);
            assert_eq!(
                error.code().code(),
                Code::InternalInvalidRequest,
                "{kind:?}"
            );
        }

        for kind in [
            KeyProviderErrorKind::NotFound,
            KeyProviderErrorKind::AccessDenied,
            KeyProviderErrorKind::Unavailable,
            KeyProviderErrorKind::ProviderError,
        ] {
            let error = PrivacyError::from_provider_error("/key", KeyProviderError::new(kind));
            assert_eq!(error.code().code(), Code::KeyUnavailable, "{kind:?}");
        }

        for (kind, expected) in [
            (TokenProviderErrorKind::NotFound, Code::PlaceholderUnknown),
            (TokenProviderErrorKind::Expired, Code::TokenExpired),
            (TokenProviderErrorKind::AccessDenied, Code::TokenUnavailable),
            (TokenProviderErrorKind::Unavailable, Code::TokenUnavailable),
            (
                TokenProviderErrorKind::ProviderError,
                Code::TokenUnavailable,
            ),
        ] {
            let error = PrivacyError::from_token_provider_error(TokenProviderError::new(kind));
            assert_eq!(error.code().code(), expected, "{kind:?}");
        }
    }
}
