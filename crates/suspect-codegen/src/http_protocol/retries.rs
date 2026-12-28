//! Which operations a generated client may send again after a failure.
//!
//! The answer comes from the HTTP method (RFC 9110, section 9.2.2), or from
//! `sdk_defaults.retries.operations` where an API departs from it. Without
//! `sdk_defaults` a client still offers retries, but does none by itself.
use super::model::{Method, OperationPlan, ProtocolPlan};
use crate::http_contract::HttpDiagnostic;
use crate::sdk_defaults::{RetryDefaults, SdkDefaults, diagnostic};
use serde_json::{Value, json};
use suspect_ir::contract::Contract;

/// The retry policy of one generated client.
#[derive(Debug, Clone, Default)]
pub struct RetryPlan {
    policy: Option<RetryDefaults>,
}

impl RetryPlan {
    /// Default repetitions after the first attempt, or `None` for an operation
    /// that must not be sent twice.
    #[must_use]
    pub fn of(&self, operation: &OperationPlan) -> Option<u8> {
        let stated = self.policy.as_ref().and_then(|policy| {
            policy
                .operations
                .get(operation.operation_id()?.value().as_str())
                .copied()
        });
        stated
            .unwrap_or_else(|| idempotent(operation.method()))
            .then(|| self.max())
    }

    /// Default repetitions of an operation that is safe to send twice.
    #[must_use]
    pub fn max(&self) -> u8 {
        self.policy.as_ref().map_or(0, |policy| policy.max)
    }

    /// What a client needs from one operation while it runs, with its retries.
    pub(crate) fn operation_data(&self, operation: &OperationPlan) -> Value {
        let mut data = operation.runtime_data();
        data["retries"] = json!(self.of(operation));
        data
    }

    /// [`Self::operation_data`] of every operation, as one program.
    pub(crate) fn program(&self, protocol: &ProtocolPlan) -> Value {
        let mut data = protocol.runtime_data();
        data["operations"] = protocol
            .operations()
            .iter()
            .map(|operation| self.operation_data(operation))
            .collect();
        data
    }

    /// The guide's paragraphs about retries, the same for every language.
    /// `option` is the client setting as its users write it.
    #[must_use]
    pub fn guide(&self, option: &str) -> String {
        let max = self.max();
        let mut text = String::from(
            "A failed call is sent again when that is safe and likely to help: the connection failed, or the server answered with 408, 429, 500, 502, 503 or 504. Safe calls are those that do the same when they arrive twice: `GET`, `HEAD`, `OPTIONS`, `TRACE`, `PUT`, `DELETE` and `QUERY`, but not `POST` and `PATCH`.",
        );
        let named = |safe: bool| {
            let names: Vec<_> = self
                .policy
                .iter()
                .flat_map(|policy| &policy.operations)
                .filter(|(_, value)| **value == safe)
                .map(|(name, _)| format!("`{name}`"))
                .collect();
            names.join(", ")
        };
        let (safe, unsafe_) = (named(true), named(false));
        if !safe.is_empty() {
            text.push_str(&format!(" In this API these are safe too: {safe}."));
        }
        if !unsafe_.is_empty() {
            text.push_str(&format!(
                " In this API these are never repeated: {unsafe_}."
            ));
        }
        text.push_str(&match max {
            0 => format!("\n\nThis SDK doesn't repeat calls unless you set `{option}`, up to 10."),
            1 => format!("\n\nA call is repeated once. Set `{option}` to change that, up to 10; 0 turns it off."),
            _ => format!("\n\nA call is repeated up to {max} times. Set `{option}` to change that, up to 10; 0 turns it off."),
        });
        text.push_str(" The wait before each repetition grows from half a second to 8 seconds and is partly random. When the server sends `Retry-After`, that decides. If it asks for more than a minute, the call ends with the server's answer. A call that timed out, or whose response had started to arrive, isn't repeated.");
        text
    }
}

/// `QUERY` is idempotent by its own specification. A custom method says nothing.
fn idempotent(method: &Method) -> bool {
    match method {
        Method::Get
        | Method::Head
        | Method::Options
        | Method::Trace
        | Method::Put
        | Method::Delete
        | Method::Query => true,
        Method::Post | Method::Patch | Method::Custom(_) => false,
    }
}

/// Compile the retry policy.
///
/// # Errors
/// An `operations` entry that names no operation of the description. A silent
/// misspelling would repeat a call that must be sent once.
pub fn plan(
    contract: &Contract,
    defaults: Option<&SdkDefaults>,
) -> Result<RetryPlan, Vec<HttpDiagnostic>> {
    let Some(defaults) = defaults else {
        return Ok(RetryPlan::default());
    };
    let errors: Vec<_> = defaults
        .retries
        .operations
        .keys()
        .filter(|name| {
            !contract
                .operations()
                .any(|operation| operation.operation_id() == Some(name.as_str()))
        })
        .map(|name| {
            diagnostic(
                contract,
                None,
                "sdk-retries-operation-unknown",
                format!("sdk_defaults.retries.operations names {name:?}, which is not an operationId in this API"),
            )
        })
        .collect();
    if errors.is_empty() {
        Ok(RetryPlan {
            policy: Some(defaults.retries.clone()),
        })
    } else {
        Err(errors)
    }
}
