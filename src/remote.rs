use crate::{
    files,
    gitskills::GitSkills,
    inventory::{MAX_REPO_HINTS, Skill, declared_name},
    origin::{Origin, id_for, parse_link, relative, safe_component},
    platform,
    proxy::{self, Route},
    store::Record,
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{Read, Seek, Write},
    path::{Component, Path},
    process::{Child, Command, Output, Stdio},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use url::Url;

type Stop<'a> = Option<&'a dyn Fn() -> bool>;
const JSON_OUTPUT_LIMIT: u64 = 64 * 1024 * 1024;
const SLOW_TRANSFER_BYTES: &str = "65536";
const SLOW_TRANSFER_SECONDS: &str = "3";

#[derive(Debug)]
struct TransportFailure(String);

impl std::fmt::Display for TransportFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for TransportFailure {}

#[derive(Debug)]
struct ResponseTooLarge(u64);

impl std::fmt::Display for ResponseTooLarge {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "API response exceeded {} bytes", self.0)
    }
}

impl std::error::Error for ResponseTooLarge {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RouteAttempt {
    Only,
    WithFallback,
    Final,
}

fn routed<T>(
    host: &str,
    stop: Stop<'_>,
    attempt: impl FnMut(&Route, RouteAttempt) -> Result<T>,
) -> Result<T> {
    let routes = proxy::routes_for(host);
    try_routes(host, &routes, stop, attempt)
}

fn try_routes<T>(
    host: &str,
    routes: &[Route],
    stop: Stop<'_>,
    mut attempt: impl FnMut(&Route, RouteAttempt) -> Result<T>,
) -> Result<T> {
    let only_route = routes.len() == 1;
    let mut routes = routes.iter().peekable();
    loop {
        let route = routes.next().context("No network route available")?;
        ensure!(!stop.is_some_and(|stop| stop()), "Origin lookup stopped");
        let kind = if routes.peek().is_some() {
            RouteAttempt::WithFallback
        } else if only_route {
            RouteAttempt::Only
        } else {
            RouteAttempt::Final
        };
        match attempt(route, kind) {
            Ok(value) => {
                proxy::record_success(host, route);
                return Ok(value);
            }
            Err(error) if error.is::<TransportFailure>() => {
                proxy::record_failure(host, route);
                if kind != RouteAttempt::WithFallback || stop.is_some_and(|stop| stop()) {
                    return Err(error.context(format!("{} connection failed", route.label())));
                }
            }
            Err(error) => return Err(error),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Forge {
    pub get: fn(&Url, Stop<'_>) -> Result<Value>,
}

fn github_token() -> Option<String> {
    ["GH_TOKEN", "GITHUB_TOKEN"].iter().find_map(|key| {
        std::env::var(key)
            .ok()
            .filter(|v| !v.is_empty() && !v.chars().any(char::is_control))
    })
}

fn public_json(url: &Url, stop: Stop<'_>) -> Result<Value> {
    let host = url.host_str().context("Missing service hostname")?;
    let token = match host {
        "api.github.com" => github_token(),
        "gitee.com" => std::env::var("GITEE_TOKEN").ok(),
        _ => bail!("Unknown remote service"),
    };
    let token = token
        .as_deref()
        .filter(|token| !token.is_empty() && !token.chars().any(char::is_control));
    routed(host, stop, |route, attempt| {
        request_json(url, token, stop, route, attempt)
    })
}

#[cfg(windows)]
fn private_windows_tls() -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let executable = std::env::current_exe().ok()?;
    let directory = executable.parent()?.join("tls");
    let helper = directory.join("curl.exe");
    let ca_file = directory.join("windows-trusted-roots.pem");
    (helper.is_file() && ca_file.is_file()).then_some((helper, ca_file))
}

fn curl_command() -> Command {
    #[cfg(windows)]
    if let Some((helper, ca_file)) = private_windows_tls() {
        let mut command = Command::new(helper);
        command.args(["-q", "--ca-native", "--cacert"]).arg(ca_file);
        return command;
    }
    let mut command = Command::new("curl");
    command.arg("-q");
    command
}

fn fetch_gitskills(url: &Url, limit: u64, stop: Stop<'_>) -> Result<Option<Vec<u8>>> {
    let host = url.host_str().context("Missing index hostname")?;
    routed(host, stop, |route, attempt| {
        let mut command = curl_command();
        command
            .env("LC_ALL", "C")
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            .env_remove("GITEE_TOKEN")
            .stdin(Stdio::null())
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--proto",
                if url.scheme() == "http" {
                    "=http"
                } else {
                    "=https"
                },
                "--connect-timeout",
                if attempt == RouteAttempt::WithFallback {
                    "1"
                } else {
                    "2"
                },
                "--max-time",
                "2",
                "--max-filesize",
                &limit.to_string(),
                "--url",
                url.as_str(),
            ]);
        route.apply(&mut command);
        if url.scheme() == "http" {
            // The configured index accepts HTTP only on an explicit IP loopback origin.
            command.args(["--noproxy", "*"]);
        }
        let output = capture_command(&mut command, stop, Some(limit))?;
        if output.status.success() {
            return Ok(Some(output.stdout));
        }
        let message = String::from_utf8_lossy(&output.stderr);
        if output.status.code() == Some(22) && message.contains("returned error: 404") {
            return Ok(None);
        }
        if curl_transport_failure(output.status.code()) {
            return Err(TransportFailure(format!("GitSkills index · {}", message.trim())).into());
        }
        bail!("GitSkills index · {}", message.trim())
    })
}

fn curl_transport_failure(code: Option<i32>) -> bool {
    matches!(
        code,
        Some(5 | 6 | 7 | 18 | 28 | 35 | 52 | 55 | 56 | 60 | 92 | 97)
    )
}

fn request_json(
    url: &Url,
    token: Option<&str>,
    stop: Stop<'_>,
    route: &Route,
    attempt: RouteAttempt,
) -> Result<Value> {
    let host = url.host_str().context("Missing service hostname")?;
    let mut command = curl_command();
    command.env("LC_ALL", "C").args([
        "--silent",
        "--show-error",
        "--fail",
        "--compressed",
        "--proto",
        "=https",
        "--connect-timeout",
        "8",
        "--max-time",
        "25",
        "--max-filesize",
        &JSON_OUTPUT_LIMIT.to_string(),
        "--user-agent",
        "Squirrel-Skill-Manager",
        "--header",
        "Accept: application/json",
        "--header",
        "@-",
        "--url",
        url.as_str(),
    ]);
    if attempt == RouteAttempt::WithFallback {
        command.args([
            "--speed-limit",
            SLOW_TRANSFER_BYTES,
            "--speed-time",
            SLOW_TRANSFER_SECONDS,
        ]);
    } else if attempt == RouteAttempt::Only {
        command.args([
            "--retry",
            "1",
            "--retry-delay",
            "1",
            "--retry-max-time",
            "30",
        ]);
    }
    route.apply(&mut command);
    if let Some(token) = token {
        let mut headers = tempfile::tempfile()?;
        writeln!(headers, "Authorization: Bearer {token}")?;
        headers.rewind()?;
        command.stdin(headers);
    } else {
        command.stdin(Stdio::null());
    }
    let result = capture_command(&mut command, stop, Some(JSON_OUTPUT_LIMIT))
        .context("Could not read the remote API")?;
    if !result.status.success() {
        let message = format!(
            "{host} · {}",
            String::from_utf8_lossy(&result.stderr).trim()
        );
        if result.status.code() == Some(63) {
            return Err(ResponseTooLarge(JSON_OUTPUT_LIMIT).into());
        }
        if curl_transport_failure(result.status.code()) {
            return Err(TransportFailure(message).into());
        }
        bail!("{message}");
    }
    serde_json::from_slice(&result.stdout).with_context(|| format!("{host} returned invalid JSON"))
}

impl Default for Forge {
    fn default() -> Self {
        Self { get: public_json }
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use std::cell::Cell;

    fn two_routes() -> Vec<Route> {
        let route = proxy::routes_for("localhost").remove(0);
        vec![route.clone(), route]
    }

    #[test]
    fn tries_one_alternate_for_a_transport_failure() -> Result<()> {
        let mut attempts = 0;
        let answer = try_routes(
            "slow-transfer.invalid",
            &two_routes(),
            None,
            |_, attempt| {
                attempts += 1;
                if attempt == RouteAttempt::WithFallback {
                    return Err(TransportFailure("slow transfer".into()).into());
                }
                assert!(attempt == RouteAttempt::Final);
                Ok("response")
            },
        )?;
        assert_eq!(answer, "response");
        assert_eq!(attempts, 2);
        Ok(())
    }

    #[test]
    fn preserves_http_failures_and_cancellation_without_switching() {
        assert!(curl_transport_failure(Some(28)));
        assert!(!curl_transport_failure(Some(22)));
        assert!(git_transport_failure(
            "Operation too slow. Less than 65536 bytes/sec"
        ));
        assert!(!git_transport_failure(
            "The requested URL returned error: 429"
        ));

        let routes = two_routes();
        let mut attempts = 0;
        let result: Result<()> = try_routes("http-failure.invalid", &routes, None, |_, _| {
            attempts += 1;
            bail!("HTTP 403")
        });
        assert_eq!(attempts, 1);
        assert_eq!(result.unwrap_err().to_string(), "HTTP 403");

        let cancelled = Cell::new(false);
        let mut attempts = 0;
        let result: Result<()> = try_routes(
            "canceled-transfer.invalid",
            &routes,
            Some(&|| cancelled.get()),
            |_, _| {
                attempts += 1;
                cancelled.set(true);
                Err(TransportFailure("slow transfer".into()).into())
            },
        );
        assert_eq!(attempts, 1);
        assert!(result.is_err());
    }

    #[test]
    fn oversized_stdout_fixture() -> Result<()> {
        if std::env::var_os("SQU_TEST_OVERSIZED_STDOUT").is_some() {
            std::io::stdout().write_all(&[b'x'; 1024])?;
        }
        Ok(())
    }

    #[test]
    fn capture_rejects_oversized_decoded_output() -> Result<()> {
        let mut child = Command::new(std::env::current_exe()?);
        child.args([
            "--exact",
            "remote::transport_tests::oversized_stdout_fixture",
            "--nocapture",
        ]);
        child.env("SQU_TEST_OVERSIZED_STDOUT", "1");
        let error = capture_command(&mut child, None, Some(256)).unwrap_err();
        assert!(error.is::<ResponseTooLarge>());
        Ok(())
    }
}

fn endpoint(repo: &str, path: &[&str]) -> Result<Url> {
    let (normalized, tail) = parse_link(repo)?;
    ensure!(
        tail.is_empty() && normalized == repo,
        "Invalid repository origin"
    );
    let web = Url::parse(repo)?;
    let mut api = Url::parse(if web.host_str() == Some("github.com") {
        "https://api.github.com"
    } else {
        "https://gitee.com/api/v5"
    })?;
    api.path_segments_mut()
        .unwrap()
        .push("repos")
        .extend(web.path_segments().unwrap())
        .extend(path.iter().copied());
    Ok(api)
}

#[derive(Clone, Debug, Deserialize)]
struct Node {
    path: String,
    mode: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
}

#[derive(Debug)]
pub struct Catalog {
    repo: String,
    branch: String,
    nodes: Vec<Node>,
    git: Option<TempDir>,
    history_complete: bool,
}

#[derive(Clone, Debug)]
pub struct Choice {
    pub name: String,
    pub id: String,
    pub origin: Origin,
    snapshot: Option<Arc<Catalog>>,
}

impl Catalog {
    fn git_dir(repo: &str, branch: &str) -> Result<Self> {
        endpoint(repo, &[])?;
        let tmp = tempfile::tempdir()?;
        let branch = if branch.is_empty() { "HEAD" } else { branch };
        ensure!(
            !branch.starts_with('-') && !branch.contains([':', '\0']),
            "Invalid Git ref"
        );
        run_git(tmp.path(), &["init", "--bare", "--quiet"], None)?;
        run_git(
            tmp.path(),
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                "--depth=1",
                "--",
                repo,
                branch,
            ],
            None,
        )?;
        Self::git_tree(repo, branch, tmp, "FETCH_HEAD", None)
    }

    fn git_tip(repo: &str, branch: &str, done: &dyn Fn() -> bool) -> Result<Self> {
        endpoint(repo, &[])?;
        let tmp = tempfile::tempdir()?;
        let stop = Some(done);
        let branch = if branch.is_empty() || branch == "HEAD" {
            let output = run_git(
                tmp.path(),
                &["ls-remote", "--symref", "--exit-code", "--", repo, "HEAD"],
                stop,
            )?;
            std::str::from_utf8(&output)?
                .lines()
                .find_map(|line| {
                    line.strip_prefix("ref: refs/heads/")?
                        .strip_suffix("\tHEAD")
                })
                .context("Could not identify the default branch")?
                .to_owned()
        } else {
            branch.to_owned()
        };
        ensure!(
            !branch.starts_with('-') && !branch.contains([':', '\0']),
            "Invalid Git ref"
        );
        run_git(tmp.path(), &["init", "--bare", "--quiet"], stop)?;
        run_git(
            tmp.path(),
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                "--depth=1",
                "--filter=blob:none",
                "--",
                repo,
                &branch,
            ],
            stop,
        )?;
        Self::git_tree(repo, &branch, tmp, "FETCH_HEAD", stop)
    }
    fn git_history(repo: &str, branch: &str, done: &dyn Fn() -> bool) -> Result<Self> {
        endpoint(repo, &[])?;
        let mut args = vec![
            "clone",
            "--quiet",
            "--bare",
            "--single-branch",
            "--no-tags",
            "--filter=blob:none",
        ];
        if !branch.is_empty() && branch != "HEAD" {
            ensure!(
                !branch.starts_with('-') && !branch.contains([':', '\0']),
                "Invalid Git ref"
            );
            args.extend(["--branch", branch]);
        }
        let tmp = clone_git_repository(repo, &args, Some(done))?;
        let branch = run_git(tmp.path(), &["symbolic-ref", "--short", "HEAD"], Some(done))?;
        let mut catalog = Self::git_tree(
            repo,
            std::str::from_utf8(&branch)?.trim(),
            tmp,
            "HEAD",
            Some(done),
        )?;
        catalog.history_complete = true;
        Ok(catalog)
    }
    fn git_tree(repo: &str, branch: &str, tmp: TempDir, rev: &str, stop: Stop<'_>) -> Result<Self> {
        let tree = run_git(tmp.path(), &["ls-tree", "-r", "-z", rev], stop)?;
        let mut nodes = Vec::new();
        for item in tree.split(|c| *c == 0).filter(|b| !b.is_empty()) {
            let (header, path) = std::str::from_utf8(item)?
                .split_once('\t')
                .context("Invalid Git tree entry")?;
            let mut parts = header.split_whitespace();
            nodes.push(Node {
                path: path.into(),
                mode: parts.next().context("Missing Git file mode")?.into(),
                kind: parts.next().context("Missing Git object type")?.into(),
                sha: parts.next().context("Missing Git object ID")?.into(),
            });
        }
        nodes.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Self {
            repo: repo.into(),
            branch: branch.into(),
            nodes,
            git: Some(tmp),
            history_complete: false,
        })
    }
    fn origin(&self, path: &str) -> Origin {
        Origin {
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            path: path.to_owned(),
        }
    }
    fn node(&self, path: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.path == path)
    }
    fn manifests(&self, prefix: &str, nested: bool) -> Vec<&Node> {
        let mut result = Vec::new();
        let mut ordered: Vec<_> = self
            .nodes
            .iter()
            .filter(|n| {
                let path = Path::new(&n.path);
                n.kind == "blob"
                    && matches!(n.mode.as_str(), "100644" | "100755")
                    && path.starts_with(prefix)
                    && skill_manifest(path, prefix)
            })
            .collect();
        ordered.sort_by_cached_key(|n| Path::new(&n.path).components().count());
        for n in ordered {
            let p = Path::new(&n.path);
            let manifest = p.file_name().is_some_and(|s| s == "SKILL.md");
            if !(nested && manifest)
                && result.iter().any(|parent: &&Node| {
                    Path::new(&parent.path)
                        .file_name()
                        .is_some_and(|s| s == "SKILL.md")
                        && p.starts_with(Path::new(&parent.path).parent().unwrap())
                })
            {
                continue;
            }
            result.push(n);
        }
        result
    }

    fn members(&self, path: &str) -> Result<Vec<(&Node, String)>> {
        ensure!(relative(path), "Invalid skill subpath");
        let flat = self.node(path).is_some_and(|n| n.kind == "blob");
        let mut files = Vec::new();
        for n in &self.nodes {
            let rel = if flat {
                if n.path != path {
                    continue;
                }
                "SKILL.md"
            } else if path.is_empty() {
                &n.path
            } else if let Some(rel) = n.path.strip_prefix(path).and_then(|p| p.strip_prefix('/')) {
                rel
            } else {
                continue;
            };
            if n.kind == "tree" || rel.is_empty() {
                continue;
            }
            ensure!(
                relative(rel) && n.kind == "blob",
                "The skill contains an unreadable entry at {}",
                n.path
            );
            files.push((n, rel.to_owned()));
        }
        ensure!(
            files
                .iter()
                .any(|(n, p)| p == "SKILL.md" && matches!(n.mode.as_str(), "100644" | "100755")),
            "No valid skill at this remote path"
        );
        Ok(files)
    }
}

