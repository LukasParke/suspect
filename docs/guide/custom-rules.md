# Custom rules: Spectral rulesets and TypeScript plugins

When built-in rules do not cover an organization-specific API convention,
`suspect` supports two extension mechanisms:

1. **Spectral-compatible rulesets** (YAML/JSON): declarative JSONPath rules
   compiled natively in Rust with zero external runtime.
2. **TypeScript custom rules** (`@suspect/rules-sdk` on Bun): full procedural
   checks, document walkers, cross-file workspace reads, and autofix intents
   ([ADR 0005](../adr/0005-custom-rules-in-a-bun-sidecar.md),
   [TS rule runtime design](../design/ts-rule-runtime.md)).

Both surface findings with exact source spans in `suspect check`, `suspect lint`,
SARIF/JUnit CI reports, and `suspect lsp`.

## Spectral-compatible rulesets

Point `lint.ruleset` in `.suspect.yaml`, `SUSPECT_LINT_RULESET`, or `--ruleset`
at a YAML or JSON ruleset document:

```yaml
# rules/org.yaml
extends:
  - spectral:oas
  - spectral:security

rules:
  org-operation-id-camel:
    description: operationId must be camelCase
    severity: error
    formats: [oas3]
    given: "$.paths[*][*].operationId"
    then:
      function: casing
      functionOptions:
        casing: camel

  org-version-prefix:
    description: Every path must start with /v1/
    severity: warn
    given: "$.paths"
    then:
      function: pattern
      functionOptions:
        match: "^/v1/"
```

### Supported `extends` packs

- `spectral:oas` — built-in OpenAPI rules
- `spectral:security` — built-in security rules
- `spectral:overlay` — built-in Overlay 1.0/1.1 rules
- `spectral:arazzo` — built-in Arazzo 1.0/1.1 rules

A rule in `rules:` with the same code as an extended built-in rule overrides
that built-in while preserving its category (`Document` vs `Design`).

### Rule fields

- `description`: human-readable message shown in diagnostics.
- `severity`: `error` (`0`), `warn`/`warning` (`1`), `info` (`2`), `hint` (`3`),
  or `off` (default: `warn`).
- `formats`: optional array of format tokens (`oas2`, `oas3`, `oas3_0`,
  `oas3_1`, `oas3_2`, `arazzo1_0`, `overlay1_0`). Defaults to all families.
- `given`: one RFC 9535 JSONPath string or an array of JSONPath strings
  (defaults to `$`).
- `then`: `{ function, functionOptions? }`.

### Built-in ruleset `then` functions

| Function | `functionOptions` | Checks |
|---|---|---|
| `truthy` | none | Matched node is present and truthy |
| `falsy` | none | Matched node is absent or falsy |
| `defined` | `property` (string) | Mapping defines `property` |
| `undefined` | `property` (string) | Mapping does not define `property` |
| `pattern` | `match` (regex) | Scalar string matches regular expression |
| `casing` | `casing`: `camel`, `pascal`, `kebab`, `snake`, `macro` | Scalar string follows casing convention |
| `length` | `length: { min?, max? }` | String/array/object length within bounds |
| `enumeration` | `values` (scalar array) | Scalar value is in allowed list |
| `alphabetical` | none | Keys or array items are sorted alphabetically |
| `xor` | `properties` (string array) | Exactly one of the listed properties is set |
| `path-params` | none | Path template parameters match declared parameters |
| `ref-siblings` | none | Disallowed `$ref` sibling keys in OpenAPI 3.0 |
| `typed-enum` | none | Enum entries match the schema's declared `type` |
| `duplicate-keys` | none | Duplicate mapping keys in source YAML/JSON |
| `default-response` | none | Operation declares a `default` response |
| `success-response` | none | Operation declares a `2xx` response |
| `path-keys-no-trailing-slash` | none | Path keys do not end with `/` (except root `/`) |

## TypeScript custom rules on Bun

### Prerequisites and setup

