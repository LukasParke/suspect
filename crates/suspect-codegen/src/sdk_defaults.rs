//! Versioned SDK behavior defaults: application-selected generation policy that
//! never reads an environment variable, a file, or a remote resource. Like
//! `credential_env`, omitted configuration resolves to documented golden
//! defaults and every accepted value participates in the generation fingerprint.
//!
//! Configuration is normative policy, not an inference result: pagination
//! aliases and per-operation overrides extend or replace built-in detection,
//! `env_prefix` selects the automatic API-key environment convention, and the
//! `oauth` section names the client credentials, supplemental endpoints, and
//! storage/refresh policy for used OAuth 2.0 / OpenID Connect schemes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize, de};

pub use crate::http_contract::HttpDiagnostic;
use crate::http_protocol::SourceLocation;
use suspect_ir::contract::{Contract, SourceId};

/// Closed version of the SDK defaults policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SdkDefaultsVersion {
    /// `"v1"`, the only admitted version.
    #[serde(rename = "v1")]
    V1,
}

/// Golden SDK defaults. Absent fields mean "use the documented default", and
/// explicit values are never silently combined with different implicit ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SdkDefaults {
    /// Closed policy version; unknown versions are deserialization errors.
    pub version: SdkDefaultsVersion,
    /// Stable service identity for the automatic API-key environment variable
    /// (`<ENV_PREFIX>_API_KEY`). Explicit `credential_env` mappings remain the
    /// precise override and take precedence when both are configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_prefix: Option<String>,
    /// Automatic pagination detection and per-operation overrides.
    #[serde(default)]
    pub pagination: PaginationDefaults,
    /// OAuth 2.0 / OpenID Connect lifecycle policy; omitted resolves to the
    /// documented default. Serialization skips the default so existing
    /// fingerprints and captures stay byte-identical.
    #[serde(default, skip_serializing_if = "OAuthDefaults::is_default")]
    pub oauth: OAuthDefaults,
    /// Automatic repetition of failed calls; omitted resolves to the
    /// documented default, which serialization skips like the OAuth section.
    #[serde(default, skip_serializing_if = "RetryDefaults::is_default")]
    pub retries: RetryDefaults,
    /// Header parameters that are set once on the client instead of with every
    /// call: option name in `snake_case` to header name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub client_parameters: BTreeMap<String, String>,
}

impl Default for SdkDefaults {
    fn default() -> Self {
        Self {
            version: SdkDefaultsVersion::V1,
            env_prefix: None,
            pagination: PaginationDefaults::default(),
            oauth: OAuthDefaults::default(),
            retries: RetryDefaults::default(),
            client_parameters: BTreeMap::new(),
        }
    }
}

impl SdkDefaults {
    /// The documented v1 golden defaults; same as [`Default::default`].
    #[must_use]
    pub fn v1() -> Self {
        Self::default()
    }

    /// Typed client-default metadata for compatibility capture. Provenance
    /// stays out of interface equality, mirroring
    /// `CredentialEnvPlan::semantic_descriptor`.
    #[must_use]
    pub fn semantic_descriptor(&self) -> SdkDefaultsDescriptor {
        SdkDefaultsDescriptor {
            version: self.version,
            env_prefix: self.env_prefix.clone(),
            pagination: self.pagination.clone(),
            oauth: self.oauth.clone(),
            retries: self.retries.clone(),
            client_parameters: self.client_parameters.clone(),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if let Some(prefix) = &self.env_prefix {
            let bytes = prefix.as_bytes();
            let valid = !bytes.is_empty()
                && bytes.len() <= 64
                && bytes
                    .first()
                    .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
                && bytes
                    .iter()
                    .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
            if !valid {
                return Err(
                    "sdk_defaults.env_prefix needs a portable 1..=64 byte environment prefix of ASCII letters, digits and underscores starting with a letter or underscore"
                        .into(),
                );
            }
            if prefix.len() + "_API_KEY".len() > 128 {
                return Err(
                    "sdk_defaults.env_prefix must leave room for the composed variable name".into(),
                );
            }
        }
        self.pagination.validate()?;
        self.oauth.validate()?;
        self.retries.validate()?;
        validate_client_parameters(&self.client_parameters)
    }
}

impl<'de> Deserialize<'de> for SdkDefaults {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            version: SdkDefaultsVersion,
            #[serde(default)]
            env_prefix: Option<String>,
            #[serde(default)]
            pagination: PaginationDefaults,
            #[serde(default)]
            oauth: OAuthDefaults,
            #[serde(default)]
            retries: RetryDefaults,
            #[serde(default)]
            client_parameters: BTreeMap<String, String>,
        }
        let raw = Raw::deserialize(deserializer)?;
        let defaults = Self {
            version: raw.version,
            env_prefix: raw.env_prefix,
            pagination: raw.pagination,
            oauth: raw.oauth,
            retries: raw.retries,
            client_parameters: raw.client_parameters,
        };
        defaults.validate().map_err(de::Error::custom)?;
        Ok(defaults)
    }
}

