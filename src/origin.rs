use anyhow::{Context, Result, bail, ensure};
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    path::{Component, Path},
    process::Command,
};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Origin {
    pub repo: String,
    pub branch: String,
    pub path: String,
}

impl Origin {
    pub fn tracks(&self, resolved: &Origin) -> bool {
        self.repo.eq_ignore_ascii_case(&resolved.repo)
            && self.path == resolved.path
            && (self.branch.is_empty() || self.branch == "HEAD" || self.branch == resolved.branch)
    }
}

pub fn safe_component(part: &str) -> bool {
    #[cfg(windows)]
    {
        let stem = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        if part.ends_with(['.', ' '])
            || part.contains([':', '*', '?', '"', '<', '>', '|'])
            || matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "GIT~1"
            )
            || matches!(
                stem.strip_prefix("COM")
                    .or_else(|| stem.strip_prefix("LPT")),
                Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
            )
        {
            return false;
        }
    }
    !part.is_empty()
        && !matches!(part, "." | "..")
        && !part.eq_ignore_ascii_case(".git")
        && !part.contains(['/', '\\'])
        && !part.chars().any(char::is_control)
}

pub fn relative(s: &str) -> bool {
    s.is_empty() || s.split('/').all(safe_component)
}

pub fn parse_link(input: &str) -> Result<(String, Vec<String>)> {
    let url = Url::parse(input.trim()).context("Enter an HTTPS URL from GitHub or Gitee")?;
    ensure!(
        url.scheme() == "https"
            && matches!(url.host_str(), Some("github.com" | "gitee.com"))
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none(),
        "Use an HTTPS URL from GitHub or Gitee"
    );
    let mut parts: Vec<String> = url
        .path_segments()
        .context("Missing repository")?
        .filter(|v| !v.is_empty())
        .map(|v| Ok(percent_decode_str(v).decode_utf8()?.into_owned()))
        .collect::<Result<_>>()?;
    ensure!(
        parts.len() >= 2 && parts.iter().all(|v| safe_component(v)),
        "Invalid repository path"
    );
    parts[1] = parts[1].trim_end_matches(".git").to_owned();
    ensure!(safe_component(&parts[1]), "Invalid repository name");
    let repo = format!(
        "https://{}/{}/{}",
        url.host_str().unwrap(),
        parts[0],
        parts[1]
    );
    let tail = if parts.len() == 2 {
        Vec::new()
    } else {
        ensure!(
            parts.len() >= 4 && matches!(parts[2].as_str(), "tree" | "blob"),
            "Use a URL for a repository, skill directory, or file"
        );
        parts.split_off(3)
    };
    Ok((repo, tail))
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() && self.branch.is_empty() {
            return f.write_str(&self.repo);
        }
        let Ok(mut url) = Url::parse(&self.repo) else {
            return f.write_str(&self.repo);
        };
        if let Ok(mut segments) = url.path_segments_mut() {
            segments.push(if self.path.ends_with(".md") {
                "blob"
            } else {
                "tree"
            });
            segments.extend(
                if self.branch.is_empty() {
                    "HEAD"
                } else {
                    &self.branch
                }
                .split('/'),
            );
            segments.extend(self.path.split('/').filter(|p| !p.is_empty()));
        }
        f.write_str(url.as_str())
    }
}

pub fn git_origin(path: &Path) -> Option<Origin> {
    let dir = if path.is_dir() { path } else { path.parent()? };
    let top = dir.ancestors().find(|p| p.join(".git").exists())?;
    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git")
            .current_dir(top)
            .args(["-c", "core.fsmonitor=false"])
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .args(args)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    let raw = git(&["remote", "get-url", "origin"])?;
    let https = raw
        .strip_prefix("git@")
        .and_then(|s| s.split_once(':'))
        .map(|(host, path)| format!("https://{host}/{path}"))
        .unwrap_or(raw);
    let (repo, tail) = parse_link(&https).ok()?;
    if !tail.is_empty() {
        return None;
    }
    let subpath = path
        .strip_prefix(top)
        .ok()?
        .to_str()?
        .replace(std::path::MAIN_SEPARATOR, "/");
    if !relative(&subpath) {
        return None;
    }
    let manifest = if path.is_dir() {
        path.join("SKILL.md")
    } else {
        path.to_path_buf()
    };
    let file = manifest
        .strip_prefix(top)
        .ok()?
        .to_str()?
        .replace(std::path::MAIN_SEPARATOR, "/");
    git(&[
        "--literal-pathspecs",
        "ls-files",
        "--error-unmatch",
        "--",
        &file,
    ])?;
    let upstream = git(&["rev-parse", "--symbolic-full-name", "@{upstream}"])
        .filter(|r| r.starts_with("refs/remotes/origin/"))
        .or_else(|| {
            let branch = git(&["symbolic-ref", "--short", "HEAD"])?;
            let reference = format!("refs/remotes/origin/{branch}");
            git(&["show-ref", "--verify", "--quiet", &reference])?;
            Some(reference)
        })
        .or_else(|| git(&["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"]))?;
    let branch = upstream.strip_prefix("refs/remotes/origin/")?.to_owned();
    let entry = git(&["--literal-pathspecs", "ls-tree", &upstream, "--", &file])?;
    if !entry.starts_with("100644 blob ") && !entry.starts_with("100755 blob ") {
        return None;
    }
    Some(Origin {
        repo,
        branch,
        path: subpath,
    })
}

pub fn id_for(path: &Path, fallback: &str) -> Result<String> {
    let name = match path.components().next_back() {
        Some(Component::Normal(name)) => name
            .to_str()
            .context("The skill path contains invalid characters")?,
        None => fallback,
        _ => bail!("Invalid skill path"),
    };
    ensure!(
        safe_component(name) && !name.starts_with('.'),
        "Invalid skill directory name {name}"
    );
    Ok(name.to_owned())
}

#[cfg(all(test, windows))]
#[test]
fn windows_install_names_must_be_regular_filesystem_names() {
    for name in [
        "C:", "CON.txt", "nul", "LPT¹", "a:stream", ".git.", "name ", "a?b",
    ] {
        assert!(!safe_component(name), "{name}");
    }
    assert!(relative("skills/会议 notes/SKILL.md"));
}