fn content_key(members: &[(&Node, String)]) -> String {
    let mut h = Sha256::new();
    for (node, path) in members {
        for field in [path, &node.mode, &node.sha] {
            h.update(field.as_bytes());
            h.update([0]);
        }
    }
    format!("{:x}", h.finalize())
}

// Prove equality for regular files. All other cases use the original materialized comparison.
fn matches_local_files(local: &Path, members: &[(&Node, String)]) -> Result<bool> {
    let mut expected = HashMap::with_capacity(members.len());
    for (node, path) in members {
        if !matches!(node.mode.as_str(), "100644" | "100755")
            || node.sha.len() != 40
            || expected.insert(Path::new(path), *node).is_some()
        {
            return Ok(false);
        }
    }
    for entry in files::entries(local, false) {
        let (file, relative) = entry?;
        let meta = fs::symlink_metadata(&file)?;
        if meta.is_dir() {
            continue;
        }
        let Some(node) = expected.remove(relative.as_path()) else {
            return Ok(false);
        };
        if !meta.is_file() || (cfg!(unix) && platform::executable(&meta) != (node.mode == "100755"))
        {
            return Ok(false);
        }
        let mut blob = sha1::Sha1::new();
        blob.update(format!("blob {}\0", meta.len()));
        std::io::copy(&mut fs::File::open(file)?, &mut blob)?;
        if format!("{:x}", blob.finalize()) != node.sha {
            return Ok(false);
        }
    }
    Ok(expected.is_empty())
}

fn skill_manifest(path: &Path, prefix: &str) -> bool {
    if path.file_name().is_some_and(|name| name == "SKILL.md") {
        return true;
    }
    path.extension().is_some_and(|ext| ext == "md")
        && (path == Path::new(prefix)
            || path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "skills"))
        && path.file_stem().is_some_and(|stem| {
            !matches!(
                stem.to_string_lossy().to_ascii_lowercase().as_str(),
                "readme" | "changelog" | "license"
            )
        })
}

// Only automatic discovery has a deadline. Stop Git's HTTPS helpers with their parent.
fn command_output(command: &mut Command, stop: Stop<'_>) -> Result<Output> {
    capture_command(command, stop, None)
}

fn stop_child(child: &mut Child) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process_group};
        let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    }
    #[cfg(windows)]
    {
        // taskkill /T includes the Git transport helpers created by this child.
        let _ = Command::new("taskkill.exe")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    child.wait()?;
    Ok(())
}

fn capture_command(
    command: &mut Command,
    stop: Stop<'_>,
    max_stdout: Option<u64>,
) -> Result<Output> {
    if stop.is_none() && max_stdout.is_none() {
        return Ok(command.output()?);
    }
    ensure!(!stop.is_some_and(|stop| stop()), "Origin lookup stopped");
    // Files let the child write freely while we poll for cancellation, even for a large Git tree.
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    let mut child = command
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if stop.is_some_and(|stop| stop()) {
            stop_child(&mut child)?;
            bail!("Origin lookup stopped");
        }
        if let Some(limit) = max_stdout
            && stdout.metadata()?.len() > limit
        {
            stop_child(&mut child)?;
            return Err(ResponseTooLarge(limit).into());
        }
        thread::sleep(Duration::from_millis(25));
    };
    fn contents(file: &mut fs::File, limit: Option<u64>) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        file.rewind()?;
        if let Some(limit) = limit {
            file.take(limit + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > limit {
                return Err(ResponseTooLarge(limit).into());
            }
        } else {
            file.read_to_end(&mut bytes)?;
        }
        Ok(bytes)
    }
    Ok(Output {
        status,
        stdout: contents(&mut stdout, max_stdout)?,
        stderr: contents(&mut stderr, None)?,
    })
}

fn run_git(dir: &Path, args: &[&str], stop: Stop<'_>) -> Result<Vec<u8>> {
    if matches!(args.first().copied(), Some("fetch" | "ls-remote"))
        && let Some(url) = args
            .iter()
            .find_map(|arg| Url::parse(arg).ok().filter(|url| url.scheme() == "https"))
        && let Some(host) = url.host_str()
    {
        return routed(host, stop, |route, attempt| {
            run_git_command(
                dir,
                args,
                stop,
                Some(route),
                attempt == RouteAttempt::WithFallback,
            )
        });
    }
    run_git_command(dir, args, stop, None, false)
}

fn clone_git_repository(repo: &str, args: &[&str], stop: Stop<'_>) -> Result<TempDir> {
    let url = Url::parse(repo)?;
    let host = url.host_str().context("Missing Git service hostname")?;
    let mut args = args.to_vec();
    args.extend(["--", repo, "."]);
    routed(host, stop, |route, attempt| {
        let dir = tempfile::tempdir()?;
        run_git_command(
            dir.path(),
            &args,
            stop,
            Some(route),
            attempt == RouteAttempt::WithFallback,
        )?;
        Ok(dir)
    })
}

fn git_transport_failure(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    !message.contains("requested url returned error:")
        && !message.contains("authentication failed")
        && !message.contains("proxy authentication")
        && [
            "could not resolve",
            "failed to connect",
            "could not connect",
            "connection timed out",
            "operation timed out",
            "operation too slow",
            "connection reset",
            "empty reply from server",
            "failure when receiving data",
            "ssl certificate problem",
            "ssl connect error",
            "schannel:",
            "http/2 stream",
            "curl 18",
            "curl 28",
            "curl 35",
            "curl 52",
            "curl 55",
            "curl 56",
            "curl 60",
            "curl 92",
        ]
        .iter()
        .any(|reason| message.contains(reason))
}

fn run_git_command(
    dir: &Path,
    args: &[&str],
    stop: Stop<'_>,
    route: Option<&Route>,
    can_switch: bool,
) -> Result<Vec<u8>> {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let (speed, seconds) = if can_switch {
        (SLOW_TRANSFER_BYTES, SLOW_TRANSFER_SECONDS)
    } else {
        ("1000", "15")
    };
    let mut command = Command::new("git");
    #[cfg(windows)]
    if route.is_some()
        && let Some((_, ca_file)) = private_windows_tls()
    {
        // Git uses a separate TLS stack. Keep the CA override scoped to this HTTPS child.
        let mut ca_setting = std::ffi::OsString::from("http.sslCAInfo=");
        ca_setting.push(ca_file);
        command
            .args([
                "-c",
                "http.sslBackend=openssl",
                "-c",
                "http.sslVerify=true",
                "-c",
            ])
            .arg(ca_setting)
            .env_remove("GIT_SSL_NO_VERIFY")
            .env_remove("GIT_SSL_CAINFO");
    }
    command
        .current_dir(dir)
        .args([
            "-c",
            &format!("core.hooksPath={null}"),
            "-c",
            "credential.helper=",
            "-c",
            &format!("http.lowSpeedLimit={speed}"),
            "-c",
            &format!("http.lowSpeedTime={seconds}"),
        ])
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "https")
        .env("GIT_CONFIG_GLOBAL", null)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null());
    if let Some(route) = route {
        route.apply(&mut command);
    }
    let output = command_output(&mut command, stop)?;
    if !output.status.success() {
        let message = format!("Git · {}", String::from_utf8_lossy(&output.stderr).trim());
        if route.is_some() && git_transport_failure(&message) {
            return Err(TransportFailure(message).into());
        }
        bail!("{message}");
    }
    Ok(output.stdout)
}

fn api_unavailable(error: &anyhow::Error) -> bool {
    if error.is::<TransportFailure>() {
        return true;
    }
    let message = format!("{error:#}");
    [
        "returned error: 403",
        "returned error: 429",
        "returned error: 5",
        "curl: (5)",
        "curl: (6)",
        "curl: (7)",
        "curl: (28)",
        "curl: (52)",
        "curl: (56)",
    ]
    .iter()
    .any(|hint| message.contains(hint))
}

