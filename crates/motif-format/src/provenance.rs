//! Where a model folder came from in Git: the branch and commit it was read
//! at. Reports stamp this on their output, and reviews compare it. It is
//! read straight from `.git`, so no git binary is needed.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provenance {
    /// The working tree's root.
    pub repository: PathBuf,
    /// The model folder relative to the root, with `/` separators.
    pub path: String,
    /// `None` when HEAD is detached.
    pub branch: Option<String>,
    /// `None` on a branch with no commits yet.
    pub commit: Option<String>,
}

/// Provenance of a model folder, or `None` if it is not inside a Git working tree.
pub fn provenance(dir: &Path) -> Option<Provenance> {
    let dir = dir.canonicalize().ok()?;
    let root = dir.ancestors().find(|a| a.join(".git").exists())?;
    let dot_git = root.join(".git");
    let git_dir = if dot_git.is_file() {
        // A worktree or submodule: `gitdir: <path>`.
        let text = fs::read_to_string(&dot_git).ok()?;
        let p = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
        if p.is_absolute() {
            p
        } else {
            root.join(p)
        }
    } else {
        dot_git
    };
    // Shared refs live in the common dir for worktrees.
    let common = fs::read_to_string(git_dir.join("commondir"))
        .ok()
        .map(|c| git_dir.join(c.trim()))
        .unwrap_or_else(|| git_dir.clone());
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    let (branch, commit) = match head.strip_prefix("ref:") {
        Some(r) => {
            let r = r.trim();
            let commit = resolve(&git_dir, &common, r);
            (
                Some(r.strip_prefix("refs/heads/").unwrap_or(r).to_string()),
                commit,
            )
        }
        None => (None, Some(head.to_string())),
    };
    let path = dir
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    Some(Provenance {
        repository: root.to_path_buf(),
        path,
        branch,
        commit,
    })
}

fn resolve(git_dir: &Path, common: &Path, name: &str) -> Option<String> {
    for base in [git_dir, common] {
        if let Ok(s) = fs::read_to_string(base.join(name)) {
            let s = s.trim();
            return match s.strip_prefix("ref:") {
                Some(next) => resolve(git_dir, common, next.trim()),
                None => Some(s.to_string()),
            };
        }
    }
    let packed = fs::read_to_string(common.join("packed-refs")).ok()?;
    packed.lines().find_map(|l| {
        let (sha, r) = l.split_once(' ')?;
        (r == name && !l.starts_with('#') && !l.starts_with('^')).then(|| sha.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_branch_and_commit_without_git() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let g = root.join(".git");
        fs::create_dir_all(g.join("refs/heads/feature")).unwrap();
        fs::write(g.join("HEAD"), "ref: refs/heads/feature/x\n").unwrap();
        fs::write(g.join("refs/heads/feature/x"), "abc123\n").unwrap();
        let model = root.join("models/enterprise");
        fs::create_dir_all(&model).unwrap();
        let p = provenance(&model).unwrap();
        assert_eq!(p.branch.as_deref(), Some("feature/x"));
        assert_eq!(p.commit.as_deref(), Some("abc123"));
        assert_eq!(p.path, "models/enterprise");

        // Packed refs.
        fs::remove_file(g.join("refs/heads/feature/x")).unwrap();
        fs::write(
            g.join("packed-refs"),
            "# pack-refs\ndef456 refs/heads/feature/x\n",
        )
        .unwrap();
        assert_eq!(
            provenance(&model).unwrap().commit.as_deref(),
            Some("def456")
        );

        // Detached.
        fs::write(g.join("HEAD"), "0123abcd\n").unwrap();
        let p = provenance(&model).unwrap();
        assert_eq!((p.branch, p.commit.as_deref()), (None, Some("0123abcd")));
    }

    #[test]
    fn outside_git_there_is_none() {
        let t = tempfile::tempdir().unwrap();
        // tempdirs are not inside a repository unless TMPDIR is.
        if t.path().ancestors().any(|a| a.join(".git").exists()) {
            return;
        }
        assert!(provenance(t.path()).is_none());
    }
}
