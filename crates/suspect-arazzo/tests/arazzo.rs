use suspect_arazzo::{
    ArazzoDoc, ComponentKind, Expr, ExprPart, HttpPart, RuntimeContext, SourceType, parse,
    parse_embedded, render_embedded, validate_arazzo,
};
use suspect_low::{LowDoc, SpecFamily};
use suspect_source::Source;

fn parse_doc(src: &str) -> LowDoc {
    LowDoc::parse(
        "mem://arazzo.yaml".into(),
        Source::from_vec(src.as_bytes().to_vec()),
    )
}

fn parse_yaml(src: &str) -> LowDoc {
    parse_doc(src)
}

const DOC: &str = r#"
arazzo: '1.0.1'
info:
  title: Pet walking
  summary: Walk the pets
sourceDescriptions:
  - name: petApi
    url: ./openapi.yaml
    type: openapi
workflows:
  - workflowId: walk-pet
    summary: Walk one pet
    parameters:
      - name: petId
        in: path
        value: 42
    steps:
      - stepId: fetch-pet
        operationId: getPet
        parameters:
          - name: petId
            in: path
            target: $url
            value: 42
        successCriteria:
          - condition: $statusCode == 200
        onSuccess:
          - name: goNext
            type: goto
            workflowId: walk-all
            stepId: prep
          - name: endIt
            type: end
      - stepId: report
        operationPath: $sourceDescriptions.petApi./pets/{petId}
        outputs:
          report: $response.body#/report
    outputs:
      walked: $workflows.walk-pet.steps.report.outputs.report
  - workflowId: walk-all
    steps:
      - stepId: prep
        operationId: listPets
"#;

#[test]
fn document_model_parses() {
    let doc = parse_doc(DOC);
    assert_eq!(doc.sniff_family(), SpecFamily::Arazzo10);
    let arazzo = ArazzoDoc::new(&doc);
    assert_eq!(arazzo.version(), Some("1.0.1"));
    assert_eq!(arazzo.info_title(), Some("Pet walking"));
    assert_eq!(arazzo.info_summary(), Some("Walk the pets"));
    assert_eq!(arazzo.source_descriptions().len(), 1);
    assert_eq!(arazzo.source_descriptions()[0].name, "petApi");
    assert_eq!(
        arazzo.source_descriptions()[0].kind,
        suspect_arazzo::SourceType::OpenApi
    );

    assert_eq!(arazzo.workflows().len(), 2);
    let wf = &arazzo.workflows()[0];
    assert_eq!(wf.workflow_id, "walk-pet");
    assert_eq!(wf.steps().len(), 2);
    assert_eq!(wf.steps()[0].step_id, "fetch-pet");
    assert_eq!(wf.steps()[0].operation_id(), Some("getPet"));
    assert_eq!(
        wf.steps()[1].operation_path(),
        Some("$sourceDescriptions.petApi./pets/{petId}")
    );
    // goto action carries workflow + step targets
    let on_success = wf.steps()[0].on_success();
    assert_eq!(on_success.len(), 2);
    assert_eq!(on_success[0].action_type(), Some("goto"));
    assert_eq!(on_success[0].workflow_id(), Some("walk-all"));
    assert_eq!(on_success[0].step_id(), Some("prep"));
}

