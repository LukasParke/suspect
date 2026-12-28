//! What a package registry has to know about a package besides its identity.
//!
//! An OpenAPI description doesn't say under which licence an SDK is published
//! or where its repository is, so generated packages are marked private where
//! their ecosystem can express that. The application lifts that by saying it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{OutFile, backend::Backend};

/// Facts that registries show or require. With them, a generated package can be
/// published as it is; without them it stays private.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    /// One line that says what the package is for.
    pub description: String,
    /// SPDX licence expression, such as `MIT` or `MIT OR Apache-2.0`.
    pub license: String,
    /// People or organizations, each `Name` or `Name <email>`.
    pub authors: Vec<String>,
    /// HTTPS address of the source repository.
    pub repository: String,
    /// Repository of a target that has its own, by profile name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub repositories: BTreeMap<String, String>,
    /// HTTPS address of the project's site; the repository when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// Search terms: lowercase letters, digits and `-`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
}

impl Publication {
    /// The first thing a registry would refuse or show wrongly.
    pub(crate) fn error(&self) -> Option<String> {
        let line = |text: &str| !text.trim().is_empty() && !text.chars().any(char::is_control);
        if !line(&self.description) {
            return Some("publication.description must be one line of text".into());
        }
        if !is_license(&self.license) {
            return Some(format!(
                "publication.license must be an SPDX expression such as `MIT` or `MIT OR Apache-2.0`, not `{}`",
                self.license.escape_debug()
            ));
        }
        if self.authors.is_empty() || !self.authors.iter().all(|author| is_author(author)) {
            return Some(
                "publication.authors must name at least one author as `Name` or `Name <email>`"
                    .into(),
            );
        }
        let urls = [("repository", &self.repository)]
            .into_iter()
            .chain(self.homepage.iter().map(|url| ("homepage", url)))
            .chain(self.repositories.values().map(|url| ("repositories", url)));
        for (field, url) in urls {
            if !is_url(url) {
                return Some(format!("publication.{field} must be an https:// address"));
            }
        }
        if let Some(unknown) = self
            .repositories
            .keys()
            .find(|name| !Backend::ALL.iter().any(|backend| backend.name() == *name))
        {
            return Some(format!(
                "publication.repositories has no profile `{}`",
                unknown.escape_debug()
            ));
        }
        if self.keywords.iter().any(|word| {
            word.is_empty()
                || word.len() > 20
                || !word.starts_with(|c: char| c.is_ascii_lowercase())
                || !word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        }) {
            return Some("publication.keywords are at most 20 lowercase letters, digits and `-`, starting with a letter".into());
        }
        None
    }

    fn repository(&self, backend: Backend) -> &str {
        self.repositories
            .get(backend.name())
            .unwrap_or(&self.repository)
            .trim_end_matches('/')
    }
}

fn is_license(expression: &str) -> bool {
    let spaced = expression.replace('(', " ( ").replace(')', " ) ");
    let mut depth = 0usize;
    // An operand and an operator take turns.
    let mut operand = true;
    for token in spaced.split_whitespace() {
        match token {
            "(" if operand => depth += 1,
            ")" if !operand && depth > 0 => depth -= 1,
            "AND" | "OR" | "WITH" if !operand => operand = true,
            "(" | ")" | "AND" | "OR" | "WITH" => return false,
            id if operand
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'+')) =>
            {
                operand = false;
            }
            _ => return false,
        }
    }
    !operand && depth == 0
}

fn is_author(author: &str) -> bool {
    let (name, email) = person(author);
    !name.is_empty()
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>'))
        && email.is_none_or(|email| {
            email.split_once('@').is_some_and(|(user, host)| {
                !user.is_empty()
                    && host.contains('.')
                    && email
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"@.!#$%&*+-/=?^_{|}~".contains(&b))
            })
        })
}

/// The name and e-mail address of an author.
fn person(author: &str) -> (&str, Option<&str>) {
    author
        .strip_suffix('>')
        .and_then(|rest| rest.split_once('<'))
        .map_or((author.trim(), None), |(name, email)| {
            (name.trim(), Some(email))
        })
}

fn is_url(url: &str) -> bool {
    url.strip_prefix("https://").is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_alphanumeric())
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&()*+,;=%".contains(&b))
    })
}

/// A JSON string, which TOML and YAML read as the same basic string.
fn quoted(text: &str) -> String {
    serde_json::to_string(text).expect("text is JSON")
}