fn read_catalog<T>(cat: &Catalog, mut read: impl FnMut(&Catalog) -> Result<T>) -> Result<T> {
    match read(cat) {
        Err(e) if cat.git.is_none() && api_unavailable(&e) => {
            read(&Catalog::git_dir(&cat.repo, &cat.branch)?)
        }
        result => result,
    }
}

#[derive(Debug)]
struct TruncatedTree;

impl std::fmt::Display for TruncatedTree {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("The server returned an incomplete repository tree")
    }
}

impl std::error::Error for TruncatedTree {}

impl Forge {
    fn branch(&self, repo: &str, stop: Stop<'_>) -> Result<String> {
        let data = (self.get)(&endpoint(repo, &[])?, stop)?;
        Ok(data["default_branch"]
            .as_str()
            .context("Could not identify the default branch")?
            .to_owned())
    }

    pub fn catalog(&self, repo: &str, branch: &str) -> Result<Catalog> {
        endpoint(repo, &[])?;
        match self.catalog_http(repo, branch, None) {
            Err(e) if api_unavailable(&e) => Catalog::git_dir(repo, branch).with_context(|| {
                format!("The API is unavailable ({e}) and the Git fallback failed")
            }),
            result => result,
        }
    }

    fn catalog_http(&self, repo: &str, branch: &str, stop: Stop<'_>) -> Result<Catalog> {
        let branch = if branch.is_empty() || branch == "HEAD" {
            self.branch(repo, stop)?
        } else {
            branch.to_owned()
        };
        let mut url = endpoint(repo, &["git", "trees", &branch])?;
        url.query_pairs_mut().append_pair("recursive", "1");
        let mut data = (self.get)(&url, stop)?;
        ensure!(data["truncated"] != true, TruncatedTree);
        let mut nodes: Vec<Node> = serde_json::from_value(
            data.get_mut("tree")
                .context("The server did not return a repository tree")?
                .take(),
        )?;
        nodes.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Catalog {
            repo: repo.to_owned(),
            branch,
            nodes,
            git: None,
            history_complete: false,
        })
    }

    fn blob(&self, cat: &Catalog, node: &Node) -> Result<Vec<u8>> {
        ensure!(safe_component(&node.sha), "Invalid file revision");
        if let Some(dir) = &cat.git {
            return run_git(dir.path(), &["cat-file", "blob", &node.sha], None);
        }
        let data = (self.get)(&endpoint(&cat.repo, &["git", "blobs", &node.sha])?, None)?;
        ensure!(
            data["encoding"] == "base64",
            "The server did not return the full file"
        );
        let content = data["content"].as_str().context("Missing file content")?;
        let bytes = STANDARD.decode(
            content
                .bytes()
                .filter(|c| !c.is_ascii_whitespace())
                .collect::<Vec<_>>(),
        )?;
        if let Some(size) = data["size"].as_u64() {
            ensure!(size == bytes.len() as u64, "Incomplete file download");
        }
        Ok(bytes)
    }

    fn choice(&self, cat: &Catalog, node: &Node) -> Result<Choice> {
        ensure!(relative(&node.path), "Invalid remote skill path");
        let p = Path::new(&node.path);
        let dir = p.file_name().is_some_and(|s| s == "SKILL.md");
        let path = if dir { p.parent().unwrap() } else { p };
        let fallback = cat.repo.rsplit('/').next().unwrap();
        let mut id = if dir {
            id_for(path, fallback)?
        } else {
            p.file_stem()
                .and_then(|s| s.to_str())
                .context("Invalid skill name")?
                .to_owned()
        };
        let bytes = self.blob(cat, node)?;
        let name = declared_name(std::str::from_utf8(&bytes)?).unwrap_or_else(|| id.clone());
        if path.as_os_str().is_empty() && safe_component(&name) && !name.starts_with('.') {
            id = name.clone();
        }
        Ok(Choice {
            name,
            id,
            origin: cat.origin(path.to_str().context("Invalid path")?),
            snapshot: None,
        })
    }

    pub fn resolve(
        &self,
        link: &str,
        mut progress: impl FnMut(Option<(usize, usize)>),
    ) -> Result<Vec<Choice>> {
        let (repo, tail) = parse_link(link)?;
        let (cat, prefix) = if tail.is_empty() {
            (self.catalog(&repo, "")?, String::new())
        } else {
            let mut found = None;
            let mut last = None;
            for i in 1..=tail.len() {
                match self.catalog(&repo, &tail[..i].join("/")) {
                    Ok(cat) => {
                        found = Some((cat, tail[i..].join("/")));
                        break;
                    }
                    Err(e) => {
                        let cause = format!("{e:#}");
                        let missing =
                            cause.contains("404") || cause.contains("couldn't find remote ref");
                        last = Some(e);
                        if !missing {
                            break;
                        }
                    }
                }
            }
            found.ok_or_else(|| last.unwrap_or_else(|| anyhow!("Remote branch not found")))?
        };
        let mut choices = read_catalog(&cat, |c| {
            let manifests = c.manifests(&prefix, false);
            let total = manifests.len();
            ensure!(total > 0, "No skills found at this URL");
            let mut choices = Vec::with_capacity(total);
            progress(Some((0, total)));
            for node in manifests {
                let choice = self.choice(c, node).inspect_err(|_| progress(None))?;
                choices.push(choice);
                progress(Some((choices.len(), total)));
            }
            Ok(choices)
        })?;
        let snapshot = Arc::new(cat);
        for choice in &mut choices {
            choice.snapshot = Some(Arc::clone(&snapshot));
        }
        Ok(choices)
    }

    pub fn materialize(&self, cat: &Catalog, path: &str) -> Result<TempDir> {
        let stage = tempfile::tempdir()?;
        let mut links = Vec::new();
        for (node, rel) in cat.members(path)? {
            let dest = stage.path().join(&rel);
            fs::create_dir_all(dest.parent().unwrap())?;
            let bytes = self.blob(cat, node)?;
            if node.mode == "120000" {
                let target = String::from_utf8(bytes)?;
                let mut depth = Path::new(&rel).components().count() - 1;
                for part in Path::new(&target).components() {
                    match part {
                        Component::Normal(n) => {
                            ensure!(n.to_str().is_some_and(safe_component), "Invalid link");
                            depth += 1;
                        }
                        Component::ParentDir if depth > 0 => depth -= 1,
                        Component::CurDir => (),
                        _ => bail!("Remote link at {rel} points outside the skill directory"),
                    }
                }
                links.push((dest, target));
            } else {
                ensure!(
                    matches!(node.mode.as_str(), "100644" | "100755"),
                    "Unsupported file mode"
                );
                let mut file = fs::File::create_new(dest)?;
                file.write_all(&bytes)?;
                platform::set_git_mode(&file, node.mode == "100755")?;
            }
        }
        let root = stage.path().canonicalize()?;
        // A Windows link needs the target type, including when the target is another link.
        while !links.is_empty() {
            let count = links.len();
            let mut waiting = Vec::new();
            for (dest, target) in links {
                let real = match dest.parent().unwrap().join(&target).canonicalize() {
                    Ok(real) => real,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        waiting.push((dest, target));
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                };
                ensure!(
                    real.starts_with(&root),
                    "Remote link points outside the skill directory"
                );
                platform::link(Path::new(&target), &dest, real.is_dir())?;
                ensure!(
                    dest.canonicalize()?.starts_with(&root),
                    "Remote link points outside the skill directory"
                );
            }
            ensure!(
                waiting.len() < count,
                "Remote skill contains a broken or cyclic link"
            );
            links = waiting;
        }
        Ok(stage)
    }

    pub fn fetch(&self, origin: &Origin) -> Result<(TempDir, Record)> {
        let cat = self.catalog(&origin.repo, &origin.branch)?;
        self.fetch_from(&cat, origin)
    }

    pub fn fetch_choice(&self, choice: &Choice) -> Result<(TempDir, Record)> {
        match &choice.snapshot {
            Some(cat) => self.fetch_from(cat, &choice.origin),
            None => self.fetch(&choice.origin),
        }
    }

    fn fetch_from(&self, cat: &Catalog, origin: &Origin) -> Result<(TempDir, Record)> {
        read_catalog(cat, |c| {
            let record = Record {
                origin: origin.clone(),
                baseline: Some(content_key(&c.members(&origin.path)?)),
                automatic: false,
            };
            Ok((self.materialize(c, &origin.path)?, record))
        })
    }

    pub fn update_key(
        &self,
        cat: &Catalog,
        local: &Path,
        record: &Record,
    ) -> Result<Option<String>> {
        let members = cat.members(&record.origin.path)?;
        let key = content_key(&members);
        if let Some(old) = &record.baseline {
            return Ok((old != &key).then_some(key));
        }
        if matches_local_files(local, &members).unwrap_or(false) {
            return Ok(None);
        }
        let remote = read_catalog(cat, |c| self.materialize(c, &record.origin.path))?;
        Ok((files::digest(local, false)? != files::digest(remote.path(), false)?).then_some(key))
    }
}

pub struct Manifests {
    repo: String,
    branch: String,
    tips: HashMap<String, Vec<String>>,
    past: HashMap<String, Option<String>>,
    historical: bool,
    loading_history: Mutex<()>,
}

impl Manifests {
    fn from_catalog(cat: &Catalog, done: &dyn Fn() -> bool) -> Result<Self> {
        let mut versions = HashMap::new();
        let mut tips: HashMap<String, Vec<String>> = HashMap::new();
        for n in cat.manifests("", true) {
            ensure!(relative(&n.path), "Invalid remote skill path");
            tips.entry(n.sha.clone()).or_default().push(n.path.clone());
            versions.insert(n.path.clone(), HashSet::new());
        }
        if cat.history_complete
            && let Some(dir) = &cat.git
            && !versions.is_empty()
        {
            let mut moved = HashSet::new();
            let patterns = [":(glob)**/SKILL.md", ":(glob)**/skills/*.md"];
            git_revisions(dir.path(), &patterns, false, done, |file, oid, renamed| {
                if let Some(ids) = versions.get_mut(file) {
                    ids.insert(oid.into());
                    if renamed {
                        moved.insert(file.to_owned());
                    }
                }
            })?;
            // Only paths that Git actually saw move need an individual walk across former names.
            for file in moved {
                let ids = versions.get_mut(&file).unwrap();
                git_revisions(dir.path(), &[&file], true, done, |past, oid, _| {
                    if skill_manifest(Path::new(past), "") {
                        ids.insert(oid.into());
                    }
                })?;
            }
        }
        let mut past = HashMap::new();
        for (path, hashes) in versions {
            ensure!(!done(), "Origin lookup stopped");
            for oid in hashes {
                past.entry(oid)
                    .and_modify(|unique| *unique = None)
                    .or_insert_with(|| Some(path.clone()));
            }
        }
        Ok(Self {
            repo: cat.repo.clone(),
            branch: cat.branch.clone(),
            tips,
            past,
            historical: cat.history_complete,
            loading_history: Mutex::new(()),
        })
    }

    pub fn needs_history(&self, oid: &str) -> bool {
        !self.historical && !self.tips.is_empty() && !self.tips.contains_key(oid)
    }

    pub fn origin(&self, oid: &str) -> Option<Origin> {
        let file = match self.tips.get(oid).map(Vec::as_slice) {
            Some([file]) => file.as_str(),
            Some(_) => return None,
            None => self.past.get(oid)?.as_deref()?,
        };
        let path = if file == "SKILL.md" {
            ""
        } else {
            file.strip_suffix("/SKILL.md").unwrap_or(file)
        };
        Some(Origin {
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            path: path.to_owned(),
        })
    }
}

