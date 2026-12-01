//! A PR or a commit a check's note cites, confirmed with `gh` (the duck-os's `mcp_proof.py`): a
//! PR merged, a commit on the default branch. `run` is faked: nothing here calls git or GitHub.

use std::collections::HashMap;

use argos_core::proof::{GH_TIMEOUT_SECS, Need, NeedKind, Verdict, judged, remote_repo, verdict};

const CWD: &str = "/w/oficina";

fn remote() -> Vec<String> {
    argv(&["git", "-C", CWD, "remote", "get-url", "origin"])
}

fn view(repo: &str) -> Vec<String> {
    argv(&[
        "gh",
        "repo",
        "view",
        repo,
        "--json",
        "defaultBranchRef",
        "-q",
        ".defaultBranchRef.name",
    ])
}

fn pr_view(reference: &str, repo: &str) -> Vec<String> {
    argv(&[
        "gh", "pr", "view", reference, "-R", repo, "--json", "state", "-q", ".state",
    ])
}

fn compare(sha: &str) -> Vec<String> {
    argv(&[
        "gh",
        "api",
        &format!("repos/dono-x/oficina/compare/main...{sha}"),
        "-q",
        ".status",
    ])
}

fn login() -> Vec<String> {
    argv(&["gh", "api", "user", "-q", ".login"])
}

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// A runner that answers what the map says, as the program prints it (the rule trims it, as the
/// duck-os's `_out`), and none otherwise; every call is kept.
struct Fake {
    answers: HashMap<Vec<String>, String>,
    calls: Vec<Vec<String>>,
}

impl Fake {
    fn new(answers: &[(Vec<String>, &str)]) -> Fake {
        Fake {
            answers: answers
                .iter()
                .map(|(k, v)| (k.clone(), v.to_string()))
                .collect(),
            calls: Vec::new(),
        }
    }

    fn run(&mut self) -> impl FnMut(&[String]) -> Option<String> + '_ {
        |a: &[String]| {
            self.calls.push(a.to_vec());
            self.answers.get(a).cloned()
        }
    }
}

fn base() -> Vec<(Vec<String>, &'static str)> {
    vec![
        (remote(), "git@github.com:dono-x/oficina.git\n"),
        (view("dono-x/oficina"), "main\n"),
    ]
}

