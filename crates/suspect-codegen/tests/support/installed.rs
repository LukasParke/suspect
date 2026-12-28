//! What an installed package contains, compared with what was generated.

#![allow(dead_code)] // Each test binary uses the part for its language.

use std::path::Path;
use suspect_codegen::OutFile;

/// Every generated file is either in the installed package, byte for byte, or
/// one that `repository_only` names and that is not in it.
///
/// Those are then added next to the installed files: tools that need them, such
/// as type checkers and documentation builders, still see the installed code.
pub fn assert_installed(
    installed: &Path,
    prefix: &str,
    files: &[OutFile],
    repository_only: impl Fn(&str) -> bool,
) {
    for file in files {
        let relative = file.path.strip_prefix(prefix).unwrap();
        let path = installed.join(relative);
        if repository_only(relative) {
            assert!(!path.exists(), "the package contains {relative}");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &file.content).unwrap();
        } else {
            assert_eq!(
                std::fs::read(&path).unwrap_or_else(|error| panic!("{relative}: {error}")),
                file.content.as_bytes(),
                "installed artifact differs: {relative}"
            );
        }
    }
}

/// Files of a generated Ruby package that its gem leaves out.
pub fn not_in_gem(path: &str) -> bool {
    !["lib/", "sig/", "examples/"]
        .iter()
        .any(|directory| path.starts_with(directory))
        && !["API.md", "README.md", "OPERATIONS.md", "RUNTIME.md"].contains(&path)
}

/// Files of a generated PHP package that its Composer archive leaves out.
pub fn not_in_archive(path: &str) -> bool {
    path.starts_with("docs/")
        || path.starts_with("examples/")
        || ["phpstan.neon", ".gitattributes"].contains(&path)
}

/// Files of a generated TypeScript package that its npm package leaves out.
pub fn not_in_npm(path: &str) -> bool {
    !["package.json", "API.md", "README.md", "http.md"].contains(&path)
}
