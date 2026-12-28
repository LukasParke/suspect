//! Frozen generator output: a change to what a package contains has to be
//! deliberate. `cargo xtask bless` records the new hashes, and the diff of the
//! fixture then shows reviewers which generated files changed.
//!
//! Name tests that use this `frozen_…`; that is how `bless` finds them.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub fn assert_frozen<'a>(name: &str, files: impl IntoIterator<Item = (&'a str, &'a [u8])>) {
    let actual: BTreeMap<String, String> = files
        .into_iter()
        .map(|(path, content)| (path.to_owned(), format!("{:x}", Sha256::digest(content))))
        .collect();
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/frozen")
        .join(format!("{name}.json"));
    if std::env::var_os("SUSPECT_BLESS").is_some() {
        let text = serde_json::to_string_pretty(&actual).unwrap() + "\n";
        std::fs::write(&fixture, text).unwrap();
        return;
    }
    let expected: BTreeMap<String, String> = std::fs::read_to_string(&fixture)
        .map(|text| serde_json::from_str(&text).unwrap())
        .unwrap_or_default();
    let mut changes = Vec::new();
    for (path, hash) in &actual {
        match expected.get(path) {
            None => changes.push(format!("added    {path}")),
            Some(frozen) if frozen != hash => changes.push(format!("changed  {path}")),
            Some(_) => {}
        }
    }
    changes.extend(
        expected
            .keys()
            .filter(|path| !actual.contains_key(*path))
            .map(|path| format!("removed  {path}")),
    );
    assert!(
        changes.is_empty(),
        "generated output differs from {}:\n{}\nIf that is intended, run `cargo xtask bless`.",
        fixture.display(),
        changes.join("\n")
    );
}
