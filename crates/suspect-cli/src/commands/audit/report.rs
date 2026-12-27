//! Turns evidence into findings: where the traffic contradicts the spec, what
//! the spec leaves out, and what nothing has tested yet.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::observe::{Evidence, Example, Extra, Field, Signal, Split};
use super::schema::{LocId, Schemas, Type};
use crate::{Finding, Severity};

/// What a finding is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A required field was missing.
    RequiredMissing,
    /// A value had a type the schema does not admit.
    WrongType,
    /// A value was not in the `enum`.
    UnlistedValue,
    /// A value broke a rule such as `pattern` or `minimum`.
    BrokenRule,
    /// A field the schema rules out was sent.
    ForbiddenField,
    /// A field the spec does not describe was sent.
    UndocumentedField,
}

impl Kind {
    const fn code(self) -> &'static str {
        match self {
            Self::RequiredMissing => "audit-required-missing",
            Self::WrongType => "audit-wrong-type",
            Self::UnlistedValue => "audit-unlisted-value",
            Self::BrokenRule => "audit-broken-rule",
            Self::ForbiddenField => "audit-forbidden-field",
            Self::UndocumentedField => "audit-undocumented-field",
        }
    }

    /// Whether the traffic proves the spec wrong, rather than incomplete.
    const fn contradicts(self) -> bool {
        !matches!(self, Self::UndocumentedField)
    }
}

/// One place where the spec and the traffic differ.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AuditFinding {
    /// What differs.
    pub kind: Kind,
    /// Whether the traffic contradicts the spec, not just adds to it.
    pub contradicts: bool,
    /// The field, as `Schema.field`.
    pub field: String,
    /// What was found, with counts.
    pub message: String,
    /// What to change.
    pub advice: String,
    /// The document to change.
    pub file: String,
    /// JSON pointer of the schema to change.
    pub pointer: String,
    /// 1-based line.
    pub line: u32,
    /// 1-based column.
    pub col: u32,
    /// How many times it happened.
    pub count: u64,
    /// How many times it could have.
    pub total: u64,
    /// Where it was first seen.
    pub example: Example,
    /// The change the suggested overlay makes, when one is safe to propose.
    #[serde(skip)]
    pub fix: Option<Fix>,
}

/// A change to one schema.
#[derive(Debug, Clone)]
pub enum Fix {
    /// Describe a field that is missing from the spec.
    AddProperty(LocId, String, Box<super::observe::Inferred>),
    /// Drop a name from `required`.
    DropRequired(LocId, String),
    /// Declare these types instead.
    SetTypes(LocId, Vec<Type>),
    /// Add these values, given as JSON, to the `enum`.
    AddValues(LocId, Vec<String>),
}

/// How much of the description the traffic covered.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Coverage {
    /// Operations the spec declares.
    pub operations: usize,
    /// Operations with at least one audited response.
    pub operations_seen: usize,
    /// Response bodies held to a schema.
    pub responses: usize,
    /// Response bodies that could not be audited, by reason.
    pub skipped: BTreeMap<String, usize>,
    /// Fields the response schemas declare.
    pub fields: usize,
    /// Fields that were present at least once.
    pub fields_seen: usize,
    /// Fields that have a description.
    pub fields_described: usize,
}

/// A field with nothing wrong, listed for coverage and tightening.
#[derive(Debug, Clone, serde::Serialize)]
pub struct FieldEvidence {
    /// The field, as `Schema.field`.
    pub field: String,
    /// JSON pointer of the field's schema.
    pub pointer: String,
    /// Whether the spec requires it.
    pub required: bool,
    /// Whether it has a description.
    pub described: bool,
    /// Objects that carried it.
    pub present: u64,
    /// Objects that could have.
    pub total: u64,
    /// Values seen, by JSON type.
    pub types: BTreeMap<Type, u64>,
}

/// The whole audit.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AuditReport {
    /// What was covered.
    pub coverage: Coverage,
    /// Where spec and traffic differ, contradictions first.
    pub findings: Vec<AuditFinding>,
    /// Optional fields that were present every time, often enough to notice.
    pub always_present: Vec<String>,
    /// References that could not be followed; what they describe was not
    /// audited.
    pub unresolved: Vec<String>,
    /// Every declared field and what the traffic showed about it.
    pub fields: Vec<FieldEvidence>,
}