#[test]
fn runtime_expression_grammar() {
    for (input, expected) in [
        ("$method", Expr::Method),
        ("$url", Expr::Url),
        ("$statusCode", Expr::StatusCode),
        (
            "$request.header.#X-Trace",
            Expr::Request {
                part: HttpPart::Header("X-Trace".into()),
            },
        ),
        (
            "$response.query.#page",
            Expr::Response {
                part: HttpPart::Query("page".into()),
            },
        ),
        (
            "$request.path.#petId",
            Expr::Request {
                part: HttpPart::Path("petId".into()),
            },
        ),
        (
            "$response.body",
            Expr::Response {
                part: HttpPart::Body(None),
            },
        ),
        (
            "$request.body#/user/id",
            Expr::Request {
                part: HttpPart::Body(Some(suspect_low::Pointer::parse("#/user/id").unwrap())),
            },
        ),
        (
            "$outputs.token",
            Expr::Outputs {
                name: "token".into(),
            },
        ),
        (
            "$inputs.limit",
            Expr::Inputs {
                name: "limit".into(),
            },
        ),
        (
            "$workflows.wf.steps.st.outputs.out",
            Expr::WorkflowOutput {
                workflow: "wf".into(),
                step: "st".into(),
                name: "out".into(),
            },
        ),
        (
            "$components.parameters.sharedKey",
            Expr::Component {
                kind: ComponentKind::Parameters,
                name: "sharedKey".into(),
            },
        ),
        (
            "$components.succeedOn.okCriteria",
            Expr::Component {
                kind: ComponentKind::SucceedOn,
                name: "okCriteria".into(),
            },
        ),
        (
            "$components.failureOn.badCriteria",
            Expr::Component {
                kind: ComponentKind::FailureOn,
                name: "badCriteria".into(),
            },
        ),
        (
            "$components.retryOn.retryCriteria",
            Expr::Component {
                kind: ComponentKind::RetryOn,
                name: "retryCriteria".into(),
            },
        ),
    ] {
        assert_eq!(parse(input).unwrap(), expected, "parsing {input}");
    }
}

#[test]
fn malformed_expressions_rejected() {
    for bad in [
        "$unknownRoot",
        "$request.body#/bad~pointer~9", // ~9 is not a valid escape
        "$workflows.wf.outputs.x",      // missing steps segment
        "$components.everything.x",     // unknown components kind
        "$statusCode extra",            // trailing garbage
        "statusCode",                   // missing $
    ] {
        assert!(parse(bad).is_err(), "{bad} must not parse");
    }
}

#[test]
fn embedded_expressions_split() {
    let parts = parse_embedded("created {$response.body#/id} at {$statusCode}!");
    assert_eq!(parts.len(), 5);
    assert_eq!(parts[0], ExprPart::Text("created ".into()));
    assert_eq!(
        parts[1],
        ExprPart::Expr(Expr::Response {
            part: HttpPart::Body(Some(suspect_low::Pointer::parse("#/id").unwrap()))
        })
    );
    assert_eq!(parts[2], ExprPart::Text(" at ".into()));
    assert_eq!(parts[4], ExprPart::Text("!".into()));

    // invalid brace content stays literal text
    let parts = parse_embedded("keep {$not valid} here");
    assert!(parts.iter().all(|p| matches!(p, ExprPart::Text(_))));
}

struct MockCtx<'d> {
    status: i64,
    req_id: Option<&'d str>,
    pet_id: Option<&'d str>,
    walked: Option<&'d str>,
    body: Option<&'d LowDoc>,
}

impl<'d> RuntimeContext<'d> for MockCtx<'d> {
    fn method(&self) -> Option<&str> {
        Some("GET")
    }
    fn url(&self) -> Option<&str> {
        Some("https://api.example.com/pets/42")
    }
    fn status_code(&self) -> Option<i64> {
        Some(self.status)
    }
    fn header(&self, response: bool, name: &str) -> Option<&'d str> {
        if response && name == "X-Req-Id" {
            self.req_id
        } else {
            None
        }
    }
    fn path_param(&self, _response: bool, name: &str) -> Option<&'d str> {
        if name == "petId" { self.pet_id } else { None }
    }
    fn body(&self, response: bool) -> Option<suspect_low::NodeRef<'d>> {
        match (self.body, response) {
            (Some(d), true) => Some(d.root()),
            _ => None,
        }
    }
    fn output(&self, name: &str) -> Option<&'d str> {
        if name == "walked" { self.walked } else { None }
    }
}