fn git_revisions(
    dir: &Path,
    paths: &[&str],
    follow: bool,
    done: &dyn Fn() -> bool,
    mut visit: impl FnMut(&str, &str, bool),
) -> Result<()> {
    let mut args = Vec::new();
    if follow {
        args.push("--literal-pathspecs");
    }
    args.extend([
        "log",
        "-m",
        "--raw",
        "--no-abbrev",
        "--find-renames=100%",
        "--format=",
        "-z",
    ]);
    args.push(if follow { "--follow" } else { "--full-history" });
    args.extend(["HEAD", "--"]);
    args.extend_from_slice(paths);
    let log = run_git(dir, &args, Some(done))?;
    // Raw -z records have a header and a pathname. Renames carry the old and new paths.
    let mut fields = log.split(|&byte| byte == 0);
    while let Some(header) = fields.next().filter(|v| !v.is_empty()) {
        let mut header = std::str::from_utf8(header)?.split_ascii_whitespace();
        let mode = header.nth(1);
        let oid = header.nth(1).context("Missing Git history object ID")?;
        let renamed = header.next().is_some_and(|status| status.starts_with('R'));
        let file = fields
            .nth(usize::from(renamed))
            .context("Missing Git history path")?;
        if matches!(mode, Some("100644" | "100755")) {
            visit(std::str::from_utf8(file)?, oid, renamed);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Index {
    Code,
    Name,
    Collections,
    Readme,
    Commits,
}

const MAX_INDEX_REPOS: usize = 5;
const TREE_API_BUDGET: Duration = Duration::from_secs(9);
const EXACT_PATH_BUDGET: Duration = Duration::from_secs(2);
const SPECULATIVE_HISTORY_BUDGET: Duration = Duration::from_secs(8);
type Repository = (String, String);
type GitCatalog = fn(&str, &str, &dyn Fn() -> bool) -> Result<Catalog>;

struct Candidate {
    repo: Repository,
    exact_blob: bool,
    manifest_path: Option<String>,
    stale_path: bool,
    loose_name: bool,
    named: bool,
}

fn admit(checked: &mut Vec<Repository>, repo: &Repository) -> bool {
    if checked.len() == MAX_INDEX_REPOS || checked.iter().any(|r| r.0.eq_ignore_ascii_case(&repo.0))
    {
        return false;
    }
    checked.push(repo.clone());
    true
}

#[derive(Default)]
struct SearchCache {
    manifests: BTreeMap<Repository, Arc<Manifests>>,
    loading_trees: HashMap<Repository, Arc<Mutex<()>>>,
    stars: HashMap<String, Option<u64>>,
    default_branches: HashMap<String, String>,
    confirmed_collections: HashSet<Repository>,
}

fn lookup_lock<'a>(
    lock: &'a Mutex<()>,
    done: &dyn Fn() -> bool,
) -> Result<std::sync::MutexGuard<'a, ()>> {
    loop {
        ensure!(!done(), "Origin lookup stopped");
        match lock.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(std::sync::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(25)),
            Err(e) => bail!("Could not lock the repository lookup: {e}"),
        }
    }
}

impl SearchCache {
    fn rank(&self, repo: &str) -> (Reverse<Option<u64>>, String) {
        let name = repo.to_ascii_lowercase();
        (Reverse(self.stars.get(&name).copied().flatten()), name)
    }

    fn sort_candidates(&self, candidates: &mut [Candidate]) {
        candidates.sort_by_cached_key(|c| {
            let (stars, name) = self.rank(&c.repo.0);
            (c.loose_name, stars, !c.exact_blob, !c.named, name)
        });
    }
}

#[derive(Clone)]
pub struct Search {
    forge: Forge,
    cache: Arc<Mutex<SearchCache>>,
    code_search: bool,
    tip: GitCatalog,
    history: GitCatalog,
    gitskills: Option<Arc<GitSkills>>,
}

impl Search {
    pub fn new(forge: Forge) -> Self {
        Self {
            forge,
            cache: Arc::default(),
            code_search: github_token().is_some(),
            tip: Catalog::git_tip,
            history: Catalog::git_history,
            gitskills: if cfg!(test) {
                None
            } else {
                GitSkills::configured().map(Arc::new)
            },
        }
    }

    pub fn uses_code_search(&self) -> bool {
        self.code_search
    }

    pub fn cached_origin(&self, oid: &str, previous: Option<&Origin>) -> Option<Origin> {
        let cache = self.cache.lock().unwrap();
        if let Some(old) = previous
            && !cache
                .manifests
                .values()
                .any(|index| index.origin(oid).is_some_and(|found| old.tracks(&found)))
        {
            return None;
        }
        cache
            .manifests
            .values()
            .filter_map(|index| index.origin(oid))
            .min_by_key(|o| (cache.rank(&o.repo), o.branch.clone(), o.path.clone()))
    }

    pub fn outranks(&self, repo: &str, other: &str) -> bool {
        let cache = self.cache.lock().unwrap();
        cache.rank(repo) < cache.rank(other)
    }

    fn metadata(&self, repo: &str, done: &dyn Fn() -> bool) -> Result<Value> {
        let data = (self.forge.get)(&endpoint(repo, &[])?, Some(done));
        let stars = data
            .as_ref()
            .ok()
            .and_then(|d| d["stargazers_count"].as_u64());
        let mut cache = self.cache.lock().unwrap();
        let repo = repo.to_ascii_lowercase();
        cache
            .stars
            .entry(repo.clone())
            .and_modify(|count| *count = stars.or(*count))
            .or_insert(stars);
        if let Some(branch) = data
            .as_ref()
            .ok()
            .and_then(|d| d["default_branch"].as_str())
        {
            cache.default_branches.insert(repo, branch.to_owned());
        }
        data
    }

    fn ensure_stars(&self, repo: &str, done: &dyn Fn() -> bool) {
        if !done()
            && !self
                .cache
                .lock()
                .unwrap()
                .stars
                .contains_key(&repo.to_ascii_lowercase())
        {
            let _ = self.metadata(repo, done);
        }
    }

    pub fn confirm_collection(&self, origin: &Origin) -> Option<Arc<Manifests>> {
        let key = (origin.repo.clone(), origin.branch.clone());
        let mut cache = self.cache.lock().unwrap();
        let index = cache
            .manifests
            .get(&key)
            .filter(|index| index.tips.values().flatten().nth(1).is_some())
            .cloned()?;
        cache.confirmed_collections.insert(key);
        Some(index)
    }

    pub fn confirmed_collection_origin(&self, oid: &str) -> Option<Origin> {
        let cache = self.cache.lock().unwrap();
        cache
            .confirmed_collections
            .iter()
            .filter_map(|key| cache.manifests.get(key)?.origin(oid))
            .min_by_key(|o| (cache.rank(&o.repo), o.branch.clone(), o.path.clone()))
    }

    fn remember(
        &self,
        candidate: &(String, String),
        cat: &Catalog,
        done: &dyn Fn() -> bool,
    ) -> Result<Arc<Manifests>> {
        let index = Arc::new(Manifests::from_catalog(cat, done)?);
        let mut cache = self.cache.lock().unwrap();
        let repos = &mut cache.manifests;
        let resolved = (cat.repo.clone(), cat.branch.clone());
        let current = repos.entry(resolved).or_insert_with(|| index.clone());
        if index.historical && !current.historical {
            *current = index;
        }
        let current = current.clone();
        repos.insert(candidate.clone(), current.clone());
        Ok(current)
    }

    pub fn with_history(
        &self,
        index: &Manifests,
        done: &dyn Fn() -> bool,
    ) -> Result<Arc<Manifests>> {
        let key = (index.repo.clone(), index.branch.clone());
        let cached = || {
            self.cache
                .lock()
                .unwrap()
                .manifests
                .get(&key)
                .filter(|i| i.historical)
                .cloned()
        };
        if let Some(full) = cached() {
            return Ok(full);
        }
        let _loading = lookup_lock(&index.loading_history, done)?;
        if let Some(full) = cached() {
            return Ok(full);
        }
        let cat = (self.history)(&index.repo, &index.branch, done)?;
        self.remember(&key, &cat, done)
    }

    fn load_tree(&self, candidate: &Repository, done: &dyn Fn() -> bool) -> Result<Arc<Manifests>> {
        let (repo, branch) = candidate;
        let deadline = Instant::now() + TREE_API_BUDGET;
        let api_done = || done() || Instant::now() >= deadline;
        let resolved = if branch.is_empty() || branch == "HEAD" {
            let cached = self
                .cache
                .lock()
                .unwrap()
                .default_branches
                .get(&repo.to_ascii_lowercase())
                .cloned();
            cached.map(Ok).unwrap_or_else(|| {
                self.metadata(repo, &api_done).and_then(|data| {
                    data["default_branch"]
                        .as_str()
                        .map(str::to_owned)
                        .context("Could not identify the default branch")
                })
            })
        } else {
            Ok(branch.clone())
        };
        let key = (repo.clone(), resolved.as_ref().unwrap_or(branch).clone());
        let gate = self
            .cache
            .lock()
            .unwrap()
            .loading_trees
            .entry(key.clone())
            .or_default()
            .clone();
        let _loading = lookup_lock(&gate, done)?;
        {
            let mut cache = self.cache.lock().unwrap();
            if let Some(index) = cache.manifests.get(&key).cloned() {
                cache.manifests.insert(candidate.clone(), index.clone());
                cache.loading_trees.remove(&key);
                return Ok(index);
            }
        }
        let tree = resolved.and_then(|name| self.forge.catalog_http(repo, &name, Some(&api_done)));
        let cat = match tree {
            Err(e)
                if !done()
                    && (api_unavailable(&e)
                        || e.is::<TruncatedTree>()
                        || e.is::<ResponseTooLarge>()
                        || Instant::now() >= deadline) =>
            {
                (self.tip)(repo, &key.1, done).with_context(|| {
                    format!("The API tree could not be read ({e}) and Git tip verification failed")
                })?
            }
            result => result?,
        };
        let index = self.remember(candidate, &cat, done)?;
        self.cache.lock().unwrap().loading_trees.remove(&key);
        Ok(index)
    }

    fn verify(
        &self,
        candidate: &(String, String),
        skill: &Skill,
        history: bool,
        done: &dyn Fn() -> bool,
    ) -> Result<()> {
        let cached = self.cache.lock().unwrap().manifests.get(candidate).cloned();
        let index = if let Some(index) = cached {
            index
        } else if history {
            // A failed tree request already contributed its error in the first pass.
            return Ok(());
        } else {
            self.load_tree(candidate, done)?
        };
        if !index.tips.is_empty() {
            self.ensure_stars(&candidate.0, done);
        }
        if history && index.needs_history(&skill.manifest_oid) {
            self.with_history(&index, done)?;
        }
        Ok(())
    }

    // Keep trying other candidates after an error. Report it only if nothing verifies.
    fn check(
        &self,
        candidates: &[(String, String)],
        skill: &Skill,
        done: &dyn Fn() -> bool,
        error: &mut Option<anyhow::Error>,
    ) {
        for candidate in candidates {
            if done() {
                break;
            }
            if let Err(e) = self.verify(candidate, skill, false, done) {
                *error = Some(e);
            }
        }
    }

    fn check_histories(
        &self,
        candidates: &[Repository],
        skill: &Skill,
        trusted: impl Fn(&Repository) -> bool,
        speculative_deadline: &OnceLock<Instant>,
        done: &dyn Fn() -> bool,
        error: &mut Option<anyhow::Error>,
    ) {
        for candidate in candidates {
            if done() {
                break;
            }
            if let Some(best) = self.cached_origin(&skill.manifest_oid, None)
                && self.outranks(&best.repo, &candidate.0)
            {
                continue;
            }
            let index = self.cache.lock().unwrap().manifests.get(candidate).cloned();
            let Some(index) = index.filter(|index| index.needs_history(&skill.manifest_oid)) else {
                continue;
            };
            let result = if trusted(candidate) {
                self.with_history(&index, done)
            } else {
                let deadline = *speculative_deadline
                    .get_or_init(|| Instant::now() + SPECULATIVE_HISTORY_BUDGET);
                let stop = || done() || Instant::now() >= deadline;
                self.with_history(&index, &stop).map_err(|e| {
                    if !done() && Instant::now() >= deadline {
                        anyhow!("Speculative repository history exceeded its verification budget")
                    } else {
                        e
                    }
                })
            };
            if let Err(e) = result {
                *error = Some(e);
            }
        }
    }

    fn hints(
        &self,
        skill: &Skill,
        collections: &[(String, String)],
        previous: Option<&Origin>,
        speculative_deadline: &OnceLock<Instant>,
        done: impl Fn() -> bool,
    ) -> Result<Option<Origin>> {
        let mut candidates = Vec::new();
        let links = skill
            .github_repos
            .iter()
            .map(|url| (url.clone(), String::new()));
        let saved_repo = previous.map(|o| (o.repo.clone(), o.branch.clone()));
        for candidate in saved_repo
            .into_iter()
            .chain(links)
            .chain(collections.iter().cloned())
        {
            if !candidates.iter().any(|r: &Repository| {
                r.0.eq_ignore_ascii_case(&candidate.0)
                    && (r.1 == candidate.1 || candidate.1.is_empty())
            }) {
                candidates.push(candidate);
                if candidates.len() == MAX_REPO_HINTS {
                    break;
                }
            }
        }
        let mut error = None;
        self.check(&candidates, skill, &done, &mut error);
        // A recheck must verify the saved path even if a higher-star competitor already matched.
        let (saved, others) = candidates.split_at(usize::from(previous.is_some()));
        if let Some(repo) = saved.first()
            && !done()
            && let Err(e) = self.verify(repo, skill, true, &done)
        {
            error = Some(e);
        }
        self.check_histories(
            others,
            skill,
            |repo| {
                collections
                    .iter()
                    .any(|known| known.0.eq_ignore_ascii_case(&repo.0))
            },
            speculative_deadline,
            &done,
            &mut error,
        );
        match self.cached_origin(&skill.manifest_oid, None) {
            Some(origin) => Ok(Some(origin)),
            None => error.map_or(Ok(None), Err),
        }
    }