/// How often a generated client repeats a failed call by itself. It only
/// repeats operations that are safe to send twice: those with an idempotent
/// method (RFC 9110, section 9.2.2), adjusted by `operations`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetryDefaults {
    /// Repetitions after the first attempt, 0..=10. A client can set its own.
    #[serde(default = "RetryDefaults::default_max")]
    pub max: u8,
    /// Whether an operation is safe to send twice, by `operationId`, where its
    /// method says something else.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub operations: BTreeMap<String, bool>,
}

impl Default for RetryDefaults {
    fn default() -> Self {
        Self {
            max: Self::default_max(),
            operations: BTreeMap::new(),
        }
    }
}

impl RetryDefaults {
    const fn default_max() -> u8 {
        2
    }

    /// Whether the section equals the documented default.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn validate(&self) -> Result<(), String> {
        if self.max > 10 {
            return Err("sdk_defaults.retries.max must be 0..=10".into());
        }
        self.operations
            .keys()
            .try_for_each(|name| validate_operation_name(name))
    }
}

/// Automatic detection is the default; `off` disables inference while explicit
/// per-operation configuration remains available through `operations`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaginationMode {
    /// Detect pagination from parameters and success schemas.
    #[default]
    Auto,
    /// No inference; only explicit per-operation mappings paginate.
    Off,
}

/// Built-in pagination pattern kinds. `last-item-cursor` is a refinement of
/// `cursor` selected during detection, not a separate configuration value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaginationPattern {
    /// `limit-offset`: a page size and an item offset.
    LimitOffset,
    /// `cursor`: an opaque continuation token from the previous page.
    Cursor,
    /// `page-number`: a page index plus a page size.
    PageNumber,
    /// `next-link`: a followable next-page URL; manual mapping only, and v1
    /// walkers do not follow it.
    NextLink,
}

/// Request roles addressable by aliases and per-operation overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaginationRequestRole {
    /// Page size parameter.
    Limit,
    /// Item offset parameter.
    Offset,
    /// Continuation token parameter.
    Cursor,
    /// Page index parameter.
    Page,
}

/// Response roles addressable by per-operation overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaginationResponseRole {
    /// The page's item collection.
    Items,
    /// Total item count.
    Total,
    /// Continuation token for the next page.
    NextCursor,
    /// Offset of the next page.
    NextOffset,
    /// Whether another page exists.
    HasMore,
    /// Total page count.
    TotalPages,
}

/// The role each alias list extends. Values are normalized request-key synonyms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaginationAliasRole {
    /// Synonyms for the page size parameter.
    Limit,
    /// Synonyms for the item offset parameter.
    Offset,
    /// Synonyms for the continuation token parameter.
    Cursor,
    /// Synonyms for the page index parameter.
    Page,
}

/// Declared continuation advance policy for a fully manual mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaginationAdvance {
    /// `items-returned`: the offset advances by the previous page's item count.
    ItemsReturned,
    /// `next-offset`: the offset is read from the `next-offset` response pointer.
    NextOffset,
}

/// Declared termination policy for a fully manual mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaginationStop {
    /// `missing-or-null-cursor`: stop when the continuation pointer reads
    /// absent, `null` or the empty string.
    MissingOrNullCursor,
}

