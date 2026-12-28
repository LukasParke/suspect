//! An SDK has thousands of files, and many systems allow a process only 1,024
//! open ones. This is the only test here, because the limit holds for the
//! whole process.
#![cfg(unix)]

use std::path::{Path, PathBuf};

use suspect_artifact::{Artifact, ArtifactBatch};

#[test]
fn a_large_output_needs_few_open_files() {
    let limit = libc::rlimit {
        rlim_cur: 128,
        rlim_max: 128,
    };
    // SAFETY: `limit` is a valid rlimit for the duration of the call.
    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) }, 0);

    let root = tempfile::tempdir().unwrap();
    let files: Vec<_> = (0..1_000)
        .map(|n| {
            let path = PathBuf::from(format!("part{}/file{n}.txt", n % 3));
            (path, n.to_string())
        })
        .collect();
    let batch = ArtifactBatch::prepare(
        root.path(),
        files.iter().map(|(path, content)| Artifact {
            path: Path::new(path),
            content: content.as_bytes(),
        }),
    )
    .unwrap();
    batch.commit().unwrap();
    for (path, content) in &files {
        assert_eq!(
            &std::fs::read_to_string(root.path().join(path)).unwrap(),
            content
        );
    }
}
