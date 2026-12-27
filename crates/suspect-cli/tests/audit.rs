//! `suspect traffic audit`: what recorded bodies prove about each field, and
//! the corrections the command suggests.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use suspect_cli::commands::audit::{Audit, AuditFinding, Kind, audit};

const SPEC: &str = r#"
openapi: 3.1.1
info: { title: Media, version: "1" }
paths:
  /items:
    get:
      operationId: listItems
      responses:
        "200":
          description: ok
          content:
            application/json:
              schema:
                type: object
                required: [items]
                properties:
                  items: { type: array, items: { $ref: '#/components/schemas/Item' } }
  /never:
    get:
      operationId: never
      responses:
        "200":
          description: ok
          content:
            application/json:
              schema: { type: object, properties: { unused: { type: string } } }
components:
  schemas:
    Flag: { type: integer, enum: [0, 1] }
    Item:
      type: object
      required: [id, key, rating, kind]
      properties:
        id: { type: integer, description: Identifier. }
        key: { type: string }
        rating: { type: number }
        kind: { type: string, enum: [video, audio] }
        hidden: { type: boolean }
        label: { type: string, format: uuid }
        flag: { $ref: '#/components/schemas/Flag' }
        guid: { type: string, pattern: '^(imdb|tmdb)://' }
"#;

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new(spec: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("api.yaml"), spec).unwrap();
        Self { dir }
    }

    fn spec(&self) -> PathBuf {
        self.dir.path().join("api.yaml")
    }

    fn cassette(&self, exchanges: &[(&str, &str, String)]) -> PathBuf {
        let path = self.dir.path().join("rec.scj");
        let mut lines = vec![
            json!({"format": "suspect-cassette", "version": 1, "recorded_at_ms": 0, "source": "t"})
                .to_string(),
        ];
        for (id, (url, content_type, body)) in exchanges.iter().enumerate() {
            lines.push(
                json!({
                    "id": id, "method": "GET", "url": format!("http://h{url}"), "status": 200,
                    "request_headers": [], "response_headers": [["content-type", content_type]],
                    "request_body": {"encoding": "utf8", "content": "", "sha256": ""},
                    "response_body": {"encoding": "utf8", "content": body, "sha256": ""},
                })
                .to_string(),
            );
        }
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        path
    }

    fn items(&self, items: &[Value]) -> PathBuf {
        self.cassette(&[(
            "/items",
            "application/json",
            json!({ "items": items }).to_string(),
        )])
    }

    fn audit(&self, items: &[Value]) -> Audit {
        audit(&self.spec(), &[self.items(items)], 20).unwrap()
    }
}

/// Thirty items that satisfy the spec, each changed by `edit`.
fn items(edit: impl Fn(usize, &mut serde_json::Map<String, Value>)) -> Vec<Value> {
    (0..30)
        .map(|index| {
            let kind = if index % 3 == 0 { "audio" } else { "video" };
            let mut item = json!({"id": index, "key": "/k", "rating": 1.5, "kind": kind});
            edit(index, item.as_object_mut().unwrap());
            item
        })
        .collect()
}

fn finding<'a>(audit: &'a Audit, kind: Kind, field: &str) -> &'a AuditFinding {
    audit
        .report
        .findings
        .iter()
        .find(|finding| finding.kind == kind && finding.field == field)
        .unwrap_or_else(|| panic!("no {kind:?} for {field}: {:#?}", audit.report.findings))
}

fn overlay_yaml(audit: &Audit) -> String {
    audit.overlay.as_ref().expect("suggestions").to_yaml()
}

#[test]
fn conforming_traffic_has_no_findings_and_measures_coverage() {
    let fixture = Fixture::new(SPEC);
    let audit = fixture.audit(&items(|_, _| {}));
    assert!(audit.report.findings.is_empty(), "{:?}", audit.report);
    assert!(audit.overlay.is_none());
    let coverage = &audit.report.coverage;
    assert_eq!((coverage.operations, coverage.operations_seen), (2, 1));
    // `items`, `unused` and the eight fields of Item.
    assert_eq!((coverage.fields, coverage.fields_seen), (10, 5));
    assert_eq!(coverage.fields_described, 1);
}

#[test]
fn a_field_that_depends_on_another_is_split_not_loosened() {
    let fixture = Fixture::new(SPEC);
    let audit = fixture.audit(&items(|_, item| {
        if item["kind"] == "video" {
            item.remove("key");
        }
    }));
    let missing = finding(&audit, Kind::RequiredMissing, "Item.key");
    assert_eq!((missing.count, missing.total), (20, 30));
    assert!(
        missing
            .message
            .contains("always there when `kind` is `audio`, never when it is `video`"),
        "{}",
        missing.message
    );
    assert!(missing.advice.contains("Split the schema by `kind`"));
    assert!(audit.overlay.is_none(), "a split is a person's decision");
    // The finding points at the name in `required`.
    let line = SPEC.lines().nth(missing.line as usize - 1).unwrap();
    assert!(line.contains("required: [id, key, rating, kind]"), "{line}");
    assert_eq!(missing.file, fixture.spec().display().to_string());
}

