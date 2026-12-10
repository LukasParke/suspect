//! The rule table for [`crate::validate_arazzo`]. Every finding blocks a
//! run, so every code defaults to error.

use suspect_diag::{CheckId, RuleInfo, Severity};

const fn rule(code: &'static str, summary: &'static str, how_to_fix: &'static str) -> RuleInfo {
    RuleInfo {
        how_to_fix,
        ..RuleInfo::new(code, CheckId::Arazzo, Severity::Error, summary)
    }
}

const RULES: &[RuleInfo] = &[
    rule(
        "arazzo-missing-version",
        "Document without an `arazzo` version",
        "Add a root `arazzo: 1.0.1` (or `1.1.0`) version string.",
    ),
    rule(
        "arazzo-unsupported-version",
        "Arazzo version not supported",
        "Set `arazzo` to a supported 1.0.x or 1.1.x specification version.",
    ),
    rule(
        "arazzo-missing-info-title",
        "Info object without a title",
        "Add `title` under the root `info` object.",
    ),
    rule(
        "arazzo-self-fragment",
        "`$self` contains a fragment identifier",
        "Remove the `#fragment` suffix from `$self`; it must be a base URI reference.",
    ),
    rule(
        "arazzo-missing-source-descriptions",
        "Document without source descriptions",
        "Add a non-empty `sourceDescriptions` list pointing at the OpenAPI or AsyncAPI documents.",
    ),
    rule(
        "arazzo-duplicate-source-name",
        "Duplicate source description name",
        "Give every `sourceDescriptions` entry a unique `name`.",
    ),
    rule(
        "arazzo-missing-workflow-id",
        "Workflow without a workflowId",
        "Give every workflow a unique `workflowId`.",
    ),
    rule(
        "arazzo-duplicate-workflow-id",
        "Duplicate workflowId",
        "Rename one of the conflicting `workflowId` values so every workflow id is unique.",
    ),
    rule(
        "arazzo-missing-step-id",
        "Step without a stepId",
        "Add a `stepId` unique within its workflow.",
    ),
    rule(
        "arazzo-duplicate-step-id",
        "Duplicate stepId within a workflow",
        "Give every step in a workflow its own distinct `stepId`.",
    ),
    rule(
        "arazzo-step-missing-operation",
        "Step without an operation, channel or workflow target",
        "Set one of `operationId`, `operationPath`, `workflowId`, or `channelPath` on the step.",
    ),
    rule(
        "arazzo-step-unknown-workflow",
        "Step references an unknown workflowId",
        "Point `workflowId` at a workflow declared in this document or a `$sourceDescriptions.<name>.<workflowId>` target.",
    ),
    rule(
        "arazzo-workflow-call-cycle",
        "Sub-workflow calls form a cycle",
        "Break the cycle so `workflowId` step invocations form a directed acyclic graph.",
    ),
    rule(
        "arazzo-unknown-component-ref",
        "Reusable component reference does not resolve",
        "Declare the referenced entry under `components` or fix the `$components.<kind>.<name>` spelling.",
    ),
    rule(
        "arazzo-step-multiple-targets",
        "Step with more than one target",
        "Keep only one of `operationId`, `operationPath`, `workflowId`, or `channelPath` on a step.",
    ),
    rule(
        "arazzo-invalid-operation-path",
        "Invalid operationPath expression",
        "Write `operationPath` as `{$sourceDescriptions.<name>.url}#/paths/<escaped-path>/<method>`.",
    ),
    rule(
        "arazzo-invalid-condition",
        "Invalid criterion condition",
        "Fix the condition expression or JSON pointer syntax (use `$response.body#/field`, not dotted paths).",
    ),
    rule(
        "arazzo-criterion-missing-condition",
        "Criterion without a condition",
        "Add a `condition` expression to every entry in `successCriteria` and action `criteria`.",
    ),
    rule(
        "arazzo-parameter-incomplete",
        "Parameter without a name and location or target",
        "Provide `name` + `in` (or `reference` to `$components.parameters.<name>`, or `target` for sub-workflow inputs).",
    ),
    rule(
        "arazzo-invalid-target",
        "Parameter target is not a runtime expression",
        "Start parameter `target` with `$` (for example `$inputs.petId`).",
    ),
    rule(
        "arazzo-goto-missing-target",
        "`goto` action without a workflowId or stepId",
        "Set `stepId` or `workflowId` on the `goto` action.",
    ),
    rule(
        "arazzo-goto-unknown-workflow",
        "`goto` or `retry` action names an unknown workflow",
        "Reference a `workflowId` declared in `workflows`.",
    ),
    rule(
        "arazzo-unknown-action-type",
        "Unknown action type",
        "Set action `type` to `end`, `goto`, or (for `onFailure`) `retry`.",
    ),
    rule(
        "arazzo-action-missing-type",
        "Action without a type",
        "Add `type: end`, `type: goto`, or `type: retry` to the action.",
    ),
    rule(
        "arazzo-output-unknown-workflow",
        "Output reference names an unknown workflow",
        "Fix the workflow id in `$workflows.<id>.steps.<step>.outputs.<name>`.",
    ),
    rule(
        "arazzo-output-unknown-step",
        "Output reference names an unknown step",
        "Reference a `stepId` that exists in the target workflow.",
    ),
    rule(
        "arazzo-output-unknown-name",
        "Output reference names an undeclared output",
        "Declare the output key on the referenced step or fix its spelling.",
    ),
    rule(
        "arazzo-invalid-depends-on",
        "Invalid dependsOn reference",
        "Use a step id, workflow id, or `$workflows.<workflowId>.steps.<stepId>`.",
    ),
    rule(
        "arazzo-depends-on-unknown-workflow",
        "dependsOn names an undeclared workflow",
        "Reference a `workflowId` defined in this document.",
    ),
    rule(
        "arazzo-depends-on-unknown-step",
        "dependsOn names an unknown or later step",
        "Reference an earlier step in the same workflow or a step in a prerequisite workflow.",
    ),
    rule(
        "arazzo-depends-on-cycle",
        "Workflows depend on each other in a cycle",
        "Remove the circular `dependsOn` edge between workflows.",
    ),
    rule(
        "arazzo-invalid-timeout",
        "Step timeout is not a positive integer",
        "Set `timeout` to a positive integer number of milliseconds.",
    ),
    rule(
        "arazzo-channel-on-non-asyncapi-source",
        "channelPath on a source that is not AsyncAPI",
        "Point `channelPath` at a `sourceDescriptions` entry with `type: asyncapi`.",
    ),
    rule(
        "arazzo-async-fields-on-http-step",
        "AsyncAPI step fields on an HTTP step",
        "Remove `action`/`correlationId` from HTTP steps or target an AsyncAPI `channelPath`.",
    ),
    rule(
        "arazzo-invalid-action-kind",
        "Step action is neither `send` nor `receive`",
        "Set AsyncAPI step `action` to `send` or `receive`.",
    ),
    rule(
        "arazzo-forward-output-reference",
        "Reference to a later step's outputs without dependsOn",
        "Reorder the steps or declare `dependsOn` so the producer runs first.",
    ),
    rule(
        "arazzo-selector-output-unsupported",
        "Selector Object outputs are not executed",
        "Write outputs as runtime expression strings such as `$response.body#/id`.",
    ),
];

/// Every code [`crate::validate_arazzo`] emits.
#[must_use]
pub fn rules() -> &'static [RuleInfo] {
    RULES
}
