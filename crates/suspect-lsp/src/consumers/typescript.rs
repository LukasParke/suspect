use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use suspect_source::LineIndex;
use tree_sitter::{Node, Parser};

use super::Location;
use super::patch::{Replacement, Usage};

pub(super) fn is_source(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("ts" | "tsx" | "mts" | "cts")
    ) && !path.to_string_lossy().ends_with(".d.ts")
}

fn walk<'tree>(root: Node<'tree>, mut visit: impl FnMut(Node<'tree>)) {
    let mut cursor = root.walk();
    loop {
        visit(cursor.node());
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

#[derive(Default)]
struct Bindings<'text> {
    factories: BTreeMap<&'text str, &'text str>,
    clients: BTreeMap<&'text str, &'text str>,
    functions: BTreeMap<&'text str, (&'text str, &'text str, Replacement)>,
    declared: BTreeSet<&'text str>,
    ambiguous: BTreeSet<&'text str>,
}

impl<'text> Bindings<'text> {
    fn declare(&mut self, name: &'text str) {
        if !self.declared.insert(name) {
            self.ambiguous.insert(name);
        }
    }

    fn imports(&mut self, node: Node<'_>, text: &'text str) {
        let Some(source) = node.child_by_field_name("source") else {
            return;
        };
        let raw = &text[source.byte_range()];
        let Some(module) = raw.get(1..raw.len().saturating_sub(1)) else {
            return;
        };
        if module.contains('\\') || text[node.byte_range()].starts_with("import type ") {
            return;
        }
        walk(node, |child| {
            if child.kind() == "namespace_import"
                && let Some(package) = module.strip_suffix("/operations")
                && let Some(name) = child.named_child(0)
            {
                let alias = &text[name.byte_range()];
                self.declare(alias);
                self.clients.insert(alias, package);
            }
            if child.kind() != "import_specifier" || text[child.byte_range()].starts_with("type ") {
                return;
            }
            let Some(name) = child.child_by_field_name("name") else {
                return;
            };
            let exported = &text[name.byte_range()];
            let alias = child.child_by_field_name("alias");
            let local = &text[alias.unwrap_or(name).byte_range()];
            self.declare(local);
            if let Some(package) = module.strip_suffix("/operations") {
                let rewrite = if alias.is_some() {
                    Replacement::Method(name.byte_range())
                } else {
                    Replacement::Import(name.byte_range(), local.to_owned())
                };
                self.functions.insert(local, (exported, package, rewrite));
            } else if exported == "createClient" {
                self.factories.insert(local, module);
            } else if exported == "operations" {
                self.clients.insert(local, module);
            }
        });
    }

    fn collect(root: Node<'_>, text: &'text str) -> Self {
        let mut bindings = Self::default();
        let mut factories = Vec::new();
        walk(root, |node| {
            let field = match node.kind() {
                "import_statement" => return bindings.imports(node, text),
                "required_parameter" | "optional_parameter" => "pattern",
                "arrow_function" | "catch_clause" => "parameter",
                "function_declaration"
                | "function_expression"
                | "class_declaration"
                | "variable_declarator" => "name",
                _ => return,
            };
            let Some(name) = node.child_by_field_name(field) else {
                return;
            };
            walk(name, |value| {
                if matches!(
                    value.kind(),
                    "identifier" | "type_identifier" | "shorthand_property_identifier_pattern"
                ) {
                    bindings.declare(&text[value.byte_range()]);
                }
            });
            if node.kind() == "variable_declarator"
                && name.kind() == "identifier"
                && let Some(declaration) = node.parent()
                && declaration
                    .child(0)
                    .is_some_and(|keyword| keyword.kind() == "const")
                && declaration
                    .parent()
                    .is_some_and(|parent| parent.kind() == "program")
                && let Some(value) = node.child_by_field_name("value")
                && value.kind() == "call_expression"
                && let Some(factory) = value.child_by_field_name("function")
                && factory.kind() == "identifier"
            {
                factories.push((&text[name.byte_range()], &text[factory.byte_range()]));
            }
        });
        for (client, factory) in factories {
            if !bindings.ambiguous.contains(factory)
                && let Some(package) = bindings.factories.get(factory)
            {
                bindings.clients.insert(client, package);
            }
        }
        bindings
    }
}

pub(super) fn scan(
    parser: &mut Parser,
    path: &Path,
    text: &str,
    calls: &mut BTreeMap<String, Vec<Usage>>,
) -> Result<(), String> {
    let language = if path.extension().is_some_and(|ext| ext == "tsx") {
        tree_sitter_typescript::LANGUAGE_TSX
    } else {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT
    };
    parser
        .set_language(&language.into())
        .map_err(|error| error.to_string())?;
    let tree = parser
        .parse(text, None)
        .ok_or("TypeScript parsing interrupted")?;
    let root = tree.root_node();
    if root.has_error() {
        return Err("TypeScript syntax errors; no call sites indexed".into());
    }
    let bindings = Bindings::collect(root, text);
    let lines = LineIndex::new(text.as_bytes());
    walk(root, |node| {
        if node.kind() != "call_expression" {
            return;
        }
        let Some(function) = node.child_by_field_name("function") else {
            return;
        };
        let (name, symbol, package, rewrite) = match function.kind() {
            "member_expression" => {
                let Some(name) = function.child_by_field_name("property") else {
                    return;
                };
                let Some(object) = function.child_by_field_name("object") else {
                    return;
                };
                if object.kind() != "identifier" {
                    return;
                }
                let local = &text[object.byte_range()];
                let package = bindings
                    .clients
                    .get(local)
                    .filter(|_| !bindings.ambiguous.contains(local));
                let rewrite = package.map(|_| Replacement::Method(name.byte_range()));
                (name, &text[name.byte_range()], package.copied(), rewrite)
            }
            "identifier" => {
                let alias = &text[function.byte_range()];
                let Some((symbol, package, rewrite)) = bindings.functions.get(alias) else {
                    return;
                };
                if bindings.ambiguous.contains(alias) {
                    return;
                }
                (function, *symbol, Some(*package), Some(rewrite.clone()))
            }
            _ => return,
        };
        let (line, column) = lines.line_col(text.as_bytes(), name.start_byte());
        let site = Location {
            path: path.to_owned(),
            line: line as usize + 1,
            column: column as usize + 1,
            step: None,
            package: package.map(str::to_owned),
            entry: None,
        };
        calls
            .entry(symbol.to_owned())
            .or_default()
            .push(Usage { site, rewrite });
    });
    Ok(())
}
