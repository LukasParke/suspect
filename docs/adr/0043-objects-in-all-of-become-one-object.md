# An `allOf` that describes one object becomes that object before generation

OpenAPI documents extend a schema with `allOf: [{$ref: Base}, {properties: …}]`. Most backends can't express an intersection as a type, so they gave such values as raw JSON, and in the Plex API that was the payload of nearly every response. The contract that generation and compatibility reports read now has the merged object in place of the `allOf`, and `Contract::origin` leads back to the declaration.

A merge happens only when the result accepts exactly the same values. Two declarations of one property become one schema when their keywords combine exactly, and an `allOf` of just those two otherwise. A closed object, `oneOf`, conditions, an identity such as `$anchor`, a reference into the `allOf` or a type that isn't stated leave the whole `allOf` as it was declared, and the backend then reports or represents it as before ([ADR 0010](0010-refuse-what-cannot-be-represented.md)).

## Considered Options

- Teach each of the twelve backends to merge: rejected. Each would have its own idea of what merges, and the types would differ between languages.
- Inheritance, where the `allOf` names a base: rejected. `allOf` says which values are accepted, not how types relate. Two bases, or a property that is narrowed, have no equal in most languages.
- Merge everything and let the last declaration win, as other generators do: rejected. The type would accept values that the contract refuses.

## Consequences

A value of the extended type is not a value of the base type in the generated code. A property that declares a type of its own stays shared between the two; one that doesn't is repeated.
