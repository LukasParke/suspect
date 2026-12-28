//! Installable, private ESM packages for the implemented model codec views.
//!
//! Packaging preserves the plan's symbols, sources and documentation, and
//! derives the documented model views from the plan's actual symbols. It does
//! not add HTTP support or certify an SDK release.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use serde::Serialize;
use serde_json::{Value, json};

use super::ModelView;
use super::codecs::CodecPlan;
use super::http::HttpPlan;
use crate::OutFile;
use crate::http_protocol::{ResponseStatus, client_parameters};

const TYPESCRIPT_VERSION: &str = "5.9.3";
const NPM_VERSION: &str = "10.9.8";
const NODE_VERSION: &str = "22.23.1";

/// The Node major this package requires, written into every emitted
/// `engines.node`. Anything that embeds these sources and compiles them in -
/// such as the MCP application target - inherits this floor and must not
/// declare a looser one.
pub const NODE_MINIMUM_MAJOR: u32 = 22;

/// Identity of a generated private npm package. Registry availability is not checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageConfig {
    /// Lowercase portable npm identity, optionally `@scope/name`, at most 214 bytes.
    /// Each part starts with an ASCII letter/digit and then uses letters, digits,
    /// `.`, `_` or `-`. Unscoped reserved and Node core-module names are rejected.
    pub name: String,
    /// Exact SemVer, including optional prerelease/build identifiers. Ranges,
    /// prefixes, whitespace and unsafe core numeric components are rejected.
    pub version: String,
}

/// A package cannot be emitted with invalid identity or conflicting artifacts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageError {
    /// The name is outside the documented portable npm identity subset.
    InvalidName,
    /// The version is not an exact npm-compatible SemVer.
    InvalidVersion,
    /// A package-owned path already occurs in the underlying codec plan.
    ArtifactCollision(String),
}

impl fmt::Display for PackageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName => formatter.write_str("invalid portable npm package name"),
            Self::InvalidVersion => formatter.write_str("invalid exact npm package version"),
            Self::ArtifactCollision(path) => {
                write!(formatter, "package artifact collision: {path}")
            }
        }
    }
}

impl std::error::Error for PackageError {}

/// Add a private npm package around an already admitted codec plan.
///
/// The package root is `typescript/`. Build with the pinned lock using `npm ci`
/// and `npm run build`; `npm pack --ignore-scripts` then packages the compiled
/// ESM, declarations, original sources and source-linked Markdown documentation.
/// No lifecycle hook builds or publishes implicitly. Runtime dependencies are empty.
///
/// # Errors
/// Invalid npm identity/version or a collision with package-owned artifact paths.
pub fn emit(plan: &CodecPlan, config: &PackageConfig) -> Result<Vec<OutFile>, PackageError> {
    emit_package(plan.render(), plan, config, None)
}

/// Add a private installable ESM package around an admitted HTTP operation plan.
///
/// The package retains the complete model, codec and operation artifacts, with
/// an `operations` namespace and `/operations` subpath. HTTP support is limited
/// to the profile proved by the plan; package emission does not promote an SDK.
///
/// # Errors
/// Invalid npm identity/version or a collision with package-owned artifact paths.
pub fn emit_http(plan: &HttpPlan, config: &PackageConfig) -> Result<Vec<OutFile>, PackageError> {
    emit_package(plan.render(), plan.codecs(), config, Some(plan))
}