/// Per-operation pagination configuration. `false` disables pagination for the
/// operation; the expanded object replaces detection with an exact mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum PaginationOperation {
    /// `false`: the operation stays a single-page call.
    Disabled,
    /// An exact mapping replacing detection.
    Mapping(PaginationMapping),
}

/// Exact pagination mapping for one operation. Request strings name actual
/// request parameters; response values are JSON Pointers (RFC 6901) relative to
/// the decoded response body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaginationMapping {
    /// The pagination pattern this mapping implements.
    pub pattern: PaginationPattern,
    /// Role to actual request parameter name; one name per role.
    #[serde(default)]
    pub request: BTreeMap<PaginationRequestRole, String>,
    /// Role to JSON Pointer into the decoded success body; one pointer per role.
    #[serde(default)]
    pub response: BTreeMap<PaginationResponseRole, String>,
    /// First offset or page number used when the caller leaves the control unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_offset: Option<u32>,
    /// Continuation advance; `None` uses the pattern's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advance: Option<PaginationAdvance>,
    /// Termination policy; `None` uses the pattern's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<PaginationStop>,
}

impl PaginationMapping {
    /// Roles each pattern requires before a mapping is admitted.
    #[must_use]
    pub fn required_request_roles(pattern: PaginationPattern) -> &'static [PaginationRequestRole] {
        match pattern {
            PaginationPattern::LimitOffset => {
                &[PaginationRequestRole::Limit, PaginationRequestRole::Offset]
            }
            PaginationPattern::Cursor => &[PaginationRequestRole::Cursor],
            PaginationPattern::PageNumber => &[PaginationRequestRole::Page],
            PaginationPattern::NextLink => &[],
        }
    }

    /// Response roles each pattern requires before a mapping is admitted.
    #[must_use]
    pub fn required_response_roles(
        pattern: PaginationPattern,
    ) -> &'static [PaginationResponseRole] {
        match pattern {
            PaginationPattern::LimitOffset | PaginationPattern::PageNumber => {
                &[PaginationResponseRole::Items]
            }
            PaginationPattern::Cursor => &[
                PaginationResponseRole::Items,
                PaginationResponseRole::NextCursor,
            ],
            PaginationPattern::NextLink => &[PaginationResponseRole::Items],
        }
    }
}

impl<'de> Deserialize<'de> for PaginationOperation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Disabled(bool),
            Mapping(PaginationMapping),
        }
        match Raw::deserialize(deserializer)? {
            Raw::Disabled(false) => Ok(Self::Disabled),
            Raw::Disabled(true) => Err(de::Error::custom(
                "pagination operation `true` is not a mapping; omit the entry or provide an object",
            )),
            Raw::Mapping(mapping) => Ok(Self::Mapping(mapping)),
        }
    }
}

/// Global pagination defaults. Shorthand JSON (`"auto"`, `"off"`) normalizes to
/// the expanded representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PaginationDefaults {
    /// Whether automatic detection runs.
    pub mode: PaginationMode,
    /// Restrict automatic detection to this subset; `None` uses the built-in
    /// default set (limit-offset, cursor, page-number, next-link).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patterns: Option<BTreeSet<PaginationPattern>>,
    /// Extra request-key synonyms per role, extending the built-in vocabulary.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub aliases: BTreeMap<PaginationAliasRole, BTreeSet<String>>,
    /// Exact per-operation mappings or explicit disables, keyed by operation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub operations: BTreeMap<String, PaginationOperation>,
    /// Proposed SDK fallback page size, subject to source bounds. It never
    /// asserts a server default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<u32>,
}

impl Default for PaginationDefaults {
    fn default() -> Self {
        Self {
            mode: PaginationMode::Auto,
            patterns: None,
            aliases: BTreeMap::new(),
            operations: BTreeMap::new(),
            page_size: None,
        }
    }
}

