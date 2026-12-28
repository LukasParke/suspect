# Headers about the caller belong to the client

Some contracts repeat a dozen headers that describe the calling app on every operation, and an SDK that copies them into every input makes each call carry the same boilerplate. The headers that `sdk_defaults.client_parameters` names leave the inputs in the shared planner and become one typed option of the client, so all twelve languages agree on which call sends what. They are configured and never guessed, because nothing in OpenAPI says that a parameter means the same thing everywhere.

## Considered Options

- Keep them as optional inputs that override the client's value (what Speakeasy calls globals): a required header would have to become optional in every signature, so the type would no longer say what the contract says.
- Detect headers that most operations share: the generated interface would change when an operation is added.
- An untyped map of default headers on the client: it loses the names, descriptions and required checks of the contract.
