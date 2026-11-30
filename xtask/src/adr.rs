//! `cargo xtask adr <slug>`: scaffold the next Matt Pocock-style ADR
//! (`NNNN-slug.md`) under `docs/adr/`.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

const USAGE: &str = "usage: cargo xtask adr <kebab-case-slug>";

pub fn run(args: &[String]) -> Result<()> {
    if matches!(
        args.first().map(String::as_str),
        None | Some("-h" | "--help")
    ) {
        println!("{USAGE}");
        return Ok(());
    }
    if args.len() != 1 {
        bail!("{USAGE}");
    }
    let slug = &args[0];
    validate_slug(slug)?;

    let root = crate::repo_root();
    let dir = root.join("docs/adr");
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;

    let next = highest_adr_number(&dir)? + 1;
    let filename = format!("{next:04}-{slug}.md");
    let path = dir.join(&filename);
    if path.exists() {
        bail!("ADR already exists: {}", path.display());
    }

    let title = title_from_slug(slug);
    let body = format!(
        "# {title}\n\n\
         One to three sentences: the context, what we decided, and why.\n\n\
         ## Considered Options\n\n\
         - Alternative considered and why it was rejected.\n\n\
         ## Consequences\n\n\
         Non-obvious downstream effects worth knowing (remove unused optional sections).\n"
    );
    fs::write(&path, body).with_context(|| format!("write {}", path.display()))?;

    println!("created docs/adr/{filename}");
    println!("add to docs/adr/README.md:");
    println!("  - [{next:04}]({filename}) — {title}");
    Ok(())
}

fn validate_slug(slug: &str) -> Result<()> {
    let valid = !slug.is_empty()
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--")
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !valid {
        bail!("invalid ADR slug {slug:?}: expected lowercase kebab-case (e.g. `use-foo-for-bar`)");
    }
    Ok(())
}

fn highest_adr_number(dir: &Path) -> Result<u32> {
    let mut max = 0u32;
    for entry in fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if let Some((num, _)) = parse_adr_filename(name) {
            max = max.max(num);
        }
    }
    Ok(max)
}

/// Parses `NNNN-slug.md` into `(number, slug)`.
pub(crate) fn parse_adr_filename(name: &str) -> Option<(u32, &str)> {
    let stem = name.strip_suffix(".md")?;
    let (prefix, slug) = stem.split_once('-')?;
    if prefix.len() != 4 || !prefix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if slug.is_empty()
        || slug.starts_with('-')
        || slug.ends_with('-')
        || slug.contains("--")
        || !slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    let num = prefix.parse::<u32>().ok()?;
    Some((num, slug))
}

fn title_from_slug(slug: &str) -> String {
    let mut chars = slug.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(slug.len());
    out.extend(first.to_uppercase());
    for c in chars {
        out.push(if c == '-' { ' ' } else { c });
    }
    out
}