impl AuditReport {
    /// Findings that prove the spec wrong.
    #[must_use]
    pub fn contradictions(&self) -> usize {
        self.findings.iter().filter(|f| f.contradicts).count()
    }
}

/// `1 object`, `2 objects`
fn plural(count: u64, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// `a`, `a or b`, `a, b or c`
fn any_of<T: AsRef<str>>(items: &[T]) -> String {
    match items {
        [] => String::new(),
        [only] => only.as_ref().to_owned(),
        [init @ .., last] => {
            let init: Vec<&str> = init.iter().map(AsRef::as_ref).collect();
            format!("{} or {}", init.join(", "), last.as_ref())
        }
    }
}

fn type_names(types: impl IntoIterator<Item = Type>) -> String {
    let names: Vec<&str> = types.into_iter().map(Type::name).collect();
    any_of(&names)
}

fn describe_split(split: &Split) -> (String, String) {
    let list = |values: &[String]| {
        const SHOWN: usize = 4;
        let mut shown: Vec<String> = values
            .iter()
            .take(SHOWN)
            .map(|value| format!("`{value}`"))
            .collect();
        if values.len() > SHOWN {
            shown.push(format!("{} others", values.len() - SHOWN));
        }
        any_of(&shown)
    };
    if !split.mixed.is_empty() {
        return describe_partial(split, list);
    }
    let (with, without) = (list(&split.with), list(&split.without));
    match &split.signal {
        Signal::Carries(name) => {
            let state = if split.with.iter().any(|value| value == "true") {
                "with"
            } else {
                "without"
            };
            (
                format!("there exactly on objects {state} `{name}`"),
                "These look like two kinds of object. Describe them separately and keep the field required in one.".to_owned(),
            )
        }
        Signal::Sibling(name) => (
            format!("always there when `{name}` is {with}, never when it is {without}"),
            format!("Split the schema by `{name}` and keep the field required where it always appears."),
        ),
        Signal::UsedAs => (
            format!("always there in {with}, never in {without}"),
            "Describe the two uses with separate schemas and keep the field required in one.".to_owned(),
        ),
        Signal::Operation => (
            format!("always there from {with}, never from {without}"),
            "Give those operations separate schemas, or check whether the server means to leave it out.".to_owned(),
        ),
    }
}

/// Describes a signal that settles most objects and leaves some open.
fn describe_partial(split: &Split, list: impl Fn(&[String]) -> String) -> (String, String) {
    let subject = match &split.signal {
        Signal::Sibling(name) => format!("when `{name}` is "),
        Signal::Carries(name) => format!("when `{name}` is present: "),
        Signal::UsedAs => "in ".to_owned(),
        Signal::Operation => "from ".to_owned(),
    };
    let mut parts = Vec::new();
    if !split.with.is_empty() {
        parts.push(format!("always there {subject}{}", list(&split.with)));
    }
    if !split.without.is_empty() {
        parts.push(format!("never {subject}{}", list(&split.without)));
    }
    for (value, presence) in split.mixed.iter().take(3) {
        parts.push(format!(
            "in {} of {} {subject}`{value}`",
            presence.present, presence.total
        ));
    }
    (
        parts.join(", "),
        "Separate the uses that are settled, then look at what is left before making it optional."
            .to_owned(),
    )
}

/// Builds the report. `min_samples` is how many objects it takes before a
/// pattern in the traffic is worth acting on.
pub fn build(
    schemas: &mut Schemas,
    evidence: &Evidence,
    roots: &[LocId],
    mut coverage: Coverage,
    min_samples: u64,
) -> AuditReport {
    let declared = schemas.fields(roots);
    let mut findings = Vec::new();
    let mut always_present = Vec::new();
    let mut fields = Vec::new();

    for ((owner, name), schema) in &declared {
        let empty = Field::default();
        let field = evidence
            .fields
            .get(&(*owner, name.clone()))
            .unwrap_or(&empty);
        let described = schemas.described(*schema);
        let presence = field.presence;
        coverage.fields += 1;
        coverage.fields_seen += usize::from(presence.present > 0);
        coverage.fields_described += usize::from(described);
        if !field.required && presence.total >= min_samples && presence.present == presence.total {
            always_present.push(schemas.name(*schema));
        }
        fields.push(FieldEvidence {
            field: schemas.name(*schema),
            pointer: schemas.pointer(*schema).to_owned(),
            required: field.required,
            described,
            present: presence.present,
            total: presence.total,
            types: evidence
                .sites
                .get(schema)
                .map(|site| site.types.clone())
                .unwrap_or_default(),
        });
    }
    fields.sort_by(|a, b| a.field.cmp(&b.field));
    always_present.sort();

    for ((owner, name), field) in &evidence.fields {
        if let Some(finding) = missing(schemas, *owner, name, field, min_samples) {
            findings.push(finding);
        }
    }
    for (at, site) in &evidence.sites {
        findings.extend(values(schemas, *at, site, min_samples));
    }
    for ((owner, name), extra) in &evidence.extras {
        let total = evidence
            .objects
            .get(owner)
            .copied()
            .unwrap_or(extra.present);
        findings.push(undocumented(schemas, *owner, name, extra, total));
    }
    findings.sort_by(|a, b| {
        (!a.contradicts, &a.file, a.line, a.col, a.kind, &a.field).cmp(&(
            !b.contradicts,
            &b.file,
            b.line,
            b.col,
            b.kind,
            &b.field,
        ))
    });
    AuditReport {
        coverage,
        findings,
        always_present,
        unresolved: schemas.unresolved.iter().cloned().collect(),
        fields,
    }
}

struct Place<'s> {
    schemas: &'s Schemas,
    at: LocId,
    child: &'s str,
}

