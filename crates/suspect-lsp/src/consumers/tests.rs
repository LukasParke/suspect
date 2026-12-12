use super::*;
use std::fs;
use std::sync::Arc;
use suspect_ref::WorkspaceBuilder;

fn put(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn sample() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let spec = "openapi: 3.1.0
info: { title: Orders, version: '1' }
paths:
  /orders:
    post:
      operationId: createOrder
      responses:
        '201': {description: Created}
";
    put(root, "before.yaml", spec);
    put(
        root,
        "orders.yaml",
        &spec.replace("createOrder", "placeOrder"),
    );
    put(
        root,
        "suspect.project.json",
        r#"{
        "entry": "orders.yaml",
        "release": {"targets": [{"backend":"typescript","package":"@shop/orders"}]},
        "codegen": [
          {"profile":"typescript-http", "package_name":"@shop/orders", "package_version":"2.0.0"},
          {"profile":"go-http", "package_name":"shop", "package_version":"1.0.0", "operation_id":["refund"]}
        ]
    }"#,
    );
    put(
        root,
        "app/package.json",
        r#"{"dependencies":{"@shop/orders":"^1.1.0","unrelated":"3.0.0"}}"#,
    );
    dir
}

fn report(root: &Path) -> ConsumerReport {
    let old = root.join("before.yaml");
    let new = root.join("orders.yaml");
    let workspace = Arc::new(WorkspaceBuilder::new().build().unwrap());
    let (_, changes) = crate::commands::compare_revisions_with_wire(
        &old,
        &workspace,
        &Uri::from_path(&new).unwrap(),
    )
    .unwrap();
    analyze_changes(&old, &new, root, &changes).unwrap()
}

#[test]
fn patch_is_reviewable_and_not_applied_or_serialized() {
    let dir = sample();
    let root = dir.path();
    put(
        root,
        ".release-state.json",
        r#"{"typescript":"1.3.2","go":"2.0.1"}"#,
    );
    let source = "import { createClient as make } from '@shop/orders';
const orders = make({});
// orders.createOrder('ignored')
const example = 'orders.createOrder()';
orders.createOrder({}); orders.createOrder({});";
    put(root, "app/use.ts", source);
    put(
        root,
        "app/direct.tsx",
        "import { createOrder, createOrder as create } from '@shop/orders/operations';\ncreateOrder({}); create({});\n",
    );
    put(
        root,
        "app/flow.yaml",
        "arazzo: 1.1.0
info: { title: Checkout, version: '1' }
sourceDescriptions:
  - {name: shop, type: openapi, url: ../orders.yaml}
workflows:
  - workflowId: buy
    steps:
      - stepId: submit
        operationId: '$sourceDescriptions.shop.createOrder' # original
      - stepId: add
        operationPath: '{$sourceDescriptions.shop.url}#/paths/~1orders/post'
",
    );
    let review = report(root);
    assert!(review.warnings.is_empty(), "{:?}", review.warnings);
    assert_eq!(review.operations.len(), 1);
    assert!(review.migration_required);
    let operation = &review.operations[0];
    assert_eq!(operation.call_sites.len(), 4);
    assert_eq!(operation.workflows.len(), 2);
    assert_eq!(operation.targets.len(), 1);
    assert_eq!(operation.targets[0].name, "@shop/orders");
    assert_eq!(
        operation.targets[0].published_version.as_deref(),
        Some("1.3.2")
    );
    assert!(
        operation
            .sources
            .iter()
            .any(|location| location.pointer == "/paths/~1orders/post/operationId")
    );
    assert!(review.summary().contains("@shop/orders@^1.1.0"));
    assert!(!review.summary().contains("unrelated"));
    assert!(review.summary().contains("buy.submit"));
    let patch = review.migration_patch();
    assert!(
        patch.contains("+orders.placeOrder({}); orders.placeOrder({});"),
        "{patch}"
    );
    assert!(
        patch.contains("+import { placeOrder as createOrder, placeOrder as create }"),
        "{patch}"
    );
    assert!(
        patch.contains("+        operationId: '$sourceDescriptions.shop.placeOrder' # original")
    );
    assert!(!patch.contains("+//"));
    assert!(patch.contains("\\ No newline at end of file"));
    put(root, "rename.patch", patch);
    let check = std::process::Command::new("git")
        .current_dir(root)
        .args(["apply", "--check", "rename.patch"])
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(
        !serde_json::to_string(&review)
            .unwrap()
            .contains("orders.createOrder(")
    );
    assert_eq!(fs::read_to_string(root.join("app/use.ts")).unwrap(), source);
}