fn emit_package(
    artifacts: Vec<OutFile>,
    plan: &CodecPlan,
    config: &PackageConfig,
    http: Option<&HttpPlan>,
) -> Result<Vec<OutFile>, PackageError> {
    if !valid_name(&config.name) {
        return Err(PackageError::InvalidName);
    }
    if !valid_version(&config.version) {
        return Err(PackageError::InvalidVersion);
    }
    let label = view_label(plan);
    let mut files: BTreeMap<_, _> = artifacts
        .into_iter()
        .map(|file| (file.path.clone(), file))
        .collect();
    // What an application loads or reads. The sources and the evidence about
    // them stay in the repository, which the package names.
    let mut packed_files = vec![
        "dist/**/*.js",
        "dist/**/*.d.ts",
        "!dist/examples",
        "README.md",
    ];
    if files.contains_key("typescript/http.md") {
        packed_files.extend(["http.md", crate::first_request::INDEX]);
    }
    let mut exports = BTreeMap::from([
        (".", entry("source/index")),
        ("./models", entry("models")),
        ("./codecs", entry("model-codecs")),
        ("./json", entry("json")),
        ("./package.json", Export::Metadata("./package.json")),
    ]);
    if http.is_some() {
        exports.insert("./operations", entry("operations"));
    }
    if http.is_some_and(crate::typescript::http::HttpPlan::oauth_emitted) {
        exports.insert("./oauth", entry("oauth"));
    }
    let package = json!({
        "name": config.name,
        "version": config.version,
        "private": true,
        "description": if http.is_some() { "OpenAPI HTTP protocol operations, validated native models and source-linked documentation" } else { "Prototype OpenAPI neutral model types, validated codecs and source-linked documentation" },
        "type": "module",
        "types": "./dist/source/index.d.ts",
        "files": packed_files,
        "engines": {"node": format!(">={NODE_MINIMUM_MAJOR}")},
        "packageManager": format!("npm@{NPM_VERSION}"),
        "scripts": {"build": "tsc --project tsconfig.json"},
        "devDependencies": {"typescript": TYPESCRIPT_VERSION},
        "suspect": {
            "kind": if http.is_some() { "http-client" } else { "model-codecs" }, "status": "prototype", "modelView": label,
            "releaseReady": false, "httpClient": http.is_some(),
            "httpManifest": http.map(|_| "http-manifest.json"),
            "unsupportedFeatures": "rejected during codec planning",
            "documentation": "docs-manifest.json",
            "toolchain": {"node": NODE_VERSION, "npm": NPM_VERSION, "typescript": TYPESCRIPT_VERSION},
        },
    });
    // Reuse the exact registry resolution and integrity from the reviewed native
    // documentation toolchain. Only TypeScript is needed to build this package.
    let reviewed_lock: Value = serde_json::from_str(include_str!(
        "../../tools/typescript-docs/package-lock.json"
    ))
    .expect("reviewed toolchain lock is JSON");
    let typescript = reviewed_lock["packages"]["node_modules/typescript"].clone();
    assert_eq!(typescript["version"], TYPESCRIPT_VERSION);
    let lock = json!({
        "name": config.name, "version": config.version,
        "lockfileVersion": 3, "requires": true,
        "packages": {
            "": {"name": config.name, "version": config.version,
                "devDependencies": {"typescript": TYPESCRIPT_VERSION},
                "engines": {"node": format!(">={NODE_MINIMUM_MAJOR}")}},
            "node_modules/typescript": typescript,
        },
    });
    let build = json!({
        "compilerOptions": {
            "target": "ES2022", "module": "NodeNext", "moduleResolution": "NodeNext",
            "strict": true, "exactOptionalPropertyTypes": true, "noUncheckedIndexedAccess": true,
            "declaration": true,
            "rootDir": ".", "outDir": "dist", "noEmitOnError": true,
            "forceConsistentCasingInFileNames": true,
        },
        "files": if http.is_some() {vec!["source/index.ts", "examples/validated.ts", "examples/first-request.ts"]} else {vec!["source/index.ts"]},
    });
    for (path, content) in [
        (
            "package.json",
            json_text(&Manifest {
                metadata: &package,
                exports,
            }),
        ),
        ("package-lock.json", json_text(&lock)),
        ("tsconfig.json", json_text(&build)),
        ("source/index.ts", {
            let index = if label == "Neutral" {
                INDEX
            } else {
                INDEX_VIEWS
            };
            if http.is_some() {
                let oauth = if http.is_some_and(crate::typescript::http::HttpPlan::oauth_emitted) {
                    "\nexport * as oauth from '../oauth.js';\n"
                } else {
                    ""
                };
                format!(
                    "{index}\nexport * as operations from '../operations.js';\nexport {{ createClient }} from '../operations.js';\n{oauth}"
                )
            } else {
                index.into()
            }
        }),
        (
            "README.md",
            http.map_or_else(|| readme(plan, config), |http| http_readme(http, config)),
        ),
    ]
    .into_iter()
    .chain(http.map(|http| (crate::first_request::INDEX, index(http, config))))
    {
        let path = format!("typescript/{path}");
        if files.contains_key(&path) {
            return Err(PackageError::ArtifactCollision(path));
        }
        files.insert(path.clone(), OutFile { path, content });
    }
    // http.md already has these for a client.
    if http.is_none() {
        let guide = files
            .get_mut("typescript/README.md")
            .expect("package guide");
        match plan.validation_profile().0 {
            suspect_schema::OwnedProgram::V2_VERSION => {
                guide
                    .content
                    .push_str(super::validation::SCOPED_DOCUMENTATION);
            }
            suspect_schema::OwnedProgram::V3_VERSION => {
                guide
                    .content
                    .push_str(super::validation::RESOURCE_DOCUMENTATION);
            }
            _ => {}
        }
    }
    Ok(files.into_values().collect())
}

