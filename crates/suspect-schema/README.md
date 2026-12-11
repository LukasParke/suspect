# suspect-schema

JSON Schema 2020-12 compiler and validator with OpenAPI 3.0/3.1/3.2 dialect
support, exposing two boundaries:

- **`Compiler` / `Schema`**: source-bound validation directly over
  `suspect-low::NodeRef` with lazy memoized `$ref`, `$id` resource indexing,
  `$dynamicRef` dynamic-scope binding, optional `format` assertion, and
  OpenAPI 3.0 normalization.
- **`OwnedCompiler` / `OwnedOutcome`**: immutable, versioned validation
  programs (`v1` core, `v2` scoped applicators, `v3` resources and dynamic
  references) powering generated SDK codecs across all twelve backends
  ([owned validation design](../../docs/design/owned-validation.md)).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain. Most users want the `suspect` binary rather
than this crate; see the repository README for install instructions.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
