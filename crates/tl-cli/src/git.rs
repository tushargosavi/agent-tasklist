use anyhow::{Context, Result};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct GitHeadInfo {
    pub sha: String,
    pub branch: Option<String>,
    pub message: Option<String>,
}

pub fn detect_head() -> Result<GitHeadInfo> {
    let sha = run_git(&["rev-parse", "HEAD"])
        .context("failed to detect git HEAD (pass commit SHA explicitly if not in a git repo)")?;
    let branch = run_git(&["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .filter(|b| b != "HEAD" && !b.is_empty());
    let message = run_git(&["log", "-1", "--pretty=%s"])
        .ok()
        .filter(|m| !m.is_empty());

    Ok(GitHeadInfo {
        sha,
        branch,
        message,
    })
}

fn run_git(args: &[&str]) -> Result<String> {
    let out = Command::new("git").args(args).output()?;
    if !out.status.success() {
        anyhow::bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