#[test]
fn evaluator_over_mock_context() {
    let payload = LowDoc::parse(
        "mem://body.json".into(),
        Source::from_vec(br#"{"id": "pet-7", "tags": ["a"], "note": "a \"b\"\u0021"}"#.to_vec()),
    );
    let ctx = MockCtx {
        status: 201,
        req_id: Some("abc-123"),
        pet_id: Some("42"),
        walked: Some("yes"),
        body: Some(&payload),
    };

    let eval = |e| suspect_arazzo::evaluate(&e, &ctx);

    match eval(parse("$method").unwrap()).unwrap() {
        suspect_arazzo::Evaluated::Text(t) => assert_eq!(t, "GET"),
        other => panic!("expected text, got {other:?}"),
    }
    match eval(parse("$statusCode").unwrap()).unwrap() {
        suspect_arazzo::Evaluated::Text(t) => assert_eq!(t, "201"),
        other => panic!("expected text, got {other:?}"),
    }
    match eval(parse("$response.header.#X-Req-Id").unwrap()).unwrap() {
        suspect_arazzo::Evaluated::Text(t) => assert_eq!(t, "abc-123"),
        other => panic!("expected text, got {other:?}"),
    }
    match eval(parse("$response.body#/id").unwrap()).unwrap() {
        suspect_arazzo::Evaluated::Body(node) => {
            assert_eq!(node.as_str(), Some("pet-7"));
        }
        other => panic!("expected body node, got {other:?}"),
    }
    assert!(eval(parse("$outputs.nope").unwrap()).is_none());

    // unbraced $statusCode is literal text; braced expressions evaluate
    let rendered = render_embedded("status={$statusCode};id={$response.body#/id}", &ctx);
    assert_eq!(rendered, "status=201;id=pet-7");
    // JSON escapes are spelling, not content
    assert_eq!(render_embedded("{$response.body#/note}", &ctx), "a \"b\"!");
}

#[test]
fn validation_catches_structural_problems() {
    let bad = parse_doc(
        r#"
arazzo: '1.0.1'
info: {}
sourceDescriptions:
  - name: api
    url: ./x.yaml
  - name: api
    url: ./y.yaml
workflows:
  - workflowId: a
    steps:
      - stepId: s1
        successCriteria:
          - condition: not-an-expression
        onFailure:
          - name: f
            type: goto
            workflowId: missing-workflow
      - stepId: s1
        operationId: someOp
  - workflowId: a
    steps:
      - stepId: no-op-step
"#,
    );
    let arazzo = ArazzoDoc::new(&bad);
    let diags = validate_arazzo(&arazzo);
    let codes: Vec<_> = diags.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"arazzo-missing-info-title"), "{codes:?}");
    assert!(codes.contains(&"arazzo-duplicate-source-name"), "{codes:?}");
    assert!(codes.contains(&"arazzo-duplicate-workflow-id"), "{codes:?}");
    assert!(codes.contains(&"arazzo-duplicate-step-id"), "{codes:?}");
    assert!(codes.contains(&"arazzo-invalid-condition"), "{codes:?}");
    assert!(codes.contains(&"arazzo-goto-unknown-workflow"), "{codes:?}");
    assert!(
        codes.contains(&"arazzo-step-missing-operation"),
        "{codes:?}"
    );
}

#[test]
fn validation_passes_clean_document() {
    let doc = parse_doc(DOC);
    let arazzo = ArazzoDoc::new(&doc);
    let diags = validate_arazzo(&arazzo);
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.code != "arazzo-invalid-condition")
        .collect();
    assert!(errors.is_empty(), "clean doc produced: {errors:?}");
}

#[test]
fn output_cross_references_checked() {
    let bad = parse_doc(
        r#"
arazzo: '1.0.1'
info:
  title: t
sourceDescriptions:
  - name: api
    url: ./x.yaml
workflows:
  - workflowId: w1
    steps:
      - stepId: s1
        operationId: op
        outputs:
          real: $statusCode
  - workflowId: w2
    steps:
      - stepId: s2
        operationId: op2
        outputs:
          ghost: $workflows.w1.steps.s1.outputs.not-defined
          dead-wf: $workflows.nowhere.steps.s.outputs.x
"#,
    );
    let arazzo = ArazzoDoc::new(&bad);
    let codes: Vec<_> = validate_arazzo(&arazzo).iter().map(|d| d.code).collect();
    assert!(codes.contains(&"arazzo-output-unknown-name"), "{codes:?}");
    assert!(
        codes.contains(&"arazzo-output-unknown-workflow"),
        "{codes:?}"
    );
}