fn with(mut more: Vec<(Vec<String>, &'static str)>) -> Fake {
    let mut all = base();
    all.append(&mut more);
    Fake::new(&all)
}

fn pr(reference: &str, repo: Option<&str>) -> Need {
    Need {
        kind: NeedKind::Pr,
        reference: reference.into(),
        repo: repo.map(str::to_string),
    }
}

fn commit(reference: &str) -> Need {
    Need {
        kind: NeedKind::Commit,
        reference: reference.into(),
        repo: None,
    }
}

#[test]
fn the_repository_of_a_github_remote_by_ssh_or_https() {
    assert_eq!(
        remote_repo("git@github.com:dono-x/oficina.git\n").as_deref(),
        Some("dono-x/oficina")
    );
    assert_eq!(
        remote_repo("https://github.com/dono-x/loja").as_deref(),
        Some("dono-x/loja")
    );
    assert_eq!(
        remote_repo("https://github.com/dono-x/loja/").as_deref(),
        Some("dono-x/loja")
    );
    assert_eq!(remote_repo("https://gitlab.com/x/y.git"), None);
    assert_eq!(remote_repo(""), None);
}

#[test]
fn a_pr_merged_is_a_yes() {
    let mut f = with(vec![(pr_view("218", "dono-x/oficina"), "MERGED\n")]);
    assert_eq!(verdict(&pr("218", None), CWD, &mut f.run()), Verdict::Yes);
}

#[test]
fn a_pr_open_is_a_no() {
    let mut f = with(vec![(pr_view("218", "dono-x/oficina"), "OPEN\n")]);
    assert_eq!(verdict(&pr("218", None), CWD, &mut f.run()), Verdict::No);
}

#[test]
fn a_pr_found_nowhere_is_unknown() {
    let mut f = with(vec![]);
    assert_eq!(
        verdict(&pr("218", None), CWD, &mut f.run()),
        Verdict::Unknown
    );
}

#[test]
fn owner_and_name_is_looked_up_as_is_and_a_bare_name_under_the_folder_s_owner() {
    let mut f = with(vec![
        (view("dono-x/loja"), "main\n"),
        (pr_view("60", "dono-x/loja"), "MERGED\n"),
    ]);
    assert_eq!(
        verdict(&pr("60", Some("dono-x/loja")), CWD, &mut f.run()),
        Verdict::Yes
    );
    // owner/name never asks the folder's remote
    assert!(!f.calls.contains(&remote()));
    assert_eq!(
        verdict(&pr("60", Some("loja")), CWD, &mut f.run()),
        Verdict::Yes
    );
}

#[test]
fn a_commit_on_the_default_branch_is_a_yes() {
    for status in ["behind\n", "identical\n"] {
        let mut f = with(vec![(compare("a5f3670b"), status)]);
        assert_eq!(
            verdict(&commit("a5f3670b"), CWD, &mut f.run()),
            Verdict::Yes,
            "{status}"
        );
    }
}

#[test]
fn a_commit_off_the_branch_or_nowhere_is_unknown() {
    for more in [
        vec![(compare("a5f3670b"), "ahead\n")],
        vec![(compare("a5f3670b"), "diverged\n")],
        vec![],
    ] {
        let mut f = with(more);
        assert_eq!(
            verdict(&commit("a5f3670b"), CWD, &mut f.run()),
            Verdict::Unknown
        );
    }
}

#[test]
fn a_word_that_is_no_repository_proves_nothing() {
    // "rodei o passo #2": `passo` is no repository, and the folder's PR #2 is no proof of it.
    let mut f = with(vec![(pr_view("2", "dono-x/oficina"), "MERGED\n")]);
    assert_eq!(
        verdict(&pr("2", Some("passo")), CWD, &mut f.run()),
        Verdict::Unknown
    );
    assert!(!f.calls.contains(&view("dono-x/oficina")));
}

#[test]
fn with_no_remote_the_owner_is_his_gh_login() {
    let other = argv(&["git", "-C", "/w", "remote", "get-url", "origin"]);
    let mut f = Fake::new(&[
        (login(), "dono-x\n"),
        (view("dono-x/loja"), "main\n"),
        (pr_view("338", "dono-x/loja"), "MERGED\n"),
    ]);
    assert_eq!(
        verdict(&pr("338", Some("loja")), "/w", &mut f.run()),
        Verdict::Yes
    );
    assert!(f.calls.contains(&other));
    // nothing names a repository
    assert_eq!(
        verdict(&pr("338", None), "/w", &mut f.run()),
        Verdict::Unknown
    );
}

#[test]
fn a_gh_that_fails_confirms_nothing() {
    let mut nothing = |_: &[String]| None;
    assert_eq!(
        verdict(&pr("218", Some("dono-x/oficina")), CWD, &mut nothing),
        Verdict::Unknown
    );
    assert_eq!(
        verdict(&commit("a5f3670b"), CWD, &mut nothing),
        Verdict::Unknown
    );
}

#[test]
fn judged_splits_what_holds_from_what_is_against() {
    let mut f = with(vec![
        (pr_view("218", "dono-x/oficina"), "MERGED\n"),
        (pr_view("219", "dono-x/oficina"), "OPEN\n"),
    ]);
    let needs = [pr("218", None), pr("219", None), commit("c9ea0b31")];
    assert_eq!(
        judged(&needs, CWD, &mut f.run()),
        (vec![needs[0].clone()], vec![needs[1].clone()])
    );
}

#[test]
fn each_call_of_gh_has_the_duck_os_s_fifteen_seconds() {
    assert_eq!(GH_TIMEOUT_SECS, 15);
}
