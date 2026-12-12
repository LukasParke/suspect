# Reviewing API consumers

Use `--consumers` to check which local applications and workflows reference
the operations changed by a revision:

```console
$ suspect review before/openapi.yaml openapi.yaml --consumers .
$ suspect review --base origin/main --current openapi.yaml --consumers . --format json
```

The scan is opt-in. It does not install or execute the applications, contact a
package registry, read production traffic, or send source code anywhere.
Choose a root that includes the API project, consuming applications and tests.
Keep the candidate spec at the path configured in each project's manifest.

## What the evidence means

- **Operations:** Suspect joins the existing wire comparison to the consumer
  index. Each operation lists its old and new IDs, source addresses (including
  changed schema keywords behind references), and migration guidance.
- **Workflows:** Arazzo steps using `operationId`, including
  `$sourceDescriptions.shop.getOrder`, or a canonical
  `operationPath` such as `{$sourceDescriptions.shop.url}#/paths/~1orders/get`
  are reported by file, line and workflow/step name. A reference with a known
  local source is only attached to the matching description.
- **SDKs:** The `codegen` targets in `suspect.project.json` identify packages,
  versions and operation selectors. For matching package and backend names in
  `release.targets`, the project's adjacent `.release-state.json` provides the
  last locally recorded publish, not a live registry check. Relevant
  `package.json` ranges are declarations, not evidence of installation.
  Use the [SDK comparison](sdk-compatibility-reports.md) for
  native declaration changes.
- **TypeScript:** Suspect parses TypeScript and TSX syntax, not comments or
  strings. It recognizes client methods, the `operations` namespace and
  imported functions (including aliases) from the SDK's `/operations`
  subpath. A method name alone is only a possible match. This is not a type
  checker: dynamic property access, re-exports and calls behind wrappers
  can escape detection.

For example, a local project declaring the `typescript-http` package
`@shop/orders` lets Suspect trace the method in this file to its API:

```ts
import { createClient } from '@shop/orders';
const shop = createClient(options);
await shop.createOrder(input);
```

## Previewing migrations

```console
$ suspect review before/openapi.yaml openapi.yaml --consumers . --patch-out rename.patch
$ git apply --check rename.patch
```

For an operation ID rename on the same method and route, the optional unified
diff can update explicitly bound workflow IDs, SDK member calls and named
imports. It keeps local import aliases so other uses do not need editing.
The patch does not guess request values, rewrite every similarly named method,
or change application files. Review the diff from the consumer root, especially
when upgrading a client at the same time. Run the application's type checks
and affected workflows after applying it. Like other source diffs, a patch
includes neighboring lines, so inspect it before sharing.

The local scan skips hidden paths (except `.release-state.json`), symlinks
and common output/dependency trees.
It is bounded to 12 directory levels, 32,768 directory entries, 2 MiB per file
and 64 MiB total. Check scan warnings before drawing conclusions. **No matches
does not prove that no consumer is affected.**