fn http_readme(plan: &HttpPlan, config: &PackageConfig) -> String {
    let label = view_label(plan.codecs());
    let views = if label == "Neutral" {
        String::new()
    } else {
        format!(
            "\n- The package implements the {label} model views: a request has its own model where the API marks fields as read-only or write-only, and so has a response. A field that is required only in the other direction is optional. A value you pass for it is still sent and validated."
        )
    };
    let guard = plan
        .operations()
        .iter()
        .find(|op| {
            op.protocol().responses().iter().any(|response| {
                !matches!(
                    response.status(),
                    ResponseStatus::Exact(200..=299) | ResponseStatus::Range(2)
                )
            })
        })
        .map_or_else(String::new, |op| {
            format!(
                " The guard of an operation, such as `operations.{}(error)`, also types the body.",
                op.error_guard
            )
        });
    crate::first_request::Readme {
        package: &config.name,
        language: "TypeScript",
        requires: &format!(
            "Node.js {NODE_MINIMUM_MAJOR} or newer, a browser or another runtime with `fetch`"
        ),
        install: format!("```sh\nnpm install {}\n```", config.name),
        fence: "ts",
        example: plan.first_request().and_then(|first| {
            let operation = plan
                .protocol()
                .operations()
                .iter()
                .find(|operation| operation.source().use_site().source() == &first.source)?;
            let [program, failure, failure_program] = first.program(
                &config.name,
                operation,
                plan.credential_env(),
                &client_parameters::needed(plan.protocol(), operation),
            )?;
            Some(crate::first_request::Example {
                operation,
                program,
                failure,
                failure_program,
            })
        }),
        files: [None, None],
        client: "Use one client for many calls. The package has no dependencies.".into(),
        parameters: format!(
            "const client = createClient({{ parameters: {} }});",
            super::http::client_parameters_literal(&client_parameters::shown(plan.protocol()))
        ),
        from_environment: "`createClient()`",
        credentials: "To pass credentials yourself, give `auth: { name: value }` to `createClient`, with the name that the API description uses.".into(),
        errors: ["an `ApiError`", "an `SdkError`"],
        behaviour: format!("\
- A call returns the declared responses as a union with `status`, `data`, `headers` and `typedHeaders`. A declared error response is thrown.{guard}
- `client.operation(input, {{ signal }})` cancels a call. An event stream is an `AsyncIterable`; leaving the loop closes it.
- Integers that can exceed 2^53 are `bigint`, and decimals are `JsonNumber`, which keeps every digit.
- A default that the API documents is not sent unless you pass it.
- The client doesn't follow redirects.
- Requests, responses and stream items have size limits. Client options can lower them.
- The package root exports `createClient`, the `operations`, `models` and `codecs` namespaces, and exact JSON. `/operations`, `/models`, `/codecs` and `/json` export one of them each.
- Set `strict`, `exactOptionalPropertyTypes` and `noUncheckedIndexedAccess` in your `tsconfig.json` to get everything the types can tell you.{views}"),
        timeout: "A call may take 30 seconds, with its retries and the whole body. A stream has that time to start. `timeoutMs` changes this for the client or for one call; `null` sets no limit.".into(),
        retries: plan.retries.guide("maxRetries"),
        reference: "\
- [Operations](http.md), with bodies, files, streams, servers, credentials and what browsers don't allow
- [Models](models.md), [codecs](codecs.md), [validation](validation.md) and [example values](examples.md)
- [http-manifest.json](http-manifest.json) says where in the API description each operation comes from
- `npm ci --ignore-scripts && npm run build` builds the package from its source"
            .into(),
    }
    .render(plan.protocol(), plan.credential_env())
}

fn index(plan: &HttpPlan, config: &PackageConfig) -> String {
    use crate::first_request::Call;
    crate::first_request::index(
        &config.name,
        plan.operations().iter().map(|op| {
            let parameters = op.parameters.iter().filter(|p| p.required);
            let body = op.protocol().body().filter(|body| body.required());
            let call = Call {
                name: op.function_name.clone(),
                required: parameters
                    .map(|p| p.native_name.clone())
                    .chain(body.map(|_| "body".to_owned()))
                    .collect(),
            };
            (op.protocol(), call)
        }),
    )
}

#[derive(Serialize)]
struct Manifest<'a> {
    #[serde(flatten)]
    metadata: &'a Value,
    exports: BTreeMap<&'static str, Export>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Export {
    // Condition order is significant. Serialize fields in declaration order,
    // not serde_json::Value's alphabetical map order.
    Typed { types: String, import: String },
    Metadata(&'static str),
}

fn entry(module: &str) -> Export {
    Export::Typed {
        types: format!("./dist/{module}.d.ts"),
        import: format!("./dist/{module}.js"),
    }
}

fn json_text(value: &impl Serialize) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("package metadata is JSON");
    text.push('\n');
    text
}