impl<'de> Deserialize<'de> for PaginationDefaults {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Expanded {
            #[serde(default)]
            mode: PaginationMode,
            #[serde(default)]
            patterns: Option<BTreeSet<PaginationPattern>>,
            #[serde(default)]
            aliases: BTreeMap<PaginationAliasRole, BTreeSet<String>>,
            #[serde(default)]
            operations: BTreeMap<String, PaginationOperation>,
            #[serde(default)]
            page_size: Option<u32>,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Shorthand(PaginationMode),
            Expanded(Expanded),
        }
        Ok(match Raw::deserialize(deserializer)? {
            Raw::Shorthand(mode) => Self {
                mode,
                ..Self::default()
            },
            Raw::Expanded(expanded) => Self {
                mode: expanded.mode,
                patterns: expanded.patterns,
                aliases: expanded.aliases,
                operations: expanded.operations,
                page_size: expanded.page_size,
            },
        })
    }
}

impl PaginationDefaults {
    /// Automatic detection with the built-in vocabulary; the `"auto"` shorthand.
    #[must_use]
    pub fn auto() -> Self {
        Self::default()
    }

    /// Detection disabled; the `"off"` shorthand.
    #[must_use]
    pub fn off() -> Self {
        Self {
            mode: PaginationMode::Off,
            ..Self::default()
        }
    }

    fn validate(&self) -> Result<(), String> {
        if let Some(size) = self.page_size
            && (size == 0 || size > 10_000)
        {
            return Err("sdk_defaults.pagination.page_size must be 1..=10_000".into());
        }
        let mut claimed = BTreeMap::<String, PaginationAliasRole>::new();
        for (role, names) in &self.aliases {
            if names.is_empty() {
                return Err(
                    "sdk_defaults.pagination.aliases must not contain empty synonym lists".into(),
                );
            }
            for name in names {
                validate_request_key(name).map_err(|message| {
                    format!("sdk_defaults.pagination.aliases[{role:?}]: {message}")
                })?;
                if let Some(previous) = claimed.insert(name.clone(), *role) {
                    return Err(format!(
                        "sdk_defaults.pagination.aliases: {name:?} is claimed by both {previous:?} and {role:?}"
                    ));
                }
            }
        }
        for (name, operation) in &self.operations {
            validate_operation_name(name)?;
            match operation {
                PaginationOperation::Disabled => {}
                PaginationOperation::Mapping(mapping) => {
                    mapping.validate().map_err(|message| {
                        format!("sdk_defaults.pagination.operations[{name:?}]: {message}")
                    })?;
                }
            }
        }
        Ok(())
    }
}

impl PaginationMapping {
    fn validate(&self) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for (role, name) in &self.request {
            validate_request_key(name).map_err(|message| format!("request.{role:?}: {message}"))?;
            if !seen.insert(name.clone()) {
                return Err(format!("request maps {name:?} to two roles"));
            }
        }
        for role in Self::required_request_roles(self.pattern) {
            if !self.request.contains_key(role) {
                return Err(format!(
                    "pattern {:?} requires request role {role:?}",
                    self.pattern
                ));
            }
        }
        let mut pointers = BTreeSet::new();
        for (role, pointer) in &self.response {
            validate_json_pointer(pointer)
                .map_err(|message| format!("response.{role:?}: {message}"))?;
            if !pointers.insert(pointer.clone()) {
                return Err(format!("response maps {pointer:?} to two roles"));
            }
        }
        for role in Self::required_response_roles(self.pattern) {
            if !self.response.contains_key(role) {
                return Err(format!(
                    "pattern {:?} requires response role {role:?}",
                    self.pattern
                ));
            }
        }
        Ok(())
    }
}

/// OAuth lifecycle policy mode. `off` disables OAuth lifecycle planning while
/// the protocol plan keeps describing the declarations themselves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OAuthMode {
    /// Plan the lifecycle for every used OAuth 2.0 / OpenID Connect scheme.
    #[default]
    Auto,
    /// No lifecycle planning.
    Off,
}

/// Where compiled OAuth credentials live at runtime. v1 admits only the
/// in-process memory store; the enum is closed so future stores are explicit
/// configuration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OAuthStorage {
    /// Tokens are held in process memory only.
    #[default]
    Memory,
}