Install [Bun](https://bun.sh), scaffold a starter rule, and run it:

```console
$ suspect rules new require-operation-summary
$ suspect rules check api.yaml
$ suspect rules bench api.yaml --iterations 10
```

`suspect rules new <name>` writes `.suspect/rules/<name>.ts` (override the
directory with `--dir`). To run TypeScript rules automatically during
`suspect check`, `suspect lint`, `suspect ci`, and in `suspect lsp`, enable
them in `.suspect.yaml`:

```yaml
# .suspect.yaml
rules:
  enabled: true
  roots:
    - .suspect/rules
```

Without Bun installed, `suspect check` reports a `rules-runtime-unavailable`
warning and `suspect rules check` exits `2`. A TypeScript rule whose `meta.id`
collides with a built-in diagnostic code fails with `rules-id-collision` (exit
`2`).

### Authoring point rules

The Rust host evaluates `given` natively over the lossless CST and sends only
matching nodes to the long-lived Bun worker:

```ts
import { defineRule, r, casing } from "@suspect/rules-sdk";

export default defineRule({
  meta: {
    id: "org-operation-id-camel",
    description: "Every operation must have a camelCase operationId",
    severity: "warning",
    targets: ["spec"],
  },
  given: r.operation,
  check(op, ctx) {
    if (!op.operationId) {
      ctx.report({
        message: `${op.method.toUpperCase()} ${op.path} is missing operationId`,
        at: op,
      });
      return;
    }
    if (!casing(op.operationId, "camel")) {
      ctx.report({
        message: `operationId "${op.operationId}" must be camelCase`,
        at: { node: op, field: "operationId" },
      });
    }
  },
});
```

#### Selector DSL (`r`)

| Selector | JSONPath | Wrapper passed to `check` |
|---|---|---|
| `r.operation` | `$.paths[*][*]` (HTTP methods only) | `OperationNode` (`method`, `path`, `operationId`, `summary`, `description`, `tags`, `deprecated`, `responses`) |
| `r.pathItem` | `$.paths[*]` | `PathItemNode` (`path`) |
| `r.parameter` | `$.paths[*][*].parameters[*]` | `ParameterNode` (`name`, `in`, `required`, `description`) |
| `r.response` | `$.paths[*][*].responses[*]` | `ResponseNode` |
| `r.schema` | `$.components.schemas[*]` | `SchemaNode` |
| `r.factRoute` | `$.operations[*]` | `FactRouteNode` (handler provenance in server code) |
| `r.factResponse` | `$.responses[*]` | `FactResponseNode` |
| `r.custom(path)` | arbitrary RFC 9535 JSONPath | `NodeBase` (`pointer`, `span`, `value`, `at(subPointer)`) |

#### `RuleContext`

- `ctx.report({ message, at?, severity?, fix? })` — emits a finding anchored at
  a node (`at: op`), a sub-field (`at: { node: op, field: "summary" }`), or an
  explicit `{ pointer, span? }`. Optional `fix` attaches a structured
  `FixIntent` for LSP quick fixes.
- `await ctx.readWorkspaceFile(relPath)` — reads a text file inside the
  jailed workspace root (returns `undefined` if absent or outside the root).
- `ctx.docUri` — URI of the document under evaluation.

#### Mirrored leaf functions

`@suspect/rules-sdk` exports pure helpers mirrored in Rust and gated by a
shared conformance suite (`rules-runtime/conformance/cases.json`):

- `casing(str, "camel" | "pascal" | "kebab" | "snake" | "macro" | "cobol" | "dot")`
- `defined(value)` — not `undefined` and not `null`
- `truthy(value)`
- `lengthBetween(value, min, max)` — string or array length in `[min, max]`
- `matches(value, regexPattern)`
- `isDateTime(value)` — ISO 8601 date or RFC 3339 date-time
- `enumValues(schemaObj)` — extracts `schema.enum` array when present

### Authoring walk rules

When a check needs cross-node state (such as detecting duplicate tags or
cross-referencing operations with schemas), export a walk rule with `visitors`:

```ts
import { defineRule } from "@suspect/rules-sdk";

export default defineRule({
  meta: {
    id: "org-unique-summaries",
    description: "Operation summaries must be unique across the document",
    severity: "info",
  },
  visitors: {
    onDocument(_doc, ctx) {
      ctx.state.seen = new Set<string>();
    },
    Operation(op, ctx) {
      const seen = ctx.state.seen as Set<string>;
      if (op.summary && seen.has(op.summary)) {
        ctx.report({
          message: `duplicate summary "${op.summary}"`,
          at: op,
        });
      }
      if (op.summary) seen.add(op.summary);
    },
  },
});
```

Available visitor hooks: `onDocument`, `PathItem`, `Operation`, `Parameter`,
`Response`, `Schema`.

### Testing rules with `bun test`

Import `testRule` from `@suspect/rules-sdk/testing` to unit-test rules in
process without spawning the Rust binary:

```ts
import { describe, expect, test } from "bun:test";
import { testRule } from "@suspect/rules-sdk/testing";
import rule from "./require-operation-summary.ts";

describe("require-operation-summary", () => {
  test("flags an operation without summary", async () => {
    const doc = {
      openapi: "3.1.0",
      paths: { "/pets": { get: { responses: { "200": { description: "ok" } } } } },
    };
    const findings: string[] = [];
    await testRule(rule, doc, (f) => findings.push(`${f.pointer}: ${f.message}`));
    expect(findings).toHaveLength(1);
  });
});
```

For rules using `r.custom(...)`, pass explicit node pointers via the fourth
argument: `testRule(rule, doc, assertFn, { nodes: ["/info/title"] })`.

### Performance, timeouts, and debugging

- `suspect rules check --timeout-ms 250` sets the per-document evaluation
  deadline (default `250` ms for interactive latency; raise it on multi-MB
  specs). When a rule exceeds the deadline, the host kills and restarts the
  worker cleanly.
- `suspect rules bench <spec> --iterations 5 --timeout-ms 30000` measures
  worker cold-start time and warm evaluation latency.
- Set `SUSPECT_RULES_DEBUG=1` to trace NDJSON host/worker protocol messages on
  stderr (see [environment variables](../reference/environment.md)).

See [`rules-runtime/README.md`](../../rules-runtime/README.md) and the
[TS rule runtime design](../design/ts-rule-runtime.md) for wire protocol
details.
