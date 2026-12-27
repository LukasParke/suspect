# A generated package states shared data once and nothing about its origin machine

Generated packages carry the protocol plan: the client reads part of it at run time, and evidence files hold all of it for tools. Written out per operation, a contract with 361 operations that share a dozen parameters gave packages of up to 650 MB, and several of them could not be compiled or loaded. Three rules now hold for every backend:

- Large JSON uses the **shared form** `{"key":"$","shared":[…],"value":…}`, where `{"$":n}` stands for entry `n` of `shared`. Entries only refer to earlier entries, so one pass restores the document, and `key` is a name that the document itself never uses. Data that a client loads always has this form. Evidence files have it above 256 KiB; smaller ones stay indented so that people can read them. `suspect_codegen::shared_json::read` accepts both.
- Run-time data leaves out what a running client has no use for: examples, descriptions, summaries, diagnostics and how a reference was resolved. Those stay in the evidence files and in the documentation.
- Source documents that are local files get a portable name, relative to the folder that holds them all. The same contract gives the same bytes in any folder, and a published package doesn't show the folders of whoever generated it.

A client also checks its shipped validation program once per process, not once per call, and parses the description of an operation when it is first used.

## Considered Options

- Compress the files: rejected. It hides the size from Git and package registries, but the client still parses all of it, and nobody can search or diff it.
- Drop the evidence files: rejected. Compatibility reports, the documentation build and the native checks read them.
- JSON Pointer references (`$ref`) for the shared parts: rejected. The documents describe OpenAPI contracts and contain `$ref` as data, and a pointer is longer than most of the parts it would replace.
- A limit on the number of operations, as the Kotlin backend had: rejected. Real contracts are larger, and the limit guarded against the size of the data, not against anything about operations.

## Consequences

Anything outside this repository that parsed `http-manifest.json`, `source-bindings.json` or a similar file of a large package has to restore the shared form first. `tests/large_packages.rs` fails when one more operation costs a package more than a fixed number of bytes.