/// When the generated SDK refreshes OAuth tokens. v1 admits only the on-demand
/// refresh gate; future policies are explicit configuration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OAuthRefresh {
    /// Refresh when a request finds the token within the refresh skew of expiry.
    #[default]
    OnDemand,
}

/// Per-scheme OAuth configuration, keyed by source Security Scheme name.
/// Every field is optional: absent fields narrow what the compiled plan
/// provides, they never invent endpoints.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OAuthSchemeConfig {
    /// Portable environment variable name holding the client ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id_env: Option<String>,
    /// Portable environment variable name holding the client secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret_env: Option<String>,
    /// Refresh-before-expiry clock skew in seconds (0..=3600, default 30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_skew_seconds: Option<u32>,
    /// RFC 7009 revocation endpoint, an absolute http(s) URL. Configuration-
    /// supplied only; OpenAPI flow objects do not declare one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revocation_endpoint: Option<String>,
    /// RFC 7662 introspection endpoint, an absolute http(s) URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub introspection_endpoint: Option<String>,
    /// RFC 8414 metadata URL for an OAuth2 scheme that declares no
    /// `oauth2MetadataUrl`; an absolute http(s) URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discovery_url: Option<String>,
}

/// The SDK defaults OAuth lifecycle section. Shorthand JSON (`"auto"`,
/// `"off"`) normalizes to the expanded representation. Absent scheme entries
/// leave declared-scheme-only planning in place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OAuthDefaults {
    /// Whether lifecycle planning runs.
    pub mode: OAuthMode,
    /// Runtime token store.
    pub storage: OAuthStorage,
    /// Token refresh policy.
    pub refresh: OAuthRefresh,
    /// Per-scheme configuration keyed by source Security Scheme name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub schemes: BTreeMap<String, OAuthSchemeConfig>,
}

impl Default for OAuthDefaults {
    fn default() -> Self {
        Self {
            mode: OAuthMode::Auto,
            storage: OAuthStorage::Memory,
            refresh: OAuthRefresh::OnDemand,
            schemes: BTreeMap::new(),
        }
    }
}

impl OAuthDefaults {
    /// Lifecycle planning with no per-scheme configuration; the `"auto"` shorthand.
    #[must_use]
    pub fn auto() -> Self {
        Self::default()
    }

    /// Lifecycle planning disabled; the `"off"` shorthand.
    #[must_use]
    pub fn off() -> Self {
        Self {
            mode: OAuthMode::Off,
            ..Self::default()
        }
    }

    /// Whether the section equals the documented default, so serialization and
    /// descriptor captures may omit it without changing any value.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    fn validate(&self) -> Result<(), String> {
        for (name, config) in &self.schemes {
            if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
                return Err(
                    "sdk_defaults.oauth.schemes names must be 1..=256 bytes without control characters"
                        .into(),
                );
            }
            if let Some(variable) = &config.client_id_env {
                crate::credential_env::validate_variable_name(variable).map_err(|message| {
                    format!("sdk_defaults.oauth.schemes[{name:?}].client_id_env {message}")
                })?;
            }
            if let Some(variable) = &config.client_secret_env {
                crate::credential_env::validate_variable_name(variable).map_err(|message| {
                    format!("sdk_defaults.oauth.schemes[{name:?}].client_secret_env {message}")
                })?;
            }
            if let Some(skew) = config.refresh_skew_seconds
                && skew > 3600
            {
                return Err(format!(
                    "sdk_defaults.oauth.schemes[{name:?}].refresh_skew_seconds must be 0..=3600"
                ));
            }
            for (field, endpoint) in [
                ("revocation_endpoint", &config.revocation_endpoint),
                ("introspection_endpoint", &config.introspection_endpoint),
                ("discovery_url", &config.discovery_url),
            ] {
                if let Some(endpoint) = endpoint {
                    validate_oauth_endpoint(endpoint).map_err(|message| {
                        format!("sdk_defaults.oauth.schemes[{name:?}].{field} {message}")
                    })?;
                }
            }
        }
        Ok(())
    }
}