impl Place<'_> {
    #[allow(clippy::too_many_arguments)] // one struct literal, built in one place
    fn finding(
        &self,
        kind: Kind,
        field: String,
        message: String,
        advice: String,
        (count, total): (u64, u64),
        example: Example,
        fix: Option<Fix>,
    ) -> AuditFinding {
        let (line, col) = self.schemas.position(self.at, self.child);
        AuditFinding {
            kind,
            contradicts: kind.contradicts(),
            field,
            message,
            advice,
            file: self.schemas.file(self.at),
            pointer: self.schemas.pointer(self.at).to_owned(),
            line,
            col,
            count,
            total,
            example,
            fix: fix.filter(|_| self.schemas.in_entry(self.at)),
        }
    }
}

fn missing(
    schemas: &Schemas,
    owner: LocId,
    name: &str,
    field: &Field,
    min_samples: u64,
) -> Option<AuditFinding> {
    let example = field.missing.clone()?;
    let total = field.presence.total;
    let missing = total - field.presence.present;
    let index = schemas
        .value(owner)
        .and_then(|schema| schema.get("required")?.as_array())
        .and_then(|names| names.iter().position(|entry| entry == name));
    let mut message = format!(
        "required, but missing in {missing} of {}",
        plural(total, "object")
    );
    let (advice, fix) = if missing == total && total >= min_samples {
        (
            "The server never sent it. Check the name, or whether it belongs here at all."
                .to_owned(),
            index.map(|_| Fix::DropRequired(owner, name.to_owned())),
        )
    } else if let Some(split) = field.split() {
        let (rule, advice) = describe_split(&split);
        let _ = write!(message, "; {rule}");
        (advice, None)
    } else if total < min_samples {
        (
            format!(
                "Record more traffic: {} is too few to tell why.",
                plural(total, "object")
            ),
            None,
        )
    } else {
        (
            "Nothing recorded explains when it is missing. If the server is right, make it optional."
                .to_owned(),
            index.map(|_| Fix::DropRequired(owner, name.to_owned())),
        )
    };
    let place = Place {
        schemas,
        at: owner,
        child: &index.map_or_else(
            || "/required".to_owned(),
            |index| format!("/required/{index}"),
        ),
    };
    Some(place.finding(
        Kind::RequiredMissing,
        format!("{}.{name}", schemas.name(owner)),
        message,
        advice,
        (missing, total),
        example,
        fix,
    ))
}