const INDEX: &str = "/** Prototype OpenAPI neutral model codecs and source-linked documentation. */\nexport * as models from '../models.js';\nexport * as codecs from '../model-codecs.js';\nexport { ModelCodecError } from '../codecs.js';\nexport type { ModelCodec } from '../codecs.js';\nexport { JsonNumber, JsonCodecError, parseJson, stringifyJson } from '../json.js';\nexport type { JsonValue, WireJsonValue, JsonLimits, JsonEncodeOptions } from '../json.js';\nexport type { ValidationSource, ValidationFinding } from '../validation.js';\n";

/// Same exports as `INDEX` with a comment that does not claim a neutral-only
/// package; used when the plan's symbols carry directional views.
const INDEX_VIEWS: &str = "/** Prototype OpenAPI view-aware model codecs and source-linked documentation. */\nexport * as models from '../models.js';\nexport * as codecs from '../model-codecs.js';\nexport { ModelCodecError } from '../codecs.js';\nexport type { ModelCodec } from '../codecs.js';\nexport { JsonNumber, JsonCodecError, parseJson, stringifyJson } from '../json.js';\nexport type { JsonValue, WireJsonValue, JsonLimits, JsonEncodeOptions } from '../json.js';\nexport type { ValidationSource, ValidationFinding } from '../validation.js';\n";

/// The distinct model views the plan actually implements, in canonical
/// `Neutral` → `Request` → `Response` order. A package without symbols, or
/// with only neutral symbols, keeps the stable `Neutral` label.
fn view_label(plan: &CodecPlan) -> String {
    let views: BTreeSet<ModelView> = plan
        .models()
        .symbols()
        .iter()
        .map(|symbol| symbol.view())
        .collect();
    if views.is_empty() || views == BTreeSet::from([ModelView::Neutral]) {
        "Neutral".to_owned()
    } else {
        views
            .iter()
            .map(|view| format!("{view:?}"))
            .collect::<Vec<_>>()
            .join("+")
    }
}