impl<'de> Deserialize<'de> for OAuthDefaults {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Expanded {
            #[serde(default)]
            mode: OAuthMode,
            #[serde(default)]
            storage: OAuthStorage,
            #[serde(default)]
            refresh: OAuthRefresh,
            #[serde(default)]
            schemes: BTreeMap<String, OAuthSchemeConfig>,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Shorthand(OAuthMode),
            Expanded(Expanded),
        }
        Ok(match Raw::deserialize(deserializer)? {
            Raw::Shorthand(mode) => Self {
                mode,
                ..Self::default()
            },
            Raw::Expanded(expanded) => Self {
                mode: expanded.mode,
                storage: expanded.storage,
                refresh: expanded.refresh,
                schemes: expanded.schemes,
            },
        })
    }
}

/// Basic absolute-URL admission for configured OAuth endpoints: an http(s)
/// scheme with a non-empty host, and plain HTTP only for loopback targets.
fn validate_oauth_endpoint(endpoint: &str) -> Result<(), String> {
    let url =
        url::Url::parse(endpoint).map_err(|_| "must be an absolute http(s) URL".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("must be an absolute http(s) URL".into());
    }
    let Some(host) = url.host_str() else {
        return Err("must name a URL host".into());
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let loopback =
        host.eq_ignore_ascii_case("localhost") || host == "::1" || host.starts_with("127.");
    if url.scheme() == "http" && !loopback {
        return Err("plain http is admitted only for loopback endpoints; use https".into());
    }
    Ok(())
}

/// Validate one actual request-key spelling (query parameter or body field).
pub(crate) fn validate_request_key(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return Err("request keys must be 1..=256 bytes without control characters".into());
    }
    Ok(())
}

/// Words that mean something else in one of the generated languages. One list for
/// all of them keeps an option's name the same everywhere.
#[rustfmt::skip]
const RESERVED_OPTIONS: &[&str] = &[
    "abstract", "and", "any", "as", "assert", "async", "await", "base", "begin", "bool", "boolean",
    "break", "build", "builder", "byte", "case", "cast", "catch", "char", "checked", "class",
    "clone", "const", "continue", "copy", "crate", "debugger", "declare", "def", "default",
    "defer", "deinit", "del", "delegate", "delete", "display", "do", "double", "dup", "dyn",
    "dynamic", "each", "elif", "else", "elsif", "end", "ensure", "enum", "equality_contract",
    "equals", "eval", "event", "except", "exec", "explicit", "export", "extends", "extension",
    "extern", "external", "factory", "fallthrough", "false", "final", "finalize", "finally",
    "fixed", "float", "fn", "for", "foreach", "freeze", "friend", "from", "func", "function",
    "get", "get_type", "global", "go", "goto", "guard", "hash", "hash_code", "id", "if", "impl",
    "implements", "implicit", "import", "in", "include", "init", "inline", "inout", "inspect",
    "instanceof", "int", "interface", "internal", "is", "lambda", "late", "let", "library", "lock",
    "long", "loop", "map", "match", "members", "method", "mixin", "mod", "module", "move", "mut",
    "mutable", "namespace", "native", "new", "nil", "none", "nonlocal", "not", "notify", "null",
    "object", "of", "on", "open", "operator", "or", "out", "override", "package", "parameters",
    "params", "part", "pass", "permits", "print", "print_members", "private", "protected",
    "protocol", "public", "raise", "range", "readonly", "record", "redo", "ref", "register",
    "repeat", "require", "required", "rescue", "restricted", "rethrow", "retry", "return",
    "sealed", "select", "self", "send", "set", "short", "signed", "sizeof", "static", "strictfp",
    "string", "struct", "subscript", "super", "switch", "synchronized", "tap", "template", "test",
    "then", "this", "throw", "throws", "to_h", "to_s", "to_string", "trait", "transient", "true",
    "try", "type", "typedef", "typeof", "undef", "union", "unless", "unowned", "unsafe",
    "unsigned", "until", "use", "using", "val", "value", "values", "var", "virtual", "void",
    "volatile", "wait", "weak", "when", "where", "while", "with", "xor", "yield",
];