    fn index_page(&self, index: Index, term: &str, done: &dyn Fn() -> bool) -> Result<Value> {
        let mut url = Url::parse(match index {
            Index::Code => "https://api.github.com/search/code",
            Index::Commits => "https://api.github.com/search/commits",
            Index::Name | Index::Collections | Index::Readme => {
                "https://api.github.com/search/repositories"
            }
        })?;
        let term = term.replace(['"', '\\'], " ");
        let query = match index {
            Index::Code => format!("\"{term}\" in:file,path filename:SKILL.md"),
            Index::Name => format!("\"{term}\" in:name"),
            Index::Collections => format!("\"{term}\" topic:agent-skills in:readme"),
            Index::Readme => format!("\"{term}\" in:description,readme"),
            Index::Commits => format!("\"{term}\" skill"),
        };
        url.query_pairs_mut()
            .append_pair("q", &query)
            .append_pair("per_page", "25");
        if matches!(index, Index::Name | Index::Collections | Index::Readme) {
            url.query_pairs_mut()
                .append_pair("sort", "stars")
                .append_pair("order", "desc");
        }
        (self.forge.get)(&url, Some(done))
    }

    fn candidates(
        &self,
        index: Index,
        skill: &Skill,
        data: Value,
    ) -> Result<(Vec<Candidate>, bool)> {
        let rows = data["items"]
            .as_array()
            .context("Could not read GitHub search results")?;
        let same_name = |name: &str| {
            name.eq_ignore_ascii_case(&skill.name) || name.eq_ignore_ascii_case(&skill.id)
        };
        let mut ranked = Vec::new();
        let mut cache = self.cache.lock().unwrap();
        for row in rows {
            let repo = match index {
                Index::Code | Index::Commits => &row["repository"],
                Index::Name | Index::Collections | Index::Readme => row,
            };
            let full = repo["full_name"]
                .as_str()
                .context("Missing GitHub repository name")?;
            let same_blob =
                index == Index::Code && row["sha"].as_str() == Some(&skill.manifest_oid);
            let path = row["path"].as_str();
            let same_dir = row["path"]
                .as_str()
                .and_then(|p| p.strip_suffix("/SKILL.md"))
                .and_then(|dir| dir.rsplit('/').next())
                .is_some_and(same_name);
            let same_repo = full.rsplit('/').next().is_some_and(same_name);
            let url = format!("https://github.com/{full}");
            if let Some(stars) = repo["stargazers_count"].as_u64() {
                cache.stars.insert(url.to_ascii_lowercase(), Some(stars));
            }
            ranked.push(Candidate {
                repo: (
                    url,
                    repo["default_branch"].as_str().unwrap_or("").to_owned(),
                ),
                exact_blob: same_blob,
                manifest_path: path
                    .filter(|p| {
                        same_blob && (*p == "SKILL.md" || p.ends_with("/SKILL.md")) && relative(p)
                    })
                    .map(str::to_owned),
                stale_path: false,
                loose_name: index == Index::Name && !same_repo,
                named: same_dir || same_repo,
            });
        }
        cache.sort_candidates(&mut ranked);
        if index == Index::Code {
            ranked.sort_by_key(|c| !c.exact_blob);
        }
        Ok((ranked, data["incomplete_results"] == true))
    }

    fn indexed_path_is_stale(
        &self,
        candidate: &Candidate,
        skill: &Skill,
        done: &dyn Fn() -> bool,
    ) -> bool {
        let Some(path) = candidate.manifest_path.as_deref() else {
            return false;
        };
        if self
            .cache
            .lock()
            .unwrap()
            .manifests
            .contains_key(&candidate.repo)
        {
            return false;
        }
        let (repo, branch) = &candidate.repo;
        let mut parts = vec!["contents"];
        parts.extend(path.split('/'));
        let Ok(mut url) = endpoint(repo, &parts) else {
            return false;
        };
        if !branch.is_empty() && branch != "HEAD" {
            url.query_pairs_mut().append_pair("ref", branch);
        }
        let cutoff = Instant::now() + EXACT_PATH_BUDGET;
        let path_done = || done() || Instant::now() >= cutoff;
        match (self.forge.get)(&url, Some(&path_done)) {
            Ok(value) => value["sha"]
                .as_str()
                .is_some_and(|sha| sha != skill.manifest_oid),
            Err(error) => format!("{error:#}").contains("returned error: 404"),
        }
    }

    fn verify_tip_candidate(
        &self,
        repository: &Repository,
        stale_paths: &HashSet<String>,
        skill: &Skill,
        done: &dyn Fn() -> bool,
    ) -> Result<()> {
        let name = repository.0.to_ascii_lowercase();
        if stale_paths.contains(&name)
            && let Some(best) = self.cached_origin(&skill.manifest_oid, None)
        {
            self.ensure_stars(&repository.0, done);
            let cache = self.cache.lock().unwrap();
            if matches!(cache.stars.get(&name), Some(Some(_)))
                && cache.rank(&best.repo) < cache.rank(&repository.0)
            {
                return Ok(());
            }
        }
        self.verify(repository, skill, false, done)
    }

    fn github_name(
        &self,
        skill: &Skill,
        term: &str,
        checked: &Mutex<Vec<Repository>>,
        saw_candidates: &AtomicBool,
        done: &(dyn Fn() -> bool + Sync),
    ) -> (Vec<Candidate>, Option<anyhow::Error>) {
        let mut hits = Vec::new();
        let mut error = None;
        let mut tried = false;
        thread::scope(|scope| {
            let mut commits = None;
            for index in [
                Index::Code,
                Index::Name,
                Index::Collections,
                Index::Readme,
                Index::Commits,
            ] {
                if done() {
                    error.get_or_insert_with(|| anyhow!("GitHub candidate search timed out"));
                    break;
                }
                if index == Index::Code && !self.code_search {
                    continue;
                }
                // Overlap the commit index with the two README searches, but admit candidates in order.
                if index == Index::Collections {
                    commits = Some(scope.spawn(|| self.index_page(Index::Commits, term, done)));
                }
                let page = match index {
                    Index::Commits => commits.take().unwrap().join().unwrap(),
                    _ => self.index_page(index, term, done),
                };
                let (mut page, partial) =
                    match page.and_then(|page| self.candidates(index, skill, page)) {
                        Ok(page) => page,
                        Err(e) => {
                            error = Some(e);
                            continue;
                        }
                    };
                if partial {
                    error = Some(anyhow!("GitHub search returned incomplete results"));
                }
                if !page.is_empty() {
                    saw_candidates.store(true, Ordering::Relaxed);
                }
                // A stale code-index path can be a rename, so keep the repository in the
                // ranked candidates but let the other index queries run before loading its tree.
                if !tried && let Some(candidate) = page.first_mut().filter(|c| !c.loose_name) {
                    candidate.stale_path = self.indexed_path_is_stale(candidate, skill, done);
                    if !candidate.stale_path && admit(&mut checked.lock().unwrap(), &candidate.repo)
                    {
                        tried = true;
                        self.check(
                            std::slice::from_ref(&candidate.repo),
                            skill,
                            done,
                            &mut error,
                        );
                    }
                }
                hits.extend(page);
            }
        });
        if !tried {
            self.cache.lock().unwrap().sort_candidates(&mut hits);
            if let Some(candidate) = hits.iter().find(|candidate| !candidate.stale_path)
                && !done()
                && admit(&mut checked.lock().unwrap(), &candidate.repo)
            {
                self.check(
                    std::slice::from_ref(&candidate.repo),
                    skill,
                    done,
                    &mut error,
                );
            }
        }
        (hits, error)
    }

    fn gitskills_candidates(&self, skill: &Skill, done: &dyn Fn() -> bool) -> Vec<Candidate> {
        let Some(index) = &self.gitskills else {
            return Vec::new();
        };
        let deadline = Instant::now() + Duration::from_secs(3);
        let stop = || done() || Instant::now() >= deadline;
        let Ok(hits) = index.lookup(&skill.manifest_oid, |url, limit| {
            fetch_gitskills(url, limit, Some(&stop))
        }) else {
            return Vec::new();
        };
        self.rank_gitskills(hits)
    }

    fn rank_gitskills(&self, mut hits: Vec<crate::gitskills::Hit>) -> Vec<Candidate> {
        let mut cache = self.cache.lock().unwrap();
        hits.sort_by_cached_key(|hit| {
            let repo = hit.repo.to_ascii_lowercase();
            let stars = cache.stars.get(&repo).copied().flatten().or(hit.stars);
            (Reverse(stars), repo, hit.manifest_path.clone())
        });
        let mut seen = HashSet::new();
        hits.into_iter()
            .filter_map(|hit| {
                let repo = hit.repo.to_ascii_lowercase();
                if !seen.insert(repo.clone()) {
                    return None;
                }
                if hit.stars.is_some() {
                    let stars = cache.stars.entry(repo).or_default();
                    *stars = stars.or(hit.stars);
                }
                Some(Candidate {
                    repo: (hit.repo, String::new()),
                    exact_blob: true,
                    loose_name: false,
                    named: false,
                    manifest_path: Some(hit.manifest_path),
                    stale_path: false,
                })
            })
            .take(2)
            .collect()
    }