#[test]
fn an_unexplained_gap_suggests_making_the_field_optional() {
    let fixture = Fixture::new(SPEC);
    let gap = items(|index, item| {
        if [1, 3, 4, 11, 12].contains(&index) {
            item.remove("rating");
        }
    });
    let audit = fixture.audit(&gap);
    let missing = finding(&audit, Kind::RequiredMissing, "Item.rating");
    assert_eq!((missing.count, missing.total), (5, 30));
    let yaml = overlay_yaml(&audit);
    assert!(yaml.contains("required[?@ == 'rating']"), "{yaml}");
    assert!(yaml.contains("missing in 5 of 30 objects"), "{yaml}");
}

#[test]
fn few_samples_contradict_but_suggest_nothing() {
    let fixture = Fixture::new(SPEC);
    let audit = fixture.audit(&[
        json!({"id": 1, "key": "/k", "kind": "audio"}),
        json!({"id": 1, "key": "/k", "kind": "audio", "rating": 1}),
    ]);
    let missing = finding(&audit, Kind::RequiredMissing, "Item.rating");
    assert!(
        missing.advice.contains("Record more traffic"),
        "{missing:?}"
    );
    assert!(audit.overlay.is_none());
}

#[test]
fn applying_the_suggestions_settles_every_finding_they_cover() {
    let fixture = Fixture::new(SPEC);
    let items = items(|index, item| {
        item.insert("hidden".into(), json!(index % 2));
        item.insert("label".into(), json!(7));
        item.insert("flag".into(), json!(index % 2));
        item.insert(
            "extra".into(),
            json!({"deep": [{"n": 1.5}, {"n": 2, "t": null}]}),
        );
        if index % 4 == 0 {
            item.insert("kind".into(), json!("clip"));
        }
    });
    let first = fixture.audit(&items);
    assert_eq!(
        finding(&first, Kind::WrongType, "Item.hidden").message,
        "declared boolean, but was integer in 30 of 30 values"
    );
    finding(&first, Kind::WrongType, "Item.label");
    let unlisted = finding(&first, Kind::UnlistedValue, "Item.kind");
    assert!(unlisted.message.contains("`\"clip\"` (in 8 of 30 values)"));
    assert!(!finding(&first, Kind::UndocumentedField, "Item.extra").contradicts);

    let overlay_path = fixture.dir.path().join("fix.yaml");
    std::fs::write(&overlay_path, overlay_yaml(&first)).unwrap();
    let applied = suspect_cli::commands::overlay::apply_docs(&overlay_path, &fixture.spec())
        .expect("suggestions apply");
    let fixed = applied.output.to_yaml();
    std::fs::write(fixture.spec(), &fixed).unwrap();

    let second = fixture.audit(&items);
    assert!(
        second.report.findings.is_empty(),
        "{:#?}\n{fixed}",
        second.report.findings
    );
    assert!(
        !fixed.contains("uuid"),
        "the string format went with the type"
    );
}

#[test]
fn a_type_that_was_sometimes_right_stays() {
    let fixture = Fixture::new(SPEC);
    let mut mixed = items(|_, item| {
        item.insert("hidden".into(), json!(true));
    });
    mixed.extend(items(|_, item| {
        item.insert("hidden".into(), json!(1));
    }));
    let audit = fixture.audit(&mixed);
    finding(&audit, Kind::WrongType, "Item.hidden");
    let yaml = overlay_yaml(&audit);
    assert!(
        yaml.contains("- boolean") && yaml.contains("- integer"),
        "{yaml}"
    );
}

#[test]
fn value_rules_are_checked_and_values_stay_out_of_the_report() {
    let fixture = Fixture::new(SPEC);
    let audit = fixture.audit(&items(|_, item| {
        item.insert("guid".into(), json!("private://value"));
    }));
    let broken = finding(&audit, Kind::BrokenRule, "Item.guid");
    assert_eq!((broken.count, broken.total), (30, 30));
    let json = serde_json::to_string(&audit.report).unwrap();
    assert!(!json.contains("private"), "{json}");
}

#[test]
fn redacted_values_prove_nothing() {
    let fixture = Fixture::new(SPEC);
    let audit = fixture.audit(&items(|_, item| {
        item.insert("id".into(), json!("[redacted]"));
    }));
    assert!(
        audit.report.findings.is_empty(),
        "{:?}",
        audit.report.findings
    );
}

