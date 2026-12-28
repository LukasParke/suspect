//! Optional constructor surface and runtime for the shared bound environment plan.
use crate::credential_env::CredentialEnvPlan;

pub(super) fn runtime(plan: &CredentialEnvPlan) -> String {
    let mut source = include_str!("credential_env.py").to_owned();
    source.push_str("\n_BINDINGS: tuple[tuple[str, str], ...] = (\n");
    for binding in plan.bindings() {
        source.push_str(&format!(
            "    ({}, {}),\n",
            super::native_examples::quote(binding.name()),
            super::native_examples::quote(binding.variable()),
        ));
    }
    source.push_str(")\n");
    source
}

// Private module aliases isolate policy helpers from source-allocated model,
// operation and group names; no public factory name is added to the allocator.
const IMPORTS: &str = "from collections.abc import Mapping as _Mapping\nimport httpx as _httpx\nfrom ._types import Credential as _Credential\n";
const ENVIRONMENT: &str = "from . import _credential_env as _credential_env\n";
const USER_AGENT: &str = "from ._runtime import _AUTO as _AUTO_USER_AGENT\n";

/// Imports of [`constructor`].
pub(super) fn imports(environment: bool, parameters: bool) -> String {
    let mut code = String::from(IMPORTS);
    if environment {
        code.push_str(ENVIRONMENT);
    }
    code.push_str(USER_AGENT);
    if parameters {
        code.push_str("from ._client_parameters import ClientParameters\n");
    }
    code
}

/// The client's own constructor, where it takes more than the runtime's: it reads
/// credentials from the environment, or it holds client parameters.
pub(super) fn constructor(asynchronous: bool, environment: bool, parameters: bool) -> String {
    let (auth_type, auth) = if environment {
        (
            "_Mapping[str, _Credential] | None | _credential_env._OmittedAuth = _credential_env._OMITTED_AUTH",
            "_credential_env._credentials(auth)",
        )
    } else {
        ("_Mapping[str, _Credential] | None = None", "auth")
    };
    let (option, assignment) = if parameters {
        (
            " parameters: ClientParameters | None = None,\n                ",
            "        self._parameters = parameters\n",
        )
    } else {
        ("", "")
    };
    let transport = if asynchronous {
        "AsyncBaseTransport"
    } else {
        "BaseTransport"
    };
    format!(
        "\n    def __init__(self, *, auth: {auth_type},{option} server_url: str | None = None,\n                 server: int | str = 0, server_variables: _Mapping[str, str] | None = None,\n                 document_url: str | None = None, auth_alternative: int | None = None,\n                 transport: _httpx.{transport} | None = None, max_response_bytes: int | None = None,\n                 max_capture_bytes: int = 4096, timeout: float | None = 30,\n                 user_agent: str | None = _AUTO_USER_AGENT, application_id: str | None = None,\n                 allow_insecure_http: bool = False, max_retries: int | None = None) -> None:\n        super().__init__(auth={auth}, server_url=server_url, server=server,\n                         server_variables=server_variables, document_url=document_url, auth_alternative=auth_alternative,\n                         transport=transport, max_response_bytes=max_response_bytes, max_capture_bytes=max_capture_bytes, timeout=timeout,\n                         user_agent=user_agent, application_id=application_id, allow_insecure_http=allow_insecure_http, max_retries=max_retries)\n{assignment}"
    )
}