    pub fn discover(
        &self,
        skill: &Skill,
        collections: &[Repository],
        previous: Option<&Origin>,
        done: impl Fn() -> bool + Sync,
    ) -> Result<Option<Origin>> {
        if previous.is_none()
            && let Some(origin) = self.confirmed_collection_origin(&skill.manifest_oid)
        {
            return Ok(Some(origin));
        }
        let indexed = if previous.is_none() {
            self.gitskills_candidates(skill, &done)
        } else {
            Vec::new()
        };
        if !indexed.is_empty() {
            let deadline = Instant::now() + Duration::from_secs(7);
            let stop = || done() || Instant::now() >= deadline;
            for candidate in &indexed {
                if stop() {
                    break;
                }
                if self
                    .cached_origin(&skill.manifest_oid, None)
                    .is_some_and(|best| self.outranks(&best.repo, &candidate.repo.0))
                {
                    continue;
                }
                let _ = self.verify(&candidate.repo, skill, false, &stop);
            }
            if let Some(origin) = self.cached_origin(&skill.manifest_oid, None) {
                return Ok(Some(origin));
            }
        }
        let checked = Mutex::new(
            indexed
                .iter()
                .map(|candidate| candidate.repo.clone())
                .collect(),
        );
        let speculative_deadline = OnceLock::new();
        let saw_candidates = AtomicBool::new(false);
        // Give verification the remaining budget once either name has returned candidates.
        let index_deadline = Instant::now() + Duration::from_secs(15);
        let index_done = || {
            done() || (saw_candidates.load(Ordering::Relaxed) && Instant::now() >= index_deadline)
        };
        let by_name =
            |name: &str| self.github_name(skill, name, &checked, &saw_candidates, &index_done);
        let error = thread::scope(|scope| {
            let hints =
                (previous.is_some() || !skill.github_repos.is_empty() || !collections.is_empty())
                    .then(|| {
                        scope.spawn(|| {
                            self.hints(skill, collections, previous, &speculative_deadline, &done)
                        })
                    });
            let other = (!skill.name.eq_ignore_ascii_case(&skill.id))
                .then(|| scope.spawn(|| by_name(&skill.id)));
            let (mut hits, mut error) = by_name(&skill.name);
            if let Some(other) = other {
                let (more, other_error) = other.join().unwrap();
                hits.extend(more);
                error = error.or(other_error);
            }

            self.cache.lock().unwrap().sort_candidates(&mut hits);
            let trusted_history: HashSet<_> = hits
                .iter()
                .chain(&indexed)
                .filter(|hit| hit.exact_blob || hit.named)
                .map(|hit| hit.repo.0.to_ascii_lowercase())
                .collect();
            let stale_paths: HashSet<_> = hits
                .iter()
                .filter(|hit| hit.stale_path)
                .map(|hit| hit.repo.0.to_ascii_lowercase())
                .collect();
            let mut checked = checked.lock().unwrap().clone();
            for hit in hits {
                if checked.len() == MAX_INDEX_REPOS {
                    break;
                }
                admit(&mut checked, &hit.repo);
            }
            {
                let cache = self.cache.lock().unwrap();
                checked.sort_by_cached_key(|(repo, _)| cache.rank(repo));
            }
            // Current trees are independent. Keep history checks in rank order so a better
            // verified source still avoids cloning the history of a lower-ranked repository.
            let mut tips = checked.clone();
            tips.sort_by_cached_key(|(repo, _)| stale_paths.contains(&repo.to_ascii_lowercase()));
            let first_stale =
                tips.partition_point(|(repo, _)| !stale_paths.contains(&repo.to_ascii_lowercase()));
            let (fresh, stale) = tips.split_at(first_stale);
            for pair in fresh.chunks(2).chain(stale.chunks(2)) {
                if done() {
                    break;
                }
                thread::scope(|scope| {
                    let second = pair.get(1).map(|r| {
                        scope.spawn(|| self.verify_tip_candidate(r, &stale_paths, skill, &done))
                    });
                    if let Err(e) = self.verify_tip_candidate(&pair[0], &stale_paths, skill, &done)
                    {
                        error = Some(e);
                    }
                    if let Some(second) = second
                        && let Err(e) = second.join().unwrap()
                    {
                        error = Some(e);
                    }
                });
            }
            self.check_histories(
                &checked,
                skill,
                |repo| trusted_history.contains(&repo.0.to_ascii_lowercase()),
                &speculative_deadline,
                &done,
                &mut error,
            );
            if let Some(hints) = hints {
                error = error.or(hints.join().unwrap().err());
            }
            error
        });
        match self.cached_origin(&skill.manifest_oid, None) {
            Some(origin) => Ok(Some(origin)),
            None => error.map_or(Ok(None), Err),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{inventory::Skill, store::Store};
    use serde_json::json;

    fn discovered(search: &Search, skill: &Skill) -> Result<Option<Origin>> {
        search.discover(skill, &[], None, || false)
    }

    #[test]
    fn gitskills_prefers_ranked_distinct_repositories() {
        let search = Search::new(Forge { get: fixture });
        let hit = |repo: &str, manifest_path: &str, stars| crate::gitskills::Hit {
            repo: format!("https://github.com/{repo}"),
            manifest_path: manifest_path.to_owned(),
            stars,
        };
        search
            .cache
            .lock()
            .unwrap()
            .stars
            .insert("https://github.com/demo/now-popular".to_owned(), Some(900));
        let ranked = search.rank_gitskills(vec![
            hit("demo/no-rank", "SKILL.md", None),
            hit("demo/snapshot-leader", "z/SKILL.md", Some(450)),
            hit("Demo/Snapshot-Leader", "a/SKILL.md", Some(450)),
            hit("demo/now-popular", "SKILL.md", Some(30)),
            hit("demo/smaller", "SKILL.md", Some(100)),
        ]);
        assert_eq!(ranked.len(), 2);
        assert!(ranked[0].repo.0.ends_with("/now-popular"));
        assert!(ranked[1].repo.0.ends_with("/Snapshot-Leader"));
        assert_eq!(ranked[1].manifest_path.as_deref(), Some("a/SKILL.md"));
    }

    pub fn search_with_fixture_history(forge: Forge) -> Search {
        Search {
            tip: tip_fixture,
            history: history_fixture,
            ..Search::new(forge)
        }
    }

    pub fn fixture(url: &Url, _: Stop<'_>) -> Result<Value> {
        let path = url.path();
        if matches!(
            path,
            "/search/code" | "/search/repositories" | "/search/commits"
        ) {
            return Ok(json!({"items":[],"total_count":0,"incomplete_results":false}));
        }
        if !path.contains("/repos/demo/pack") {
            return Ok(if path.contains("/git/trees/") {
                json!({"tree":[]})
            } else {
                json!({"default_branch":"main"})
            });
        }
        if path.ends_with("/repos/demo/pack") {
            return Ok(json!({"default_branch":"main"}));
        }
        if path.contains("/git/trees/") {
            return Ok(json!({"truncated":false,"tree":[
                {"type":"blob","mode":"100644","path":"skills/folder/SKILL.md","sha":"manifest"},
                {"type":"blob","mode":"100755","path":"skills/folder/tool.sh","sha":"tool"},
                {"type":"blob","mode":"100644","path":"more/both/SKILL.md","sha":"both"}
            ]}));
        }
        let bytes = match path.rsplit('/').next().unwrap() {
            "manifest" => b"---\nname: review\n---\nreview".as_slice(),
            "tool" => b"echo example",
            "both" => b"---\nname: both\n---\n",
            _ => bail!("unexpected fixture request {url}"),
        };
        Ok(json!({"encoding":"base64","size":bytes.len(),"content":STANDARD.encode(bytes)}))
    }

    fn history_fixture(repo: &str, _: &str, _: &dyn Fn() -> bool) -> Result<Catalog> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        run_git(root, &["init", "--quiet", "--initial-branch=main"], None)?;
        let folder = root.join("skills/folder");
        let former = root.join("previous");
        fs::create_dir_all(&former)?;
        fs::write(former.join("SKILL.md"), "before move")?;
        for sibling in ["one", "two"] {
            let dir = root.join("skills").join(sibling);
            fs::create_dir_all(&dir)?;
            fs::write(dir.join("SKILL.md"), "ambiguous")?;
        }
        fs::write(root.join("SKILL.md"), "collection")?;
        fs::write(root.join("README.md"), "---\nname: review\n---\nother text")?;
        let commit = || -> Result<()> {
            run_git(root, &["add", "."], None)?;
            run_git(
                root,
                &[
                    "-c",
                    "user.name=Squirrel",
                    "-c",
                    "user.email=test@example.com",
                    "commit",
                    "-qm",
                    "fixture",
                ],
                None,
            )?;
            Ok(())
        };
        commit()?;
        fs::write(
            former.join("SKILL.md"),
            "---\nname: review\n---\nold version\n",
        )?;
        commit()?;
        fs::rename(&former, &folder)?;
        commit()?;
        fs::write(
            folder.join("SKILL.md"),
            "---\nname: review\n---\nnew version\n",
        )?;
        commit()?;
        let mut catalog = Catalog::git_tree(repo, "main", tmp, "HEAD", None)?;
        catalog.history_complete = true;
        Ok(catalog)
    }

    fn tip_fixture(repo: &str, branch: &str, done: &dyn Fn() -> bool) -> Result<Catalog> {
        let mut catalog = history_fixture(repo, branch, done)?;
        catalog.history_complete = false;
        Ok(catalog)
    }

    #[test]
    fn checkout_origin_requires_the_manifest_on_the_remote_tracking_branch() -> Result<()> {
        use crate::origin::git_origin;
        let repo = "https://github.com/example/pack";
        let cat = history_fixture(repo, "main", &|| false)?;
        let root = cat.git.as_ref().unwrap().path();
        let published = root.join("skills/folder");
        run_git(root, &["remote", "add", "origin", repo], None)?;
        assert!(git_origin(&published).is_none());
        run_git(
            root,
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
            None,
        )?;
        fs::write(published.join("SKILL.md"), "my changes")?;
        assert_eq!(git_origin(&published), Some(cat.origin("skills/folder")));

        let personal = root.join("skills/personal");
        fs::create_dir(&personal)?;
        fs::write(personal.join("SKILL.md"), "my skill")?;
        assert!(git_origin(&personal).is_none());
        run_git(root, &["add", "skills/personal"], None)?;
        assert!(git_origin(&personal).is_none());
        run_git(
            root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-qm",
                "local work",
            ],
            None,
        )?;
        assert!(git_origin(&personal).is_none());
        Ok(())
    }