// ------------------------------------------------------------ Arazzo 1.1

const V11_HEADER: &str = "arazzo: 1.1.0\n$self: https://api.example.com/flows.arazzo.yaml\ninfo: {title: t, version: '1'}\nsourceDescriptions:\n  - {name: api, url: openapi.yaml, type: openapi}\n";

#[test]
fn arazzo_11_document_validates_clean() {
    let doc = parse_yaml(&format!(
        "{V11_HEADER}workflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n        operationId: listPets\n        successCriteria:\n          - condition: $statusCode == 200\n      - stepId: b\n        operationId: getPet\n        dependsOn: [a]\n        timeout: 5000\n"
    ));
    let parsed = suspect_arazzo::ArazzoDoc::new(&doc);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(
        codes.is_empty(),
        "a well-formed 1.1 document must validate clean: {codes:?}"
    );
    assert_eq!(
        parsed.self_uri(),
        Some("https://api.example.com/flows.arazzo.yaml")
    );
}

#[test]
fn arazzo_11_self_fragment_rejected() {
    let doc = parse_yaml(
        "arazzo: 1.1.0\n$self: https://api.example.com/flows.yaml#other\ninfo: {title: t, version: '1'}\nsourceDescriptions:\n  - {name: api, url: openapi.yaml, type: openapi}\nworkflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n        operationId: listPets\n",
    );
    let parsed = suspect_arazzo::ArazzoDoc::new(&doc);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(codes.contains(&"arazzo-self-fragment"), "{codes:?}");
}

#[test]
fn depends_on_unknown_or_later_steps_are_rejected() {
    let doc = parse_yaml(&format!(
        "{V11_HEADER}workflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n        operationId: listPets\n        dependsOn: [ghost, b]\n      - stepId: b\n        operationId: getPet\n"
    ));
    let parsed = suspect_arazzo::ArazzoDoc::new(&doc);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(
        codes.contains(&"arazzo-depends-on-unknown-step"),
        "{codes:?}"
    );
}

#[test]
fn forward_output_reference_requires_depends_on() {
    // Arazzo 1.1 5.8.5.2.5: sequential execution cannot satisfy a forward
    // reference; dependsOn declares the join.
    let without = parse_yaml(&format!(
        "{V11_HEADER}workflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n        operationId: listPets\n        parameters:\n          - {{name: q, in: query, value: '$steps.b.outputs.token'}}\n      - stepId: b\n        operationId: getPet\n"
    ));
    let parsed = suspect_arazzo::ArazzoDoc::new(&without);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(
        codes.contains(&"arazzo-forward-output-reference"),
        "{codes:?}"
    );

    let with = parse_yaml(&format!(
        "{V11_HEADER}workflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n        operationId: listPets\n        dependsOn: ['b']\n        parameters:\n          - {{name: q, in: query, value: '$steps.b.outputs.token'}}\n      - stepId: b\n        operationId: getPet\n"
    ));
    let parsed = suspect_arazzo::ArazzoDoc::new(&with);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(
        !codes.contains(&"arazzo-forward-output-reference"),
        "dependsOn legitimizes the join: {codes:?}"
    );
}

#[test]
fn selector_outputs_are_admission_diagnostics() {
    let doc = parse_yaml(&format!(
        "{V11_HEADER}workflows:\n  - workflowId: w\n    outputs:\n      picked:\n        type: jsonpath\n    steps:\n      - stepId: a\n        operationId: listPets\n"
    ));
    let parsed = suspect_arazzo::ArazzoDoc::new(&doc);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(
        codes.contains(&"arazzo-selector-output-unsupported"),
        "{codes:?}"
    );
}