#[test]
fn unions_follow_the_branch_a_value_was_written_for() {
    let fixture = Fixture::new(
        r#"
openapi: 3.0.3
info: { title: Shapes, version: "1" }
paths:
  /items:
    get:
      responses:
        "200":
          description: ok
          content:
            application/json:
              schema:
                type: object
                properties:
                  items: { type: array, items: { $ref: '#/components/schemas/Shape' } }
components:
  schemas:
    Shape:
      oneOf:
        - $ref: '#/components/schemas/Circle'
        - $ref: '#/components/schemas/Square'
      discriminator:
        propertyName: form
        mapping: { round: '#/components/schemas/Circle' }
    Circle:
      type: object
      required: [form, radius]
      properties: { form: { type: string }, radius: { type: number, nullable: true } }
    Square:
      type: object
      required: [form, side]
      properties: { form: { type: string }, side: { type: number } }
"#,
    );
    let mut shapes = Vec::new();
    for _ in 0..25 {
        shapes.push(json!({"form": "round", "radius": null}));
        shapes.push(json!({"form": "Square", "side": null}));
        shapes.push(json!({"form": "Square"}));
    }
    let audit = fixture.audit(&shapes);
    let fields: Vec<(Kind, &str)> = audit
        .report
        .findings
        .iter()
        .map(|finding| (finding.kind, finding.field.as_str()))
        .collect();
    assert_eq!(
        fields,
        [
            (Kind::RequiredMissing, "Square.side"),
            (Kind::WrongType, "Square.side"),
        ]
    );
    // OpenAPI 3.0 has no type lists: `null` becomes `nullable`.
    let shape = finding(&audit, Kind::WrongType, "Square.side");
    assert_eq!(
        shape.message,
        "declared number, but was null in 25 of 25 values"
    );
}

#[test]
fn schemas_in_other_files_are_audited_where_they_are_written() {
    let fixture = Fixture::new(
        r#"
openapi: 3.1.0
info: { title: Split, version: "1" }
paths:
  /items:
    get:
      responses:
        "200":
          description: ok
          content:
            application/json:
              schema: { $ref: './shared.yaml#/components/schemas/List' }
"#,
    );
    std::fs::write(
        fixture.dir.path().join("shared.yaml"),
        r#"
components:
  schemas:
    List:
      type: object
      properties: { items: { type: array, items: { $ref: '#/components/schemas/Row' } } }
    Row: { type: object, required: [id], properties: { id: { type: string } } }
"#,
    )
    .unwrap();
    let audit = fixture.audit(&items(|_, item| {
        item.clear();
    }));
    let missing = finding(&audit, Kind::RequiredMissing, "Row.id");
    assert!(missing.file.ends_with("shared.yaml"), "{}", missing.file);
    // The overlay acts on the entry document, which has nothing to change.
    assert!(audit.overlay.is_none());
}

#[test]
fn responses_that_cannot_be_audited_are_counted_by_reason() {
    let fixture = Fixture::new(SPEC);
    let cassette = fixture.cassette(&[
        ("/items", "text/xml", "<x/>".to_owned()),
        ("/items", "application/json", "{".to_owned()),
        ("/elsewhere", "application/json", "{}".to_owned()),
    ]);
    let audit = audit(&fixture.spec(), std::slice::from_ref(&cassette), 20).unwrap();
    assert_eq!(audit.report.coverage.responses, 0);
    assert_eq!(audit.report.coverage.skipped.len(), 3);

    let exit = |check: bool| run(&fixture.spec(), &cassette, check);
    assert_eq!(exit(false), 0);
    assert_eq!(exit(true), 1, "an empty audit is not a pass");
}

fn run(spec: &Path, cassette: &Path, check: bool) -> i32 {
    suspect_cli::commands::audit::run(
        spec,
        &[cassette.to_path_buf()],
        20,
        None,
        check,
        suspect_cli::FindingsFormat::Text,
    )
    .unwrap()
}

#[test]
fn a_rare_or_confined_type_does_not_widen_the_schema() {
    let fixture = Fixture::new(SPEC);
    let audit = fixture.audit(&items(|index, item| {
        if index == 7 {
            item.insert("id".into(), json!("7"));
        }
    }));
    let rare = finding(&audit, Kind::WrongType, "Item.id");
    assert_eq!((rare.count, rare.total), (1, 30));
    assert!(rare.advice.contains("rare"), "{}", rare.advice);
    assert!(audit.overlay.is_none());
}

#[test]
fn a_gap_that_is_only_partly_explained_says_which_part() {
    let fixture = Fixture::new(SPEC);
    // Never on video; on audio only every other time.
    let audit = fixture.audit(&items(|index, item| {
        if item["kind"] == "video" || index % 2 == 0 {
            item.remove("key");
        }
    }));
    let missing = finding(&audit, Kind::RequiredMissing, "Item.key");
    assert!(
        missing
            .message
            .contains("never when `kind` is `video`, in 5 of 10 when `kind` is `audio`"),
        "{}",
        missing.message
    );
    assert!(audit.overlay.is_none());
}
