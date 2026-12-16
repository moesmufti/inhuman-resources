//! Is there a newer version of this program?
//!
//! `app.sh` puts two things in the program: the git folder that it was built from, and the newest
//! commits that it contains. Somebody else gets the news for that folder: you with `git fetch`, or
//! T3 Code with its "Git fetch interval". This only reads, as a plain file, where `origin/main` is
//! now. No network, and no notice in a program that `app.sh` did not build.

use std::path::Path;

const MAIN: &str = "refs/remotes/origin/main";

/// Was something new published since `app.sh` built this program?
pub fn ready() -> bool {
    let (git, built) = (option_env!("OFFICE_GIT"), option_env!("OFFICE_BUILT"));
    git.zip(built).is_some_and(|(git, built)| newer(Path::new(git), built))
}

fn newer(git: &Path, built: &str) -> bool {
    !built.trim().is_empty() && newest(git).is_some_and(|n| !built.split_whitespace().any(|b| b == n))
}

/// The commit of `origin/main`: in a file of its own, or in the list that git makes of old ones.
fn newest(git: &Path) -> Option<String> {
    if let Ok(commit) = std::fs::read_to_string(git.join(MAIN)) {
        return Some(commit.trim().to_owned());
    }
    let list = std::fs::read_to_string(git.join("packed-refs")).ok()?;
    let commit = list.lines().find_map(|l| l.strip_suffix(MAIN)?.strip_suffix(' '));
    commit.map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parcel_comes_when_main_has_something_new() {
        let git = std::env::temp_dir().join(format!("inhuman-resources-git-{}", std::process::id()));
        std::fs::create_dir_all(git.join("refs/remotes/origin")).unwrap();
        assert!(!newer(&git, "aaa"), "never published");
        std::fs::write(git.join("packed-refs"), format!("# pack-refs\naaa {MAIN}\nccc {MAIN}-old\n")).unwrap();
        assert!(!newer(&git, "aaa\naaa\n"), "the same version");
        assert!(!newer(&git, "bbb\naaa\n"), "built from work that is not published yet");
        assert!(!newer(&git, "\n"), "built outside git");
        std::fs::write(git.join(MAIN), "bbb\n").unwrap();
        assert!(newer(&git, "aaa\naaa\n"), "something new");
        assert!(!newer(&git, "bbb\naaa\n"), "now that work is published");
        std::fs::remove_dir_all(git).unwrap();
    }
}