#[test]
fn asyncapi_step_fields_are_validated() {
    let doc = parse_yaml(
        "arazzo: 1.1.0\ninfo: {title: t, version: '1'}\nsourceDescriptions:\n  - {name: bus, url: asyncapi.yaml, type: asyncapi}\n  - {name: api, url: openapi.yaml, type: openapi}\nworkflows:\n  - workflowId: w\n    steps:\n      - stepId: badSource\n        channelPath: '$sourceDescriptions.api.channels/orders'\n      - stepId: okSource\n        channelPath: '$sourceDescriptions.bus.channels/orders'\n        action: receive\n        correlationId: '$inputs.correlationId'\n      - stepId: httpWithAction\n        operationId: listPets\n        action: send\n",
    );
    let parsed = suspect_arazzo::ArazzoDoc::new(&doc);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(
        codes.contains(&"arazzo-channel-on-non-asyncapi-source"),
        "{codes:?}"
    );
    assert!(
        codes.contains(&"arazzo-async-fields-on-http-step"),
        "{codes:?}"
    );
    assert_eq!(
        parsed
            .source_descriptions()
            .iter()
            .find(|s| s.name == "bus")
            .map(|s| s.kind),
        Some(SourceType::AsyncApi)
    );
}

#[test]
fn multiple_step_targets_and_bad_timeout_are_rejected() {
    let doc = parse_yaml(&format!(
        "{V11_HEADER}workflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n        operationId: listPets\n        operationPath: '$sourceDescriptions.api#/paths/~1pets/get'\n        timeout: -5\n"
    ));
    let parsed = suspect_arazzo::ArazzoDoc::new(&doc);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(codes.contains(&"arazzo-step-multiple-targets"), "{codes:?}");
    assert!(codes.contains(&"arazzo-invalid-timeout"), "{codes:?}");
}

#[test]
fn unknown_arazzo_major_is_rejected() {
    let doc = parse_yaml(
        "arazzo: 2.0.0\ninfo: {title: t, version: '1'}\nsourceDescriptions:\n  - {name: api, url: openapi.yaml}\nworkflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n        operationId: listPets\n",
    );
    let parsed = suspect_arazzo::ArazzoDoc::new(&doc);
    let codes: Vec<&str> = validate_arazzo(&parsed).iter().map(|d| d.code).collect();
    assert!(codes.contains(&"arazzo-unsupported-version"), "{codes:?}");
}

// ------------------------------------------------- Arazzo 1.1 message steps

#[test]
fn message_payload_expressions_parse() {
    let payload = suspect_arazzo::parse("$message.payload").unwrap();
    assert_eq!(
        payload,
        suspect_arazzo::Expr::Message {
            part: HttpPart::Body(None)
        }
    );
    let pointer = suspect_arazzo::parse("$message.payload#/id").unwrap();
    let suspect_arazzo::Expr::Message { part } = pointer else {
        panic!("expected a message payload expression");
    };
    assert!(matches!(part, HttpPart::Body(Some(_))));
    assert_eq!(
        suspect_arazzo::parse("$message.correlationId").unwrap(),
        suspect_arazzo::Expr::CorrelationId
    );
    assert!(matches!(
        suspect_arazzo::parse("$message.headers.X-Trace").unwrap(),
        suspect_arazzo::Expr::MessageHeader { .. }
    ));
    assert!(suspect_arazzo::parse("$message.nonsense").is_err());
}

/// Codes for a two-workflow document: `w` (steps `a`, `b`) where step `b`
/// declares `dependsOn: [<dep>]`, and `seed` (step `make`) whose own
/// workflow-level `dependsOn` is `<seed_deps>`.
fn step_dependency_codes(dep: &str, seed_deps: &str) -> Vec<&'static str> {
    let doc = parse_yaml(&format!(
        "{V11_HEADER}workflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n        operationId: listPets\n      - stepId: b\n        operationId: getPet\n        dependsOn: ['{dep}']\n  - workflowId: seed\n    dependsOn: [{seed_deps}]\n    steps:\n      - stepId: make\n        operationId: listPets\n"
    ));
    let parsed = suspect_arazzo::ArazzoDoc::new(&doc);
    validate_arazzo(&parsed).iter().map(|d| d.code).collect()
}