    #[test]
    fn discovery_stops_after_five_repositories_even_with_more_pages() -> Result<()> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static PAGES: AtomicUsize = AtomicUsize::new(0);
        static TREES: AtomicUsize = AtomicUsize::new(0);
        let mut search = Search::new(Forge {
            get: |url, _| {
                assert_eq!(url.host_str(), Some("api.github.com"));
                if matches!(url.path(), "/search/code" | "/search/commits") {
                    return Ok(json!({"items":[]}));
                }
                if url.path() == "/search/repositories" {
                    PAGES.fetch_add(1, Ordering::Relaxed);
                    let hits: Vec<_> = (1..=25).map(|n| json!({"full_name":format!("test/repo-{n}"),"default_branch":"main"})).collect();
                    return Ok(json!({"total_count":5000,"items":hits}));
                }
                if url.path().contains("/git/trees/") {
                    TREES.fetch_add(1, Ordering::Relaxed);
                    return Ok(json!({"tree":[]}));
                }
                Ok(json!({"default_branch":"main"}))
            },
        });
        search.code_search = false;
        let tmp = tempfile::tempdir()?;
        let local = tmp.path().join("unknown.md");
        fs::write(&local, "---\nname: UNKNOWN\n---\nlocal skill")?;
        assert!(discovered(&search, &Skill::read(&local)?)?.is_none());
        assert_eq!(PAGES.load(Ordering::Relaxed), 3);
        assert_eq!(TREES.load(Ordering::Relaxed), 5);
        Ok(())
    }

    #[test]
    fn either_names_verified_match_survives_the_other_name_timing_out() -> Result<()> {
        use std::sync::atomic::{AtomicBool, Ordering};
        static DIRECTORY_WINS: AtomicBool = AtomicBool::new(false);
        static WAITING: AtomicBool = AtomicBool::new(false);
        static CANCELLED: AtomicBool = AtomicBool::new(false);
        let api = Forge {
            get: |url, stop| {
                let winner = if DIRECTORY_WINS.load(Ordering::Relaxed) {
                    "folder"
                } else {
                    "declared"
                };
                if let Some((_, query)) = url.query_pairs().find(|(k, _)| k == "q") {
                    let end = Instant::now() + Duration::from_secs(3);
                    let stopped = stop.unwrap();
                    if !query.contains(&format!("\"{winner}\"")) {
                        WAITING.store(true, Ordering::Relaxed);
                        while !stopped() && Instant::now() < end {
                            thread::sleep(Duration::from_millis(2));
                        }
                        assert!(stopped(), "the deadline should cancel the blocked request");
                        CANCELLED.store(true, Ordering::Relaxed);
                        bail!("Request stopped");
                    }
                    if !query.ends_with(" in:name") {
                        return Ok(json!({"items":[]}));
                    }
                    while !WAITING.load(Ordering::Relaxed) && Instant::now() < end {
                        thread::sleep(Duration::from_millis(2));
                    }
                    assert!(
                        WAITING.load(Ordering::Relaxed),
                        "both names should start independently"
                    );
                    return Ok(
                        json!({"items":[{"full_name":format!("example/{winner}"),"default_branch":"main","stargazers_count":3}]}),
                    );
                }
                assert_eq!(
                    url.path(),
                    format!("/repos/example/{winner}/git/trees/main")
                );
                Ok(
                    json!({"tree":[{"type":"blob","mode":"100644","path":"skills/tool/SKILL.md","sha":"5f7377fe9812fc2f2ed38a9f5bd70c55dcdac3ad"}]}),
                )
            },
        };
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("folder");
        fs::create_dir(&dir)?;
        fs::write(dir.join("SKILL.md"), "---\nname: declared\n---\nProof.\n")?;
        let skill = Skill::read(&dir)?;
        for directory_wins in [true, false] {
            DIRECTORY_WINS.store(directory_wins, Ordering::Relaxed);
            WAITING.store(false, Ordering::Relaxed);
            CANCELLED.store(false, Ordering::Relaxed);
            let mut search = Search::new(api);
            search.code_search = false;
            let origin = search
                .discover(&skill, &[], None, || {
                    WAITING.load(Ordering::Relaxed)
                        && search.cached_origin(&skill.manifest_oid, None).is_some()
                })?
                .unwrap();
            let name = if directory_wins {
                &skill.id
            } else {
                &skill.name
            };
            assert_eq!(
                origin.to_string(),
                format!("https://github.com/example/{name}/tree/main/skills/tool")
            );
            assert!(CANCELLED.load(Ordering::Relaxed));
        }
        Ok(())
    }

    #[test]
    fn both_names_share_five_distinct_candidate_slots() {
        let repo = |name: &str| {
            (
                format!("https://github.com/example/{name}"),
                "main".to_owned(),
            )
        };
        let mut candidates = Vec::new();
        for name in ["a", "b", "c", "d"] {
            assert!(admit(&mut candidates, &repo(name)));
        }
        assert!(!admit(&mut candidates, &repo("A")));
        assert!(admit(&mut candidates, &repo("fifth")));
        assert!(!admit(&mut candidates, &repo("sixth")));
    }

    #[test]
    fn anonymous_search_finds_a_collection_by_install_name_and_commit_message() -> Result<()> {
        let mut search = Search::new(Forge {
            get: |url, _| {
                let q = url
                    .query_pairs()
                    .find(|(key, _)| key == "q")
                    .map(|(_, q)| q.into_owned());
                match (url.path(), q.as_deref()) {
                    ("/search/repositories", Some("\"ridge-tools\" in:name")) => Ok(
                        json!({"items":[{"full_name":"other/ridge-tools","default_branch":"main","stargazers_count":0}]}),
                    ),
                    ("/repos/other/ridge-tools/git/trees/main", _) => Ok(
                        json!({"tree":[{"type":"blob","mode":"100644","path":"SKILL.md","sha":"different"}]}),
                    ),
                    ("/search/commits", Some("\"ridge-tools\" skill")) => Ok(
                        json!({"items":[{"repository":{"full_name":"field-notes/toolbox","default_branch":"release"}}]}),
                    ),
                    ("/repos/field-notes/toolbox/git/trees/release", _) => Ok(
                        json!({"tree":[{"type":"blob","mode":"100644","path":"tools/topography/SKILL.md","sha":"d8101deb4391e18baea2aee9fc0d23a9e372870d"}]}),
                    ),
                    ("/repos/field-notes/toolbox", _) => Ok(json!({"stargazers_count":25})),
                    ("/search/repositories" | "/search/commits", _) => Ok(json!({"items":[]})),
                    _ => panic!("Unexpected request {url}"),
                }
            },
        });
        search.code_search = false;
        search.history = |_, _, _| panic!("Check other candidate trees before cloning history");
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("ridge-tools");
        fs::create_dir(&dir)?;
        fs::write(
            dir.join("SKILL.md"),
            "---\nname: Ridge Survey\n---\nA sample.\n",
        )?;
        let origin = discovered(&search, &Skill::read(&dir)?)?.unwrap();
        assert_eq!(
            origin.to_string(),
            "https://github.com/field-notes/toolbox/tree/release/tools/topography"
        );
        Ok(())
    }

    #[test]
    fn code_search_prioritizes_the_manifest_blob_and_verifies_the_tree() -> Result<()> {
        let mut search = Search::new(Forge {
            get: |url, _| match url.path() {
                "/search/code" => {
                    assert!(url.query_pairs().any(
                        |(k, v)| k == "q" && v == "\"forecast\" in:file,path filename:SKILL.md"
                    ));
                    let mut items: Vec<_> = (0..8).map(|i| json!({"repository":{"full_name":format!("team-{i}/forecast")},"path":"skills/forecast/SKILL.md","sha":"different"})).collect();
                    items.push(json!({"repository":{"full_name":"weather/observatory","default_branch":"trunk","stargazers_count":3},"path":"old/SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}));
                    Ok(json!({"items":items,"incomplete_results":true}))
                }
                "/repos/weather/observatory/git/trees/trunk" => Ok(
                    json!({"tree":[{"type":"blob","mode":"100644","path":"stations/north/SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}),
                ),
                "/repos/weather/observatory/contents/old/SKILL.md" => {
                    assert!(url.query_pairs().any(|(k, v)| k == "ref" && v == "trunk"));
                    bail!("curl: (22) The requested URL returned error: 404")
                }
                "/search/repositories" | "/search/commits" => Ok(json!({"items":[]})),
                p if p.starts_with("/repos/team-") => fixture(url, None),
                _ => panic!("Unexpected request {url}"),
            },
        });
        search.code_search = true;
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("forecast.md");
        fs::write(&file, "hello\n")?;
        let origin = discovered(&search, &Skill::read(&file)?)?.unwrap();
        assert_eq!(
            origin.to_string(),
            "https://github.com/weather/observatory/tree/trunk/stations/north"
        );
        Ok(())
    }

    #[test]
    fn exact_indexed_path_cannot_confirm_an_ambiguous_tree() -> Result<()> {
        const OID: &str = "ce013625030ba8dba906f756967f9e9ca394464a";
        let mut search = Search::new(Forge {
            get: |url, _| match url.path() {
                "/search/code" => Ok(json!({"items":[{
                    "repository":{"full_name":"team/forecast","default_branch":"main","stargazers_count":3},
                    "path":"skills/north/SKILL.md",
                    "sha":OID
                }]})),
                "/repos/team/forecast/contents/skills/north/SKILL.md" => {
                    Ok(json!({"sha":OID,"type":"file"}))
                }
                "/repos/team/forecast/git/trees/main" => Ok(json!({"tree":[
                    {"type":"blob","mode":"100644","path":"skills/north/SKILL.md","sha":OID},
                    {"type":"blob","mode":"100644","path":"skills/south/SKILL.md","sha":OID}
                ]})),
                "/search/repositories" | "/search/commits" => Ok(json!({"items":[]})),
                _ => panic!("Unexpected request {url}"),
            },
        });
        search.code_search = true;
        search.history = |_, _, _| panic!("A duplicate current manifest cannot use history");
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("forecast.md");
        fs::write(&file, "hello\n")?;
        assert!(discovered(&search, &Skill::read(&file)?)?.is_none());
        Ok(())
    }

    #[test]
    fn lower_rank_stale_code_path_does_not_download_its_tree() -> Result<()> {
        const OID: &str = "ce013625030ba8dba906f756967f9e9ca394464a";
        let mut search = Search::new(Forge {
            get: |url, _| match url.path() {
                "/search/code" => Ok(json!({"items":[{
                    "repository":{"full_name":"team/stale","default_branch":"main","stargazers_count":1},
                    "path":"old/SKILL.md","sha":OID
                }]})),
                "/repos/team/stale/contents/old/SKILL.md" => {
                    bail!("curl: (22) The requested URL returned error: 404")
                }
                "/search/repositories" => Ok(json!({"items":[{
                    "full_name":"team/forecast","default_branch":"main","stargazers_count":10
                }]})),
                "/repos/team/forecast/git/trees/main" => Ok(json!({"tree":[{
                    "type":"blob","mode":"100644","path":"skills/north/SKILL.md","sha":OID
                }]})),
                "/search/commits" => Ok(json!({"items":[]})),
                _ => panic!("Unexpected request {url}"),
            },
        });
        search.code_search = true;
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("forecast.md");
        fs::write(&file, "hello\n")?;
        assert_eq!(
            discovered(&search, &Skill::read(&file)?)?.unwrap().repo,
            "https://github.com/team/forecast"
        );
        Ok(())
    }

    #[test]
    fn lookup_child_fixture() -> Result<()> {
        let Some(dir) = std::env::var_os("SQU_TEST_CHILD_DIR") else {
            return Ok(());
        };
        let root = Path::new(&dir);
        if std::env::var_os("SQU_TEST_GRANDCHILD").is_some() {
            fs::write(root.join("ready"), "")?;
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while !root.join("release").exists() && std::time::Instant::now() < end {
                thread::sleep(Duration::from_millis(10));
            }
            fs::write(root.join("survived"), "")?;
        } else {
            Command::new(std::env::current_exe()?)
                .args(["--exact", "remote::tests::lookup_child_fixture"])
                .env("SQU_TEST_GRANDCHILD", "1")
                .status()?;
        }
        Ok(())
    }

    #[test]
    fn cancellation_stops_the_command_and_its_helpers() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.args(["--exact", "remote::tests::lookup_child_fixture"])
            .env("SQU_TEST_CHILD_DIR", tmp.path());
        let ready = tmp.path().join("ready");
        let end = std::time::Instant::now() + Duration::from_secs(10);
        let result = command_output(
            &mut cmd,
            Some(&|| ready.is_file() || std::time::Instant::now() >= end),
        );
        assert!(ready.is_file());
        assert!(result.unwrap_err().to_string().contains("stopped"));
        fs::write(tmp.path().join("release"), "")?;
        thread::sleep(Duration::from_millis(250));
        assert!(!tmp.path().join("survived").exists());
        Ok(())
    }

    #[test]
    fn forbidden_api_verifies_current_and_historical_manifests_at_their_paths() -> Result<()> {
        let mut search = Search::new(Forge {
            get: |_, _| bail!("curl: (22) The requested URL returned error: 403"),
        });
        search.tip = tip_fixture;
        search.history = history_fixture;
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("review.md");
        let collections = [(
            "https://github.com/example/moved-manuals".into(),
            "main".into(),
        )];
        for (text, expected) in [
            (
                "---\nname: review\n---\nold version\n",
                Some("skills/folder"),
            ),
            (
                "---\nname: review\n---\nnew version\n",
                Some("skills/folder"),
            ),
            ("collection", Some("")),
            ("before move", Some("skills/folder")),
            ("ambiguous", None),
            ("---\nname: review\n---\nother text", None),
            ("---\nname: review\n---\nold version", None),
        ] {
            fs::write(&path, text)?;
            let origin = search.hints(
                &Skill::read(&path)?,
                &collections,
                None,
                &OnceLock::new(),
                || false,
            )?;
            if let Some(origin) = &origin {
                assert_eq!(origin.branch, "main");
                assert_eq!(origin.repo, collections[0].0);
            }
            assert_eq!(origin.as_ref().map(|r| r.path.as_str()), expected);
        }
        Ok(())
    }

    #[test]
    fn truncated_tree_uses_a_tip_snapshot_without_a_history_walk() -> Result<()> {
        let mut search = Search::new(Forge {
            get: |url, _| {
                if url.path().contains("/git/trees/") {
                    return Ok(json!({"truncated":true,"tree":[]}));
                }
                Ok(json!({"stargazers_count":3}))
            },
        });
        search.tip = tip_fixture;
        search.history = |_, _, _| panic!("An exact tip match should not walk history");
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("collection.md");
        fs::write(&file, "collection")?;
        let skill = Skill::read(&file)?;
        let candidate = ("https://github.com/example/pack".into(), "main".into());
        search.verify(&candidate, &skill, false, &|| false)?;
        search.verify(&candidate, &skill, true, &|| false)?;
        assert_eq!(
            search
                .cached_origin(&skill.manifest_oid, None)
                .unwrap()
                .path,
            ""
        );
        Ok(())
    }

    #[test]
    fn oversized_tree_switches_to_the_git_tip() -> Result<()> {
        let mut search = Search::new(Forge {
            get: |url, _| {
                if url.path().contains("/git/trees/") {
                    return Err(ResponseTooLarge(1024).into());
                }
                Ok(json!({"stargazers_count":3}))
            },
        });
        search.tip = tip_fixture;
        let candidate = ("https://github.com/example/pack".into(), "main".into());
        let index = search.load_tree(&candidate, &|| false)?;
        assert!(!index.historical);
        assert!(!index.tips.is_empty());
        Ok(())
    }

    #[test]
    fn exhausted_speculative_history_budget_records_an_incomplete_lookup() -> Result<()> {
        let mut search = Search::new(Forge {
            get: |url, _| {
                if url.path().contains("/git/trees/") {
                    return Ok(json!({"tree":[{
                        "type":"blob","mode":"100644","path":"SKILL.md","sha":"different"
                    }]}));
                }
                Ok(json!({"stargazers_count":3}))
            },
        });
        search.history = |_, _, _| panic!("The speculative history deadline was already exhausted");
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("collection.md");
        fs::write(&file, "collection")?;
        let skill = Skill::read(&file)?;
        let candidate = ("https://github.com/example/pack".into(), "main".into());
        search.verify(&candidate, &skill, false, &|| false)?;
        let mut error = None;
        search.check_histories(
            &[candidate],
            &skill,
            |_| false,
            &OnceLock::from(Instant::now()),
            &|| false,
            &mut error,
        );
        assert!(error.unwrap().to_string().contains("verification budget"));
        assert!(search.cached_origin(&skill.manifest_oid, None).is_none());
        Ok(())
    }

    #[test]
    fn indexed_repository_checks_history_after_a_tip_miss() -> Result<()> {
        let mut search = Search::new(Forge {
            get: |url, stop| {
                if url.path() == "/search/repositories" {
                    return Ok(json!({"items":[
                        {"full_name":"replica/review","default_branch":"main","stargazers_count":1},
                        {"full_name":"example/pack","default_branch":"main","stargazers_count":800}
                    ]}));
                }
                if url.path() == "/repos/replica/review/git/trees/main" {
                    return Ok(
                        json!({"tree":[{"type":"blob","mode":"100644","path":"SKILL.md","sha":"0f664df7f39c1a1d102dfdb237520ece8a0fd541"}]}),
                    );
                }
                if url.path().contains("/repos/example/pack/git/trees/") {
                    return Ok(
                        json!({"tree":[{"type":"blob","mode":"100644","path":"skills/folder/SKILL.md","sha":"different"}]}),
                    );
                }
                fixture(url, stop)
            },
        });
        search.history = history_fixture;
        let tmp = tempfile::tempdir()?;
        let local = tmp.path().join("review.md");
        fs::write(&local, "---\nname: review\n---\nold version\n")?;
        let skill = Skill::read(&local)?;
        let origin = discovered(&search, &skill)?.unwrap();
        assert_eq!(
            origin.to_string(),
            "https://github.com/example/pack/tree/main/skills/folder"
        );
        search.history = |_, _, _| bail!("The same history was fetched twice");
        search.forge.get = |url, _| {
            assert!(
                url.path().starts_with("/search/"),
                "The cached collection already contains both manifests"
            );
            Ok(json!({"items":[]}))
        };
        let other_worker = search.clone();
        assert_eq!(discovered(&other_worker, &skill)?, Some(origin));
        fs::write(&local, "collection")?;
        assert_eq!(
            discovered(&search, &Skill::read(&local)?)?.unwrap().path,
            ""
        );
        Ok(())
    }

    #[test]
    fn star_ties_and_missing_counts_are_independent_of_hint_order() -> Result<()> {
        let forge = Forge {
            get: |url, _| {
                if url.path().contains("/git/trees/") {
                    return Ok(
                        json!({"tree":[{"type":"blob","mode":"100644","path":"SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}),
                    );
                }
                if url.path().ends_with("/unrated") {
                    bail!("GitHub returned error: 403");
                }
                Ok(json!({"stargazers_count":0}))
            },
        };
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("item.md");
        fs::write(&file, "hello\n")?;
        let skill = Skill::read(&file)?;
        for names in [
            ["z/zero", "a/unrated", "b/zero"],
            ["b/zero", "a/unrated", "z/zero"],
        ] {
            let repos = names.map(|name| (format!("https://github.com/{name}"), "main".into()));
            let search = Search::new(forge);
            let fallback = search
                .hints(&skill, &repos[1..2], None, &OnceLock::new(), || false)?
                .unwrap();
            assert!(fallback.repo.ends_with("/unrated"));
            assert_eq!(
                search
                    .hints(&skill, &repos, None, &OnceLock::new(), || false)?
                    .unwrap()
                    .repo,
                "https://github.com/b/zero"
            );
        }
        Ok(())
    }

    #[test]
    fn unmodified_installs_need_no_blobs_and_modified_installs_keep_the_full_comparison()
    -> Result<()> {
        use std::sync::atomic::AtomicUsize;
        static DOWNLOADS: AtomicUsize = AtomicUsize::new(0);
        let api = Forge {
            get: |url, _| {
                DOWNLOADS.fetch_add(1, Ordering::Relaxed);
                let bytes = match url.path().rsplit('/').next().unwrap() {
                    "ce013625030ba8dba906f756967f9e9ca394464a" => b"hello\n",
                    "cc628ccd10742baea8241c5924df992b5c019f71" => b"world\n",
                    _ => bail!("Unexpected blob {url}"),
                };
                Ok(json!({"encoding":"base64","content":STANDARD.encode(bytes)}))
            },
        };
        let tmp = tempfile::tempdir()?;
        let skill = tmp.path().join("example");
        fs::create_dir_all(skill.join("assets/empty"))?;
        fs::write(skill.join("SKILL.md"), b"hello\n")?;
        fs::write(skill.join("assets/tool"), b"world\n")?;
        platform::set_git_mode(&fs::File::open(skill.join("assets/tool"))?, true)?;
        fs::create_dir(skill.join(".git"))?;
        fs::write(skill.join(".git/config"), b"local metadata")?;
        let node = |path: &str, mode: &str, sha: &str| Node {
            path: path.into(),
            mode: mode.into(),
            kind: "blob".into(),
            sha: sha.into(),
        };
        let mut cat = Catalog {
            repo: "https://github.com/sample/collection".into(),
            branch: "main".into(),
            git: None,
            history_complete: false,
            nodes: vec![
                node(
                    "skills/demo/SKILL.md",
                    "100644",
                    "ce013625030ba8dba906f756967f9e9ca394464a",
                ),
                node(
                    "skills/demo/assets/tool",
                    "100755",
                    "cc628ccd10742baea8241c5924df992b5c019f71",
                ),
            ],
        };
        let mut record = Record {
            origin: cat.origin("skills/demo"),
            baseline: None,
            automatic: true,
        };
        assert!(api.update_key(&cat, &skill, &record)?.is_none());
        assert_eq!(DOWNLOADS.load(Ordering::Relaxed), 0);
        fs::write(skill.join("extra"), b"local file")?;
        let key = api.update_key(&cat, &skill, &record)?.unwrap();
        assert_eq!(DOWNLOADS.load(Ordering::Relaxed), 2);
        record.baseline = Some(key);
        assert!(api.update_key(&cat, &skill, &record)?.is_none());
        assert_eq!(DOWNLOADS.load(Ordering::Relaxed), 2);
        record.baseline = None;
        cat.nodes.truncate(1);
        cat.nodes[0].path = "skills/standalone.md".into();
        record.origin = cat.origin("skills/standalone.md");
        assert!(
            api.update_key(&cat, &skill.join("SKILL.md"), &record)?
                .is_none()
        );
        assert_eq!(DOWNLOADS.load(Ordering::Relaxed), 2);
        Ok(())
    }

    #[test]
    fn concurrent_lookups_of_one_branch_share_the_api_request_and_git_fallback() -> Result<()> {
        use std::sync::{Barrier, atomic::AtomicUsize};
        static TREES: AtomicUsize = AtomicUsize::new(0);
        static TIPS: AtomicUsize = AtomicUsize::new(0);
        static HISTORIES: AtomicUsize = AtomicUsize::new(0);
        let mut search = Search::new(Forge {
            get: |url, _| {
                if url.path().contains("/git/trees/") {
                    TREES.fetch_add(1, Ordering::Relaxed);
                    thread::sleep(Duration::from_millis(50));
                    bail!("curl: (22) The requested URL returned error: 403");
                }
                Ok(json!({"default_branch":"main", "stargazers_count":7}))
            },
        });
        search.tip = |repo, branch, done| {
            TIPS.fetch_add(1, Ordering::Relaxed);
            tip_fixture(repo, branch, done)
        };
        search.history = |repo, branch, done| {
            HISTORIES.fetch_add(1, Ordering::Relaxed);
            history_fixture(repo, branch, done)
        };
        let candidate = (
            "https://github.com/example/pack".to_owned(),
            "main".to_owned(),
        );
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("sample.md");
        fs::write(&file, "collection")?;
        let current = Skill::read(&file)?;
        fs::write(&file, "before move")?;
        let older = Skill::read(&file)?;
        let start = Barrier::new(2);
        let default_branch = (candidate.0.clone(), String::new());
        let verify = |repo: &Repository, skill: &Skill| {
            start.wait();
            search.verify(repo, skill, false, &|| false)
        };
        thread::scope(|scope| -> Result<()> {
            let worker = scope.spawn(|| verify(&default_branch, &older));
            verify(&candidate, &current)?;
            worker.join().unwrap()
        })?;
        assert_eq!(TREES.load(Ordering::Relaxed), 1);
        assert_eq!(TIPS.load(Ordering::Relaxed), 1);
        assert_eq!(HISTORIES.load(Ordering::Relaxed), 0);
        assert_eq!(
            search
                .cached_origin(&current.manifest_oid, None)
                .unwrap()
                .path,
            ""
        );
        assert!(search.cached_origin(&older.manifest_oid, None).is_none());
        thread::scope(|scope| -> Result<()> {
            let worker = scope.spawn(|| search.verify(&default_branch, &older, true, &|| false));
            search.verify(&candidate, &older, true, &|| false)?;
            worker.join().unwrap()
        })?;
        assert_eq!(HISTORIES.load(Ordering::Relaxed), 1);
        assert_eq!(
            search
                .cached_origin(&older.manifest_oid, None)
                .unwrap()
                .path,
            "skills/folder"
        );
        Ok(())
    }

    #[test]
    fn secondary_indexes_overlap_and_the_most_starred_verified_origin_wins() -> Result<()> {
        static COMMIT_STARTED: AtomicBool = AtomicBool::new(false);
        static OVERLAPPED: AtomicBool = AtomicBool::new(false);
        let mut search = Search::new(Forge {
            get: |url, _| {
                let query = url.query_pairs().find(|(k, _)| k == "q").map(|(_, v)| v);
                if url.path() == "/search/commits" {
                    COMMIT_STARTED.store(true, Ordering::Relaxed);
                    return Ok(
                        json!({"items":[{"repository":{"full_name":"example/original","default_branch":"main","stargazers_count":17}}]}),
                    );
                }
                if let Some(query) = query {
                    if query.contains("topic:agent-skills") {
                        let until = Instant::now() + Duration::from_secs(1);
                        while !COMMIT_STARTED.load(Ordering::Relaxed) && Instant::now() < until {
                            thread::sleep(Duration::from_millis(2));
                        }
                        OVERLAPPED.store(COMMIT_STARTED.load(Ordering::Relaxed), Ordering::Relaxed);
                        return Ok(
                            json!({"items":[{"full_name":"example/mirror","default_branch":"main","stargazers_count":2}]}),
                        );
                    }
                    return Ok(json!({"items":[]}));
                }
                assert!(url.path().ends_with("/git/trees/main"));
                Ok(
                    json!({"tree":[{"type":"blob","mode":"100644","path":"demo/SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}),
                )
            },
        });
        search.code_search = false;
        let tmp = tempfile::tempdir()?;
        let file = tmp.path().join("example.md");
        fs::write(&file, b"hello\n")?;
        let origin = discovered(&search, &Skill::read(&file)?)?.unwrap();
        assert_eq!(origin.repo, "https://github.com/example/original");
        assert!(OVERLAPPED.load(Ordering::Relaxed));
        Ok(())
    }

    #[test]
    fn a_flat_install_can_receive_a_bundle_in_the_same_agent() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let root = store.home.join(".config/opencode/skills");
        fs::create_dir_all(&root)?;
        let flat = root.join("review.md");
        fs::write(&flat, "old")?;
        let s = Skill::read(&flat)?;
        let api = Forge { get: fixture };
        let origin = api
            .resolve(
                "https://gitee.com/demo/pack/tree/main/skills/folder",
                |_| {},
            )?
            .remove(0)
            .origin;
        store.bind(&s, origin.clone())?;
        let (payload, record) = api.fetch(&origin)?;
        store.update(&s, payload.path(), record)?;
        assert!(!flat.exists());
        assert!(root.join("review/SKILL.md").is_file() && root.join("review/tool.sh").is_file());
        assert_eq!(store.groups().last().unwrap().skills.len(), 1);
        Ok(())
    }

    #[test]
    fn resolve_install_rebind_and_check_subtree() -> Result<()> {
        let api = Forge { get: fixture };
        let mut progress = vec![];
        let choices = api.resolve("https://github.com/demo/pack", |p| progress.push(p))?;
        assert_eq!(choices.len(), 2);
        assert_eq!(progress, [Some((0, 2)), Some((1, 2)), Some((2, 2))]);
        let choice = api
            .resolve(
                "https://gitee.com/demo/pack/blob/main/skills/folder/SKILL.md",
                |_| {},
            )?
            .remove(0);
        assert_eq!(choice.name, "review");
        let (payload, record) = api.fetch(&choice.origin)?;
        assert_eq!(
            fs::read_to_string(payload.path().join("tool.sh"))?,
            "echo example"
        );
        let tmp = tempfile::tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let root = store.home.join(".agents/skills");
        let dest = store.install(&root, &choice.id, payload.path(), record.clone())?;
        let skill = Skill::read(&dest)?;
        let mut cat = api.catalog(&choice.origin.repo, "main")?;
        cat.nodes.iter_mut().find(|n| n.sha == "both").unwrap().sha = "unrelated-change".into();
        assert!(api.update_key(&cat, &dest, &record)?.is_none());
        store.bind(&skill, choice.origin.clone())?;
        let bound = store.state.records[&dest].clone();
        assert!(api.update_key(&cat, &dest, &bound)?.is_none());
        fs::write(dest.join("tool.sh"), "older")?;
        assert!(api.update_key(&cat, &dest, &bound)?.is_some());
        store.update(&skill, payload.path(), record.clone())?;
        assert_eq!(fs::read_to_string(dest.join("tool.sh"))?, "echo example");
        assert_eq!(store.groups()[0].skills.len(), 1);
        assert!(
            api.resolve("https://example.org/demo/pack", |_| {})
                .is_err()
        );
        assert!(
            api.resolve("https://github.com/demo/pack/tree/main/missing", |_| {})
                .is_err()
        );
        Ok(())
    }
}