fn readme(plan: &CodecPlan, config: &PackageConfig) -> String {
    let example = plan.models().symbols().first().map_or_else(
        || "This package has no selected model roots.\n".into(),
        |symbol| format!(
            "```ts\nimport {{ codecs, type models }} from '{}';\n\nexport function roundTrip(text: string): string {{\n  const value: models.{} = codecs.{}Codec.decode(text);\n  return codecs.{}Codec.encode(value);\n}}\n```\n\nPass JSON text admitted by this model's original schema. The helper does not synthesize example data. JavaScript consumers use the same imports and methods, omitting type annotations and the `type models` import. Validation failures throw `ModelCodecError` with source and instance pointers.\n",
            config.name, symbol.name(), symbol.name(), symbol.name(),
        ),
    );
    let label = view_label(plan);
    let views = if label == "Neutral" {
        "Only the neutral model view is implemented; unsupported source assertions or representations fail codec planning.".to_owned()
    } else {
        format!(
            "The package implements the {label} model views the plan proves. Request and response views apply the documented explicit OpenAPI 3.1 context requiredness policy: only required presence proven directional for the view is relaxed, every declared property stays present and is validated, and nothing is stripped, defaulted or reordered. This is not unmodified neutral validation and not OpenAPI 3.0 normative behavior; directional annotations whose applicability cannot be proven are a source-linked planning error. Other unsupported source assertions or representations also fail codec planning."
        )
    };
    format!(
        "# {}\n\nPrototype package of OpenAPI model types, validated codecs and source-linked documentation. {views} This package has no HTTP client and is not a certified SDK release.\n\nThe package is private and has zero runtime dependencies. It targets ESM and ES2022 on Node 22 or newer. Its native build toolchain is pinned to Node {NODE_VERSION}, npm {NPM_VERSION} and TypeScript {TYPESCRIPT_VERSION}; additional Node/compiler versions require their own compatibility checks.\n\n## Use the installed package\n\n{example}\nThe root exports `models` and `codecs` namespaces, along with `ModelCodec`, `ModelCodecError`, exact JSON representations and validation finding types. Direct imports from `{}/models`, `{}/codecs` and `{}/json` preserve every original model and codec name even when a schema shares a support API name. `ModelCodec` at the root and `Codec` from the codecs subpath are generic codec types; a model named `Model` has its codec value at `codecs.ModelCodec`.\n\nUse TypeScript with `strict`, `exactOptionalPropertyTypes` and `noUncheckedIndexedAccess`. Missing and null are distinct. Unbounded integers use `bigint`; general JSON numbers use `JsonNumber`. Call the model's `decode`/`encode` methods for schema validation; the lower-level `parseJson`/`stringifyJson` functions enforce JSON representation only.\n\n## Documentation and provenance\n\n[Models](models.md), [codecs](codecs.md), and [validation](validation.md) document the generated behavior. [docs-manifest.json](docs-manifest.json) binds each public model and codec to its original OpenAPI document, JSON pointer and view; models.md retains the original schemas. The original TypeDoc configuration, README and TypeScript sources are included unchanged. Native HTML documentation is a separate build output, not implied by package emission. Source maps and declaration maps resolve to the included source files.\n\n## Build and pack\n\nFrom the generated source directory, which contains `package-lock.json`:\n\n```sh\nnpm ci --ignore-scripts\nnpm run build\nnpm pack --ignore-scripts\n```\n\nThe lock records the reviewed TypeScript registry tarball and integrity. npm omits package-lock.json from tarballs; retain the generated source directory for reproducible rebuilds. Building is explicit; no install, prepare or publication hooks run automatically. Pack only after a successful build. Installation from a local tarball verifies package resolution and codec behavior; it does not establish HTTP support or SDK release readiness.\n",
        config.name, config.name, config.name, config.name,
    )
}

fn valid_name(name: &str) -> bool {
    fn part(part: &str) -> bool {
        part.as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            && part.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
            })
    }
    if name.len() > 214 {
        return false;
    }
    if let Some(scoped) = name.strip_prefix('@') {
        return scoped
            .split_once('/')
            .is_some_and(|(scope, name)| part(scope) && part(name));
    }
    // Reserved package names and Node core modules in pinned npm 10.9.8's
    // validate-npm-package-name/builtins table. Scoped forms remain valid.
    ![
        "node_modules",
        "favicon.ico",
        "assert",
        "async_hooks",
        "buffer",
        "child_process",
        "cluster",
        "console",
        "constants",
        "crypto",
        "dgram",
        "diagnostics_channel",
        "dns",
        "domain",
        "events",
        "fs",
        "http",
        "http2",
        "https",
        "inspector",
        "module",
        "net",
        "os",
        "path",
        "perf_hooks",
        "process",
        "punycode",
        "querystring",
        "readline",
        "repl",
        "stream",
        "string_decoder",
        "sys",
        "timers",
        "tls",
        "trace_events",
        "tty",
        "url",
        "util",
        "v8",
        "vm",
        "wasi",
        "worker_threads",
        "zlib",
    ]
    .contains(&name)
        && part(name)
}

fn valid_version(version: &str) -> bool {
    fn number(part: &str) -> bool {
        !part.is_empty()
            && part.bytes().all(|byte| byte.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'))
            && part
                .parse::<u64>()
                .is_ok_and(|n| n <= 9_007_199_254_740_991)
    }
    fn identifiers(parts: &str, prerelease: bool) -> bool {
        parts.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                && (!prerelease
                    || !part.bytes().all(|byte| byte.is_ascii_digit())
                    || part == "0"
                    || !part.starts_with('0'))
        })
    }
    if version.len() > 256 {
        return false;
    }
    let (version, build) = version
        .split_once('+')
        .map_or((version, None), |(v, b)| (v, Some(b)));
    if build.is_some_and(|build| !identifiers(build, false)) {
        return false;
    }
    let (core, prerelease) = version
        .split_once('-')
        .map_or((version, None), |(v, p)| (v, Some(p)));
    let core: Vec<_> = core.split('.').collect();
    core.len() == 3
        && core.iter().all(|part| number(part))
        && prerelease.is_none_or(|parts| identifiers(parts, true))
}