fn validate_client_parameters(parameters: &BTreeMap<String, String>) -> Result<(), String> {
    let (mut headers, mut options) = (BTreeSet::new(), BTreeSet::new());
    for (option, header) in parameters {
        let words_valid = option.split('_').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        });
        if option.len() > 64
            || !words_valid
            || !option.starts_with(|first: char| first.is_ascii_lowercase())
        {
            return Err(format!(
                "sdk_defaults.client_parameters names an option {option:?}; options are snake_case words of ASCII letters and digits, 64 bytes at most"
            ));
        }
        if header.is_empty()
            || !header
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
        {
            return Err(format!(
                "sdk_defaults.client_parameters.{option} needs a header name"
            ));
        }
        if RESERVED_OPTIONS.contains(&option.as_str()) {
            return Err(format!(
                "sdk_defaults.client_parameters cannot name an option {option:?}, which is reserved in one of the generated languages"
            ));
        }
        // Every language writes the words its own way, some without a separator.
        if !options.insert(option.replace('_', "")) {
            return Err(format!(
                "sdk_defaults.client_parameters.{option} is too similar to another option"
            ));
        }
        if !headers.insert(header.to_ascii_lowercase()) {
            return Err(format!(
                "sdk_defaults.client_parameters names the header {header} twice"
            ));
        }
    }
    Ok(())
}

fn validate_operation_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return Err("operation selectors must be 1..=256 bytes without control characters".into());
    }
    Ok(())
}

/// RFC 6901 JSON Pointer: empty selects the whole document; otherwise
/// `/`-prefixed with `~0`/`~1` escapes.
pub(crate) fn validate_json_pointer(pointer: &str) -> Result<(), String> {
    if pointer.is_empty() {
        return Ok(());
    }
    if !pointer.starts_with('/') {
        return Err("response pointers must be empty or start with '/'".into());
    }
    if pointer.len() > 512 {
        return Err("response pointers must be at most 512 bytes".into());
    }
    for part in pointer[1..].split('/') {
        if part.contains('\u{0}') || part.contains('\u{7f}') {
            return Err("response pointer segments must not contain control characters".into());
        }
    }
    Ok(())
}

/// Typed client-default metadata for compatibility capture. Provenance stays
/// out of interface equality, mirroring `CredentialEnvDescriptor`. The OAuth
/// section is omitted from the encoding when it equals the default, so
/// snapshots recorded before it existed still deserialize unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SdkDefaultsDescriptor {
    /// See [`SdkDefaults::version`].
    pub version: SdkDefaultsVersion,
    /// See [`SdkDefaults::env_prefix`].
    pub env_prefix: Option<String>,
    /// See [`SdkDefaults::pagination`].
    pub pagination: PaginationDefaults,
    /// See [`SdkDefaults::oauth`].
    #[serde(default, skip_serializing_if = "OAuthDefaults::is_default")]
    pub oauth: OAuthDefaults,
    /// See [`SdkDefaults::retries`].
    #[serde(default, skip_serializing_if = "RetryDefaults::is_default")]
    pub retries: RetryDefaults,
    /// See [`SdkDefaults::client_parameters`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub client_parameters: BTreeMap<String, String>,
}

pub(crate) fn diagnostic(
    contract: &Contract,
    location: Option<&SourceLocation>,
    code: &'static str,
    message: impl Into<String>,
) -> HttpDiagnostic {
    let source = location.map_or_else(
        || SourceId::new(contract.entry().clone(), Default::default()),
        |location| location.source().clone(),
    );
    let at = location.map_or_else(
        || contract.source_span(&source).unwrap_or(0..0),
        SourceLocation::span,
    );
    HttpDiagnostic {
        source,
        at,
        code,
        message: message.into(),
    }
}

/// Re-validate a policy that reached this module through a non-serde path
/// (programmatic construction) before any planner consumes it.
///
/// # Errors
/// Invalid prefixes, page sizes, aliases, per-operation mappings, or OAuth
/// scheme configuration, described with the offending configuration path.
pub fn admit(
    contract: &Contract,
    defaults: &SdkDefaults,
    provenance: Option<&SourceLocation>,
) -> Result<(), HttpDiagnostic> {
    defaults
        .validate()
        .map_err(|message| diagnostic(contract, provenance, "sdk-defaults-config", message))
}
