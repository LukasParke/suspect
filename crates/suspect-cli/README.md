# suspect-cli

The `suspect` command-line binary and library entry points covering every
workflow in the toolchain: onboarding (`demo`, `init`), checking (`check`, `validate`, `lint`, `fix`), authoring
(`fmt`, `bundle`, `upgrade`, `stats`, `acquire`, `watch`), overlays (`overlay`),
change review (`review`, `diff`, `why`), generation (`gen`), contract and load testing (`test`),
traffic gateway and analysis (`traffic`), projects and workspace CI
(`project`, `ci`), releases (`release`), custom rules (`rules`), configuration
(`config`, `auth`), the language server (`lsp`), and developer tools (`dev`).

Every command returns a uniform `Exit` (`0` clean, `1` findings or failed
checks, `2` usage or environment error, `130` interrupted; servers exit `0`
on Ctrl-C). See the [command reference](../../docs/reference/cli.md) and
[getting started guide](../../docs/guide/getting-started.md).

Part of [suspect](https://github.com/LukasParke/suspect), an OpenAPI,
Arazzo, and Overlay toolchain.

Licensed under either of MIT or Apache-2.0 at your option
([LICENSE-MIT](https://github.com/LukasParke/suspect/blob/main/LICENSE-MIT),
[LICENSE-APACHE](https://github.com/LukasParke/suspect/blob/main/LICENSE-APACHE)).