/// Arazzo 1.1 Step Object `dependsOn`: `$workflows.<workflowId>.steps.<stepId>`
/// is the spec's reference form; it is not a `.outputs.` runtime
/// expression and must not be rejected as one.
#[test]
fn qualified_step_depends_on_validates() {
    assert_eq!(
        step_dependency_codes("$workflows.w.steps.a", ""),
        Vec::<&str>::new()
    );
    assert_eq!(
        step_dependency_codes("$workflows.seed.steps.make", ""),
        Vec::<&str>::new()
    );
    assert_eq!(
        step_dependency_codes("$sourceDescriptions.api.other.steps.s", ""),
        Vec::<&str>::new()
    );
}

#[test]
fn qualified_step_depends_on_must_resolve() {
    // The current workflow, qualified, follows the bare-id rule.
    assert!(
        step_dependency_codes("$workflows.w.steps.b", "")
            .contains(&"arazzo-depends-on-unknown-step")
    );
    assert!(
        step_dependency_codes("$workflows.w.steps.ghost", "")
            .contains(&"arazzo-depends-on-unknown-step")
    );
    assert!(
        step_dependency_codes("$workflows.seed.steps.ghost", "")
            .contains(&"arazzo-depends-on-unknown-step")
    );
    assert!(
        step_dependency_codes("$workflows.nowhere.steps.make", "")
            .contains(&"arazzo-depends-on-unknown-workflow")
    );
    assert!(
        step_dependency_codes("$workflows.seed.make", "").contains(&"arazzo-invalid-depends-on")
    );
    assert!(
        step_dependency_codes("$workflows.seed.steps.make.outputs.x", "")
            .contains(&"arazzo-invalid-depends-on")
    );
}

/// A cross-workflow step dependency orders the two workflows, so it closes
/// a cycle with a workflow-level `dependsOn` pointing back.
#[test]
fn cross_workflow_step_depends_on_participates_in_cycles() {
    assert!(
        step_dependency_codes("$workflows.seed.steps.make", "w")
            .contains(&"arazzo-depends-on-cycle")
    );
    assert!(!step_dependency_codes("a", "w").contains(&"arazzo-depends-on-cycle"));
}

#[test]
fn step_dependency_entries_classify() {
    use suspect_arazzo::StepDependency;
    assert_eq!(StepDependency::parse("auth"), StepDependency::Local("auth"));
    assert_eq!(
        StepDependency::parse("$workflows.place-order.steps.pay_1"),
        StepDependency::Workflow {
            workflow: "place-order",
            step: "pay_1"
        }
    );
    assert_eq!(
        StepDependency::parse("$sourceDescriptions.shared.login.steps.token"),
        StepDependency::Source {
            source: "shared",
            workflow: "login",
            step: "token"
        }
    );
    for bad in [
        "$workflows.w",
        "$workflows.w.steps.",
        "$workflows..steps.a",
        "$workflows.w.steps.a.outputs.x",
        "$sourceDescriptions.shared.login",
        "$steps.a",
    ] {
        assert_eq!(
            StepDependency::parse(bad),
            StepDependency::Invalid(bad),
            "{bad}"
        );
    }
}

/// A typed criterion's `condition` is a JSONPath query or a regular
/// expression over its `context`, not a runtime expression; and a `simple`
/// condition may combine comparisons.
#[test]
fn typed_and_compound_criteria_are_valid_conditions() {
    let doc = parse_doc(
        r#"
arazzo: 1.0.1
info: {title: t, version: '1'}
sourceDescriptions:
  - {name: api, url: api.yaml, type: openapi}
workflows:
  - workflowId: w
    steps:
      - stepId: s
        operationId: listPets
        successCriteria:
          - context: $response.body
            condition: $.items[?@.id]
            type: jsonpath
          - context: $response.body
            condition: $[?count(@.pets) > 0]
            type: jsonpath
          - context: $statusCode
            condition: '^200$'
            type: regex
          - condition: $statusCode == 200 || $statusCode == 201
          - condition: $statusCode >= 200 && $statusCode < 300
          - condition: '!($response.body#/state == ''failed'')'
          - condition: $response.header.Content-Type == 'application/json'
"#,
    );
    let diags = validate_arazzo(&ArazzoDoc::new(&doc));
    let conditions: Vec<_> = diags
        .iter()
        .filter(|d| d.code == "arazzo-invalid-condition")
        .collect();
    assert!(conditions.is_empty(), "{conditions:#?}");
}