#[test]
fn unrelated_sources_and_ambiguous_receivers_are_not_rewritten() {
    let dir = sample();
    let root = dir.path();
    put(
        root,
        "app/shadow.ts",
        "import { createClient } from '@shop/orders';
const client = createClient({});
function use(client: Other) { client.createOrder({}); }
",
    );
    put(root, "app/possible.ts", "someApi.createOrder({});\n");
    put(
        root,
        "node_modules/ignore/index.ts",
        "client.createOrder({});\n",
    );
    put(
        root,
        "other/flow.json",
        r#"{
      "arazzo":"1.0.1",
      "sourceDescriptions":[{"name":"other","type":"openapi","url":"other.yaml"}],
      "workflows":[{"workflowId":"buy","steps":[{"stepId":"submit","operationId":"createOrder"}]}]
    }"#,
    );
    let index = ConsumerIndex::scan(root).unwrap();
    assert_eq!(index.workflows("createOrder").len(), 1);
    assert!(
        index
            .workflows_for(&root.join("orders.yaml"), "createOrder")
            .is_empty()
    );
    assert_eq!(index.call_sites("createOrder").len(), 2);
    let review = report(root);
    assert!(review.operations[0].workflows.is_empty());
    assert!(review.summary().contains("possible name match"));
    assert!(!review.migration_required);
    assert!(review.migration_patch().is_empty());
}

#[test]
fn external_keyword_changes_reach_the_shipped_consumer() {
    let dir = sample();
    let root = dir.path();
    let old = r#"openapi: 3.1.0
info: {title: Orders, version: '1'}
paths:
  /orders:
    post:
      operationId: createOrder
      requestBody:
        content:
          application/json:
            schema: {$ref: before.order.json}
      responses:
        '201': {description: Created}
"#;
    put(root, "before.yaml", old);
    put(
        root,
        "orders.yaml",
        &old.replace("before.order", "after.order"),
    );
    put(
        root,
        "before.order.json",
        r#"{"type":"object","required":["amount"]}"#,
    );
    put(
        root,
        "after.order.json",
        r#"{"type":"object","required":["amount","currency"]}"#,
    );
    put(
        root,
        "app/order.ts",
        "import * as orders from '@shop/orders/operations';\norders.createOrder({amount: 10});",
    );
    let review = report(root);
    let operation = &review.operations[0];
    assert_eq!(operation.call_sites[0].line, 2);
    assert_eq!(operation.call_sites[0].column, 8);
    assert!(
        operation
            .sources
            .iter()
            .any(|location| location.document.ends_with("after.order.json"))
    );
    assert!(review.migration_patch().is_empty());
}

#[test]
fn stale_bindings_require_migration_even_when_patch_is_unsafe() {
    let dir = sample();
    let root = dir.path();
    let app = "import { createClient } from '@shop/orders';\nconst shop = createClient({});\nshop.createOrder({});";
    put(root, "consumer with spaces.ts", app);
    let stale = report(root);
    assert!(stale.migration_required);
    assert!(stale.migration_patch().is_empty());
    put(
        root,
        "consumer with spaces.ts",
        &app.replace("createOrder", "placeOrder"),
    );
    let migrated = report(root);
    assert!(!migrated.migration_required);
    assert!(migrated.migration_patch().is_empty());
}

#[test]
fn sdk_symbol_collisions_block_migrations() {
    let dir = sample();
    let root = dir.path();
    let original = fs::read_to_string(root.join("orders.yaml")).unwrap();
    let candidate = original.replace("placeOrder", "place-order")
        + "  /different:\n    post:\n      operationId: place_u2d_order\n      responses:\n        '201': {description: Created}\n";
    put(root, "orders.yaml", &candidate);
    put(
        root,
        "app.ts",
        "import { operations } from '@shop/orders';\noperations.createOrder({});",
    );
    let review = report(root);
    assert!(
        review
            .warnings
            .iter()
            .any(|warning| warning.contains("Ambiguous operation"))
    );
    assert!(review.migration_patch().is_empty());
}