fn values(
    schemas: &mut Schemas,
    at: LocId,
    site: &super::observe::Site,
    min_samples: u64,
) -> Vec<AuditFinding> {
    let mut findings = Vec::new();
    let total: u64 = site.types.values().sum();
    let name = schemas.name(at);

    if !site.wrong_types.is_empty() {
        let declared = schemas.declared_types(at);
        let wrong: Vec<Type> = site.wrong_types.keys().copied().collect();
        let count: u64 = wrong.iter().map(|ty| site.types[ty]).sum();
        let own_type = schemas
            .value(at)
            .is_some_and(|schema| schema.get("type").is_some());
        // What was seen replaces the declared type only when that type was
        // never right.
        let mut seen: Vec<Type> = site.types.keys().copied().collect();
        if count < total {
            seen.extend(declared.iter().copied());
            seen.sort_unstable();
            seen.dedup();
        }
        if seen.contains(&Type::Number) {
            seen.retain(|ty| *ty != Type::Integer);
        }
        let mixed = count < total;
        // Operations that never send the declared type, when the others
        // always do.
        let confined: Vec<&str> = site
            .by_operation
            .iter()
            .filter(|(_, (wrong, _))| *wrong > 0)
            .map(|(operation, _)| operation.as_str())
            .collect();
        let confined = (mixed
            && site
                .by_operation
                .values()
                .all(|(wrong, all)| *wrong == 0 || wrong == all))
        .then_some(confined);
        let enough = !mixed || (count >= min_samples && total - count >= min_samples);
        let advice = if let Some(operations) = &confined {
            let senders = match operations.as_slice() {
                [only] => format!("{only} sends"),
                several => format!("{} send", several.join(", ")),
            };
            format!(
                "Only {senders} it this way, every time. Describe it separately there, or report a server bug."
            )
        } else if !enough {
            "This is rare. Check the example before widening the type.".to_owned()
        } else if mixed {
            format!("Declare {}, or fix the server.", type_names(seen.clone()))
        } else {
            format!("Declare it as {}.", type_names(seen.clone()))
        };
        let suggest = own_type && enough && confined.is_none();
        let place = Place {
            schemas,
            at,
            child: "/type",
        };
        findings.push(
            place.finding(
                Kind::WrongType,
                name.clone(),
                format!(
                    "declared {}, but was {} in {count} of {}",
                    type_names(declared),
                    type_names(wrong),
                    plural(total, "value")
                ),
                advice,
                (count, total),
                site.wrong_types
                    .values()
                    .next()
                    .cloned()
                    .expect("not empty"),
                suggest.then_some(Fix::SetTypes(at, seen)),
            ),
        );
    }

    if let Some(example) = &site.unlisted_example {
        let place = Place {
            schemas,
            at,
            child: "/enum",
        };
        let own_enum = schemas
            .value(at)
            .is_some_and(|schema| schema.get("enum").is_some());
        let finding = match &site.unlisted {
            Some(values) => {
                let count = values.values().sum();
                let listed: Vec<String> = values.keys().map(|value| format!("`{value}`")).collect();
                place.finding(
                    Kind::UnlistedValue,
                    name.clone(),
                    format!(
                        "has values the enum does not list: {} (in {count} of {})",
                        listed.join(", "),
                        plural(total, "value")
                    ),
                    "Add them to the enum.".to_owned(),
                    (count, total),
                    example.clone(),
                    own_enum.then(|| Fix::AddValues(at, values.keys().cloned().collect())),
                )
            }
            None => place.finding(
                Kind::UnlistedValue,
                name.clone(),
                "has many values the enum does not list".to_owned(),
                "This is probably not a closed set. Drop the enum and give examples instead."
                    .to_owned(),
                (0, total),
                example.clone(),
                None,
            ),
        };
        findings.push(finding);
    }

    for (rule, (count, example)) in &site.broken_rules {
        let keyword = rule.split(' ').next().unwrap_or_default();
        let child = format!("/{keyword}");
        let place = Place {
            schemas,
            at,
            child: &child,
        };
        findings.push(place.finding(
            Kind::BrokenRule,
            name.clone(),
            format!("breaks `{rule}` in {count} of {}", plural(total, "value")),
            format!("Correct the {keyword}, or fix the server."),
            (*count, total),
            example.clone(),
            None,
        ));
    }
    findings
}