#[test]
fn a_malformed_jsonpath_criterion_is_an_invalid_condition() {
    let doc = parse_doc(
        r#"
arazzo: 1.0.1
info: {title: t, version: '1'}
sourceDescriptions:
  - {name: api, url: api.yaml, type: openapi}
workflows:
  - workflowId: w
    steps:
      - stepId: s
        operationId: listPets
        successCriteria:
          - context: $response.body
            condition: '$.items['
            type: jsonpath
"#,
    );
    let diags = validate_arazzo(&ArazzoDoc::new(&doc));
    let conditions: Vec<_> = diags
        .iter()
        .filter(|d| d.code == "arazzo-invalid-condition")
        .collect();
    assert_eq!(conditions.len(), 1, "{diags:#?}");
    assert!(
        conditions[0].message.contains("JSONPath"),
        "{}",
        conditions[0].message
    );
}

/// A Reusable Object in an action list names its action elsewhere; it has
/// no `type` of its own to be missing.
#[test]
fn a_reusable_action_reference_is_not_an_action_without_a_type() {
    let doc = parse_doc(
        r#"
arazzo: 1.0.1
info: {title: t, version: '1'}
sourceDescriptions:
  - {name: api, url: api.yaml, type: openapi}
workflows:
  - workflowId: w
    steps:
      - stepId: s
        operationId: listPets
        onFailure:
          - reference: $components.failureActions.again
          - {name: untyped}
components:
  failureActions:
    again: {name: again, type: retry, retryAfter: 1, retryLimit: 2}
"#,
    );
    let diags = validate_arazzo(&ArazzoDoc::new(&doc));
    let missing: Vec<_> = diags
        .iter()
        .filter(|d| d.code == "arazzo-action-missing-type")
        .collect();
    assert_eq!(
        missing.len(),
        1,
        "only the action that really has no type is reported: {diags:#?}"
    );
}

#[test]
fn subworkflow_step_validation_and_cycles() {
    let valid = parse_yaml(
        "arazzo: 1.0.1\ninfo: {title: t, version: '1'}\nsourceDescriptions:\n  - {name: api, url: openapi.yaml}\nworkflows:\n  - workflowId: auth\n    steps:\n      - stepId: login\n        operationId: login\n  - workflowId: main\n    steps:\n      - stepId: do-auth\n        workflowId: auth\n",
    );
    let parsed = ArazzoDoc::new(&valid);
    assert!(validate_arazzo(&parsed).is_empty());

    let missing = parse_yaml(
        "arazzo: 1.0.1\ninfo: {title: t, version: '1'}\nsourceDescriptions:\n  - {name: api, url: openapi.yaml}\nworkflows:\n  - workflowId: main\n    steps:\n      - stepId: do-auth\n        workflowId: ghost\n",
    );
    let codes: Vec<&str> = validate_arazzo(&ArazzoDoc::new(&missing))
        .iter()
        .map(|d| d.code)
        .collect();
    assert!(codes.contains(&"arazzo-step-unknown-workflow"), "{codes:?}");

    let cycle = parse_yaml(
        "arazzo: 1.0.1\ninfo: {title: t, version: '1'}\nsourceDescriptions:\n  - {name: api, url: openapi.yaml}\nworkflows:\n  - workflowId: a\n    steps:\n      - stepId: call-b\n        workflowId: b\n  - workflowId: b\n    steps:\n      - stepId: call-a\n        workflowId: a\n",
    );
    let codes: Vec<&str> = validate_arazzo(&ArazzoDoc::new(&cycle))
        .iter()
        .map(|d| d.code)
        .collect();
    assert!(codes.contains(&"arazzo-workflow-call-cycle"), "{codes:?}");
}