fn list(items: impl IntoIterator<Item = String>) -> String {
    items.into_iter().collect::<Vec<_>>().join(", ")
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn ruby(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Write the facts into the manifest of a generated package.
pub(crate) fn apply(backend: Backend, version: &str, about: &Publication, files: &mut [OutFile]) {
    let composer_version = format!(",\n  \"version\": {}\n", quoted(version));
    let repository = about.repository(backend);
    let homepage = about.homepage.as_deref().unwrap_or(repository);
    let issues = format!("{repository}/issues");
    let people: Vec<_> = about.authors.iter().map(|author| person(author)).collect();
    let names = || people.iter().map(|(name, _)| (*name).to_owned());
    let description = about.description.trim();
    let license = about.license.trim();
    let keywords = || about.keywords.iter().map(|word| quoted(word));

    let (manifest, edits): (&str, Vec<(&str, String)>) = match backend.name() {
        "typescript-http" => {
            let author = |text: &String| quoted(text.trim());
            let contributors = about.authors[1..].iter().map(author);
            let mut lines = vec![format!("\"author\": {}", author(&about.authors[0]))];
            if about.authors.len() > 1 {
                lines.push(format!("\"contributors\": [{}]", list(contributors)));
            }
            lines.extend([
                format!("\"license\": {}", quoted(license)),
                format!("\"homepage\": {}", quoted(homepage)),
                format!(
                    "\"repository\": {{\"type\": \"git\", \"url\": {}}}",
                    quoted(&format!("git+{repository}.git"))
                ),
                format!("\"bugs\": {{\"url\": {}}}", quoted(&issues)),
                format!("\"keywords\": [{}]", list(keywords())),
                "\"publishConfig\": {\"access\": \"public\"}".into(),
            ]);
            (
                "package.json",
                vec![
                    (
                        "  \"description\": \"OpenAPI HTTP protocol operations, validated native models and source-linked documentation\",\n",
                        format!("  \"description\": {},\n", quoted(description)),
                    ),
                    (
                        "  \"private\": true,\n",
                        format!("  {},\n", lines.join(",\n  ")),
                    ),
                    // Only `npm publish` and `npm pack` run this, never an install.
                    (
                        "    \"build\": \"tsc --project tsconfig.json\"\n",
                        "    \"build\": \"tsc --project tsconfig.json\",\n    \"prepack\": \"npm run build\"\n".into(),
                    ),
                    ("    \"releaseReady\": false,\n", String::new()),
                    ("    \"status\": \"prototype\",\n", String::new()),
                ],
            )
        }
        "python-http" => {
            let authors = people.iter().map(|(name, email)| {
                email.map_or_else(
                    || format!("{{name={}}}", quoted(name)),
                    |email| format!("{{name={},email={}}}", quoted(name), quoted(email)),
                )
            });
            (
                "pyproject.toml",
                vec![(
                    "classifiers=[\"Private :: Do Not Upload\"]\n",
                    format!(
                        "description={}\nlicense={}\nlicense-files=[\"LICENSE*\"]\nauthors=[{}]\nkeywords=[{}]\nclassifiers=[\"Programming Language :: Python :: 3\",\"Typing :: Typed\"]\n[project.urls]\nHomepage={}\nRepository={}\nIssues={}\n",
                        quoted(description),
                        quoted(license),
                        list(authors),
                        list(keywords()),
                        quoted(homepage),
                        quoted(repository),
                        quoted(&issues)
                    ),
                )],
            )
        }
        "rust-http" => (
            "Cargo.toml",
            vec![
                (
                    "publish = false\ndescription = \"Experimental source-selected OpenAPI models and validated codecs\"\n",
                    format!(
                        "description = {}\nlicense = {}\nauthors = [{}]\nrepository = {}\n{}keywords = [{}]\n",
                        quoted(description),
                        quoted(license),
                        list(about.authors.iter().map(|author| quoted(author.trim()))),
                        quoted(repository),
                        // Cargo warns about a homepage that is the repository.
                        if homepage == repository {
                            String::new()
                        } else {
                            format!("homepage = {}\n", quoted(homepage))
                        },
                        // crates.io takes no more than five.
                        list(keywords().take(5))
                    ),
                ),
                (
                    "include = [\"src/**\", ",
                    "include = [\"src/**\", \"/LICENSE*\", ".into(),
                ),
            ],
        ),
        "java-http" | "kotlin-http" => {
            let developers: String = people
                .iter()
                .map(|(name, email)| {
                    let email = email.map_or_else(String::new, |email| {
                        format!("<email>{}</email>", xml(email))
                    });
                    format!("<developer><name>{}</name>{email}</developer>", xml(name))
                })
                .collect();
            let scm = xml(repository);
            let git = repository.trim_start_matches("https://");
            let details = format!(
                "<description>{}</description>\n  <url>{}</url>\n  <licenses><license><name>{license}</name><url>https://spdx.org/licenses/{license}.html</url><distribution>repo</distribution></license></licenses>\n  <developers>{developers}</developers>\n  <scm><url>{scm}</url><connection>scm:git:{scm}.git</connection><developerConnection>scm:git:ssh://git@{}.git</developerConnection></scm>",
                xml(description),
                xml(homepage),
                xml(git)
            );
            let details = if is_single(license) {
                details
            } else {
                // Maven has no field for an expression; its name still says it.
                details.replace(
                    &format!("<url>https://spdx.org/licenses/{license}.html</url>"),
                    "<url>https://spdx.org/licenses/</url>",
                )
            };
            let old = if backend.name() == "java-http" {
                "<description>Source-selected exact OpenAPI SDK for Java 21</description>"
            } else {
                "<description>Canonical OpenAPI source-selected native Kotlin/JVM SDK.</description>"
            };
            let end = if backend.name() == "java-http" {
                "  </plugins></build>\n</project>"
            } else {
                "    </plugins>\n  </build>\n</project>"
            };
            let release = end.replace("</project>", MAVEN_RELEASE);
            ("pom.xml", vec![(old, details), (end, release)])
        }
        "csharp-http" => (
            ".csproj",
            vec![
                (
                    "<Description>Source-selected OpenAPI .NET 8 SDK with exact validated JSON codecs.</Description>",
                    format!("<Description>{}</Description>", xml(description)),
                ),
                (
                    "<Authors>Suspect generator</Authors>\n",
                    format!(
                        "<Authors>{}</Authors>\n    <PackageLicenseExpression>{license}</PackageLicenseExpression>\n    <PackageProjectUrl>{}</PackageProjectUrl>\n    <RepositoryUrl>{}</RepositoryUrl>\n    <RepositoryType>git</RepositoryType>\n    <PackageTags>{}</PackageTags>\n",
                        xml(&names().collect::<Vec<_>>().join(";")),
                        xml(homepage),
                        xml(repository),
                        about.keywords.join(";")
                    ),
                ),
            ],
        ),
        "ruby-http" => (
            ".gemspec",
            vec![
                (
                    "'Native Ruby SDK with source-bound HTTP and exact codecs'",
                    ruby(description),
                ),
                (
                    "['SDK package maintainer']\n",
                    format!(
                        "[{}]\n  s.licenses = [{}]\n  s.homepage = {}\n  s.metadata = {{ 'source_code_uri' => {}, 'bug_tracker_uri' => {}, 'rubygems_mfa_required' => 'true' }}\n",
                        list(names().map(|name| ruby(&name))),
                        ruby(license),
                        ruby(homepage),
                        ruby(repository),
                        ruby(&issues)
                    ),
                ),
            ],
        ),
        "php-http" => {
            let authors = people.iter().map(|(name, email)| {
                email.map_or_else(
                    || format!("{{\"name\": {}}}", quoted(name)),
                    |email| {
                        format!(
                            "{{\"name\": {}, \"email\": {}}}",
                            quoted(name),
                            quoted(email)
                        )
                    },
                )
            });
            (
                "composer.json",
                vec![
                    (
                        "\"description\": \"Source-selected typed PHP SDK with checked exact codecs\"",
                        format!("\"description\": {}", quoted(description)),
                    ),
                    (
                        "\"license\": \"proprietary\"",
                        format!(
                            "\"license\": {},\n  \"authors\": [{}],\n  \"homepage\": {},\n  \"keywords\": [{}],\n  \"support\": {{\"source\": {}, \"issues\": {}}}",
                            quoted(license),
                            list(authors),
                            quoted(homepage),
                            list(keywords()),
                            quoted(repository),
                            quoted(&issues)
                        ),
                    ),
                    // Packagist takes the version from the Git tag.
                    (&composer_version, "\n".into()),
                ],
            )
        }
        "dart-http" => {
            let topics = about.keywords.iter().take(5).map(|word| quoted(word));
            let topics = if about.keywords.is_empty() {
                String::new()
            } else {
                format!("topics: [{}]\n", list(topics))
            };
            (
                "pubspec.yaml",
                vec![(
                    "description: Source-selected exact-value native OpenAPI SDK.\npublish_to: none\n",
                    format!(
                        "description: {}\nhomepage: {}\nrepository: {}\nissue_tracker: {}\n{topics}",
                        quoted(description),
                        quoted(homepage),
                        quoted(repository),
                        quoted(&issues)
                    ),
                )],
            )
        }
        "cpp-http" => (
            "CMakeLists.txt",
            vec![(
                " LANGUAGES CXX)",
                format!(
                    " DESCRIPTION {} HOMEPAGE_URL {} LANGUAGES CXX)",
                    quoted(description).replace('$', "\\$"),
                    quoted(homepage).replace('$', "\\$")
                ),
            )],
        ),
        // A Go module and a Swift package are their repository.
        _ => return,
    };
    let file = files
        .iter_mut()
        .find(|file| file.path.ends_with(manifest) && file.path.matches('/').count() == 1)
        .expect("a generated package has its manifest");
    for (old, new) in edits {
        assert!(
            file.content.contains(old),
            "{} has no `{}`",
            file.path,
            old.trim()
        );
        file.content = file.content.replacen(old, &new, 1);
    }
    // PyPI, NuGet and dartdoc show the README without the files next to it.
    if matches!(backend.name(), "python-http" | "csharp-http" | "dart-http")
        && let Some(readme) = files
            .iter_mut()
            .find(|file| file.path.ends_with("/README.md") && file.path.matches('/').count() == 1)
    {
        for name in [crate::first_request::INDEX, crate::first_request::GUIDE] {
            let link = format!("[{name}]({name})");
            readme.content = readme.content.replace(&format!("`{name}`"), &link);
        }
        readme.content = absolute_links(&readme.content, &format!("{repository}/blob/HEAD/"));
    }
}

/// Markdown whose links to files of the package lead to `base` instead.
fn absolute_links(markdown: &str, base: &str) -> String {
    let mut parts = markdown.split("](");
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        text.push_str("](");
        let target = part.split(')').next().unwrap_or_default();
        let file = target.contains('.')
            && target
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/'));
        if file {
            text.push_str(base);
        }
        text.push_str(part);
    }
    text
}

fn is_single(license: &str) -> bool {
    !license.contains([' ', '('])
}

/// Maven Central takes only signed packages, through a plugin of its own. The key
/// comes from `MAVEN_GPG_KEY` and `MAVEN_GPG_PASSPHRASE`, so a CI job needs no
/// keyring, and the account from the server `central` in `settings.xml`.
const MAVEN_RELEASE: &str = r#"  <profiles>
    <!-- mvn deploy -Prelease signs the package and publishes it to Maven Central. -->
    <profile><id>release</id><build><plugins>
      <plugin><groupId>org.apache.maven.plugins</groupId><artifactId>maven-gpg-plugin</artifactId><version>3.2.8</version><configuration><signer>bc</signer></configuration><executions><execution><id>sign</id><goals><goal>sign</goal></goals></execution></executions></plugin>
      <plugin><groupId>org.sonatype.central</groupId><artifactId>central-publishing-maven-plugin</artifactId><version>0.12.0</version><extensions>true</extensions><configuration><publishingServerId>central</publishingServerId><autoPublish>true</autoPublish></configuration></plugin>
    </plugins></build></profile>
  </profiles>
</project>"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn about() -> Publication {
        Publication {
            description: "A client for the widget service".into(),
            license: "MIT".into(),
            authors: vec!["Ada <ada@example.com>".into()],
            repository: "https://github.com/example/widgets".into(),
            repositories: BTreeMap::new(),
            homepage: None,
            keywords: vec!["widgets".into()],
        }
    }

    #[test]
    fn only_links_to_files_become_absolute() {
        assert_eq!(
            absolute_links(
                "[a](API.md) `x[0](1)` [b](https://b.test/) [c](#c) [d](docs/d.rst)",
                "https://x.test/blob/HEAD/"
            ),
            "[a](https://x.test/blob/HEAD/API.md) `x[0](1)` [b](https://b.test/) [c](#c) [d](https://x.test/blob/HEAD/docs/d.rst)"
        );
    }

    #[test]
    fn licences_are_spdx_expressions() {
        for good in ["MIT", "MIT OR Apache-2.0", "(MIT OR GPL-2.0+) AND ISC"] {
            assert!(is_license(good), "{good}");
        }
        for bad in ["", "Apache 2.0", "MIT OR", "(MIT", "MIT)", "see <LICENSE>"] {
            assert!(!is_license(bad), "{bad}");
        }
    }

    #[test]
    fn each_unusable_fact_is_named() {
        assert_eq!(about().error(), None);
        let broken = |change: fn(&mut Publication)| {
            let mut about = about();
            change(&mut about);
            about.error().expect("refused")
        };
        assert!(broken(|a| a.description = "two\nlines".into()).contains("description"));
        assert!(broken(|a| a.license = "Apache 2.0".into()).contains("SPDX"));
        assert!(broken(|a| a.authors.clear()).contains("authors"));
        assert!(broken(|a| a.authors = vec!["Ada <nowhere>".into()]).contains("authors"));
        assert!(broken(|a| a.repository = "git@example.com:a/b".into()).contains("repository"));
        assert!(broken(|a| a.homepage = Some("https://a\"b".into())).contains("homepage"));
        assert!(broken(|a| a.keywords = vec!["Two Words".into()]).contains("keywords"));
        assert!(
            broken(|a| {
                a.repositories
                    .insert("npm".into(), "https://example.com/a".into());
            })
            .contains("no profile `npm`")
        );
    }
}