fn undocumented(
    schemas: &Schemas,
    owner: LocId,
    name: &str,
    extra: &Extra,
    total: u64,
) -> AuditFinding {
    let kind = if extra.forbidden {
        Kind::ForbiddenField
    } else {
        Kind::UndocumentedField
    };
    let types = type_names(extra.inferred.types.keys().copied());
    let place = Place {
        schemas,
        at: owner,
        child: "/properties",
    };
    place.finding(
        kind,
        format!("{}.{name}", schemas.name(owner)),
        format!(
            "{} ({types}, in {} of {})",
            if extra.forbidden {
                "sent, although the schema allows no other fields"
            } else {
                "sent, but not in the spec"
            },
            extra.present,
            plural(total, "object")
        ),
        "Describe it.".to_owned(),
        (extra.present, total),
        extra.example.clone(),
        Some(Fix::AddProperty(
            owner,
            name.to_owned(),
            Box::new(extra.inferred.clone()),
        )),
    )
}

/// The findings as located diagnostics, for SARIF and JUnit.
#[must_use]
pub fn diagnostics(report: &AuditReport) -> Vec<Finding> {
    report
        .findings
        .iter()
        .map(|finding| Finding {
            file: finding.file.clone(),
            severity: if finding.contradicts {
                Severity::Error
            } else {
                Severity::Warning
            },
            code: finding.kind.code().to_owned(),
            message: format!("{} {}. {}", finding.field, finding.message, finding.advice),
            line: finding.line,
            col: finding.col,
            range: None,
        })
        .collect()
}

fn percent(part: usize, whole: usize) -> usize {
    (part * 100).checked_div(whole).unwrap_or(0)
}

/// The report for people.
#[must_use]
pub fn text(report: &AuditReport, spec: &str) -> String {
    const LISTED: usize = 20;
    let c = &report.coverage;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Audited {} from {} of {} operations against {spec}",
        plural(c.responses as u64, "response"),
        c.operations_seen,
        c.operations
    );
    let _ = writeln!(
        out,
        "Fields: {} declared, {} seen ({}%), {} described ({}%)",
        c.fields,
        c.fields_seen,
        percent(c.fields_seen, c.fields),
        c.fields_described,
        percent(c.fields_described, c.fields)
    );
    for (reason, count) in &c.skipped {
        let _ = writeln!(
            out,
            "Not audited: {} {reason}",
            plural(*count as u64, "response")
        );
    }
    if !report.unresolved.is_empty() {
        let _ = writeln!(
            out,
            "Not audited: schemas behind {} that could not be followed ({})",
            plural(report.unresolved.len() as u64, "reference"),
            report.unresolved.join(", ")
        );
    }

    let (wrong, incomplete): (Vec<_>, Vec<_>) = report
        .findings
        .iter()
        .partition(|finding| finding.contradicts);
    if !wrong.is_empty() {
        let _ = writeln!(out, "\nContradictions ({})", wrong.len());
        for finding in &wrong {
            let _ = writeln!(
                out,
                "\n  {}:{}:{}\n  {} {}\n    first seen: {} at {}\n    {}",
                finding.file,
                finding.line,
                finding.col,
                finding.field,
                finding.message,
                finding.example.operation,
                if finding.example.at.is_empty() {
                    "the whole body"
                } else {
                    &finding.example.at
                },
                finding.advice
            );
        }
    }
    if !incomplete.is_empty() {
        let _ = writeln!(out, "\nUndocumented fields ({})\n", incomplete.len());
        for finding in &incomplete {
            let _ = writeln!(out, "  {} {}", finding.field, finding.message);
        }
    }
    if !report.always_present.is_empty() {
        let _ = writeln!(
            out,
            "\nOptional, but present every time ({}); require them if the server guarantees it\n",
            report.always_present.len()
        );
        for field in report.always_present.iter().take(LISTED) {
            let _ = writeln!(out, "  {field}");
        }
        if report.always_present.len() > LISTED {
            let _ = writeln!(
                out,
                "  and {} more (--format json lists all)",
                report.always_present.len() - LISTED
            );
        }
    }
    if wrong.is_empty() && c.responses > 0 {
        let _ = writeln!(out, "\nNo contradictions in what was seen.");
    }
    out
}