#[test]
fn reusable_component_refs_are_validated() {
    let doc = parse_yaml(
        "arazzo: 1.0.1\ninfo: {title: t, version: '1'}\nsourceDescriptions:\n  - {name: api, url: openapi.yaml}\ncomponents:\n  parameters:\n    pageLimit:\n      name: limit\n      in: query\n      value: 10\nworkflows:\n  - workflowId: main\n    steps:\n      - stepId: s1\n        operationId: listPets\n        parameters:\n          - reference: $components.parameters.pageLimit\n          - reference: $components.parameters.missing\n        onFailure:\n          - reference: $components.failureActions.nope\n",
    );
    let codes: Vec<&str> = validate_arazzo(&ArazzoDoc::new(&doc))
        .iter()
        .map(|d| d.code)
        .collect();
    assert_eq!(
        codes
            .iter()
            .filter(|c| **c == "arazzo-unknown-component-ref")
            .count(),
        2,
        "{codes:?}"
    );
}

/// Diagnostics of one code for a workflow with the single step `step`.
fn step_diagnostics(step: &str, code: &str) -> Vec<String> {
    let doc = parse_yaml(&format!(
        "{V11_HEADER}workflows:\n  - workflowId: w\n    steps:\n      - stepId: a\n{step}"
    ));
    validate_arazzo(&suspect_arazzo::ArazzoDoc::new(&doc))
        .iter()
        .filter(|d| d.code == code)
        .map(|d| d.message.clone())
        .collect()
}

/// The specification writes an `operationPath` as
/// `{$sourceDescriptions.<name>.url}#/paths/~1pets/get`; the braces are
/// part of the form, not a mistake.
#[test]
fn an_operation_path_in_the_specifications_own_form_is_valid() {
    for path in [
        "'{$sourceDescriptions.api.url}#/paths/~1pets/get'",
        "$sourceDescriptions.api.url#/paths/~1pets~1{petId}/delete",
        "$sourceDescriptions.api#/paths/~1pets/get",
    ] {
        let found = step_diagnostics(
            &format!("        operationPath: {path}\n"),
            "arazzo-invalid-operation-path",
        );
        assert!(found.is_empty(), "{path}: {found:?}");
    }
}

#[test]
fn an_operation_path_that_names_no_operation_is_invalid() {
    for (path, needle) in [
        (
            "'{$sourceDescriptions.api.url}#/paths'",
            "point at an operation",
        ),
        (
            "'{$sourceDescriptions.api.url}#/paths/~1pets'",
            "point at an operation",
        ),
        (
            "'{$sourceDescriptions.api.url}#/paths/~1pets/fetch'",
            "point at an operation",
        ),
        ("'{sourceDescriptions.api.url}#/paths/~1pets/get'", "`$`"),
        (
            "'{$sourceDescriptions.}#/paths/~1pets/get'",
            "source expression",
        ),
    ] {
        let found = step_diagnostics(
            &format!("        operationPath: {path}\n"),
            "arazzo-invalid-operation-path",
        );
        assert_eq!(found.len(), 1, "{path}: {found:?}");
        assert!(found[0].contains(needle), "{path}: {found:?}");
    }
}

/// A pattern match is a condition the runner evaluates, in either
/// spelling, and its pattern is not split at the operators it contains.
#[test]
fn a_pattern_match_is_a_valid_condition() {
    for condition in [
        "$response.body /= /abc/",
        "$response.body /= /(a|b)c/",
        "$response.body#/name =~ /^(a||b)$/",
        "'{$statusCode} /= /^2../'",
    ] {
        let found = step_diagnostics(
            &format!(
                "        operationId: listPets\n        successCriteria:\n          - condition: {condition}\n"
            ),
            "arazzo-invalid-condition",
        );
        assert!(found.is_empty(), "{condition}: {found:?}");
    }
}
