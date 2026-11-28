use crate::{
    files,
    inventory::{MAX_REPO_HINTS, Skill, declared_name},
    origin::{Origin, id_for, parse_link, relative, safe_component},
    platform,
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
    process::{Command, Output, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use url::Url;

type Stop<'a> = Option<&'a dyn Fn() -> bool>;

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
    let mut command = Command::new("curl");
    command.env("LC_ALL", "C").args([
        "-q",
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=https",
        "--connect-timeout",
        "8",
        "--max-time",
        "25",
        "--retry",
        "1",
        "--retry-delay",
        "1",
        "--retry-max-time",
        "30",
        "--max-filesize",
        "67108864",
        "--user-agent",
        "Squirrel-Skill-Manager",
        "--header",
        "Accept: application/json",
        "--header",
        "@-",
        "--url",
        url.as_str(),
    ]);
    if let Some(token) = token.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
        let mut headers = tempfile::tempfile()?;
        writeln!(headers, "Authorization: Bearer {token}")?;
        headers.rewind()?;
        command.stdin(headers);
    } else {
        command.stdin(Stdio::null());
    }
    let result = command_output(&mut command, stop).context("Could not read the remote API")?;
    ensure!(
        result.status.success(),
        "{host} · {}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    serde_json::from_slice(&result.stdout).with_context(|| format!("{host} returned invalid JSON"))
}

impl Default for Forge {
    fn default() -> Self {
        Self { get: public_json }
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
    fn git_history(repo: &str, branch: &str, done: &dyn Fn() -> bool) -> Result<Self> {
        endpoint(repo, &[])?;
        let tmp = tempfile::tempdir()?;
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
        args.extend(["--", repo, "."]);
        run_git(tmp.path(), &args, Some(done))?;
        let branch = run_git(tmp.path(), &["symbolic-ref", "--short", "HEAD"], Some(done))?;
        Self::git_tree(
            repo,
            std::str::from_utf8(&branch)?.trim(),
            tmp,
            "HEAD",
            Some(done),
        )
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
    let Some(stop) = stop else {
        return Ok(command.output()?);
    };
    ensure!(!stop(), "Origin lookup stopped");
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
        if stop() {
            #[cfg(unix)]
            {
                use rustix::process::{Pid, Signal, kill_process_group};
                let _ = kill_process_group(Pid::from_child(&child), Signal::KILL);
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
            bail!("Origin lookup stopped");
        }
        thread::sleep(Duration::from_millis(25));
    };
    fn contents(file: &mut fs::File) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        file.rewind()?;
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }
    Ok(Output {
        status,
        stdout: contents(&mut stdout)?,
        stderr: contents(&mut stderr)?,
    })
}

fn run_git(dir: &Path, args: &[&str], stop: Stop<'_>) -> Result<Vec<u8>> {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .args([
            "-c",
            &format!("core.hooksPath={null}"),
            "-c",
            "credential.helper=",
            "-c",
            "http.lowSpeedLimit=1000",
            "-c",
            "http.lowSpeedTime=15",
        ])
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "https")
        .env("GIT_CONFIG_GLOBAL", null)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null());
    let output = command_output(&mut command, stop)?;
    ensure!(
        output.status.success(),
        "Git · {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(output.stdout)
}

fn api_unavailable(error: &anyhow::Error) -> bool {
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
        ensure!(
            data["truncated"] != true,
            "The server returned an incomplete repository tree"
        );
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
        if let Some(dir) = &cat.git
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
            historical: cat.git.is_some(),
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
type Repository = (String, String);

struct Candidate {
    repo: Repository,
    exact_blob: bool,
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
    history: fn(&str, &str, &dyn Fn() -> bool) -> Result<Catalog>,
}

impl Search {
    pub fn new(forge: Forge) -> Self {
        Self {
            forge,
            cache: Arc::default(),
            code_search: github_token().is_some(),
            history: Catalog::git_history,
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
        self.cache
            .lock()
            .unwrap()
            .stars
            .entry(repo.to_ascii_lowercase())
            .and_modify(|count| *count = stars.or(*count))
            .or_insert(stars);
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
        let _loading = lookup_lock(&index.loading_history, done)?;
        if let Some(full) = self
            .cache
            .lock()
            .unwrap()
            .manifests
            .get(&key)
            .filter(|i| i.historical)
            .cloned()
        {
            return Ok(full);
        }
        let cat = (self.history)(&index.repo, &index.branch, done)?;
        self.remember(&key, &cat, done)
    }

    fn load_tree(&self, candidate: &Repository, done: &dyn Fn() -> bool) -> Result<Arc<Manifests>> {
        let (repo, branch) = candidate;
        let resolved = if branch.is_empty() || branch == "HEAD" {
            self.metadata(repo, done).and_then(|data| {
                data["default_branch"]
                    .as_str()
                    .map(str::to_owned)
                    .context("Could not identify the default branch")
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
        let tree = resolved.and_then(|name| self.forge.catalog_http(repo, &name, Some(done)));
        let cat = match tree {
            Err(e) if api_unavailable(&e) => {
                (self.history)(repo, branch, done).with_context(|| {
                    format!("The API is unavailable ({e}) and Git verification failed")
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
        history: bool,
        done: &dyn Fn() -> bool,
        error: &mut Option<anyhow::Error>,
    ) {
        for candidate in candidates {
            if done() {
                break;
            }
            if history
                && let Some(best) = self.cached_origin(&skill.manifest_oid, None)
                && self.outranks(&best.repo, &candidate.0)
            {
                continue;
            }
            if let Err(e) = self.verify(candidate, skill, history, done) {
                *error = Some(e);
            }
        }
    }

    fn hints(
        &self,
        skill: &Skill,
        collections: &[(String, String)],
        previous: Option<&Origin>,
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
        self.check(&candidates, skill, false, &done, &mut error);
        // A recheck must verify the saved path even if a higher-star competitor already matched.
        let (saved, others) = candidates.split_at(usize::from(previous.is_some()));
        if let Some(repo) = saved.first()
            && !done()
            && let Err(e) = self.verify(repo, skill, true, &done)
        {
            error = Some(e);
        }
        self.check(others, skill, true, &done, &mut error);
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
                let (page, partial) =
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
                // Give each name one early tree check while the other queries are in flight.
                if !tried && let Some(candidate) = page.first().filter(|c| !c.loose_name) {
                    tried = true;
                    if admit(&mut checked.lock().unwrap(), &candidate.repo) {
                        self.check(
                            std::slice::from_ref(&candidate.repo),
                            skill,
                            false,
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
            if let Some(candidate) = hits.first()
                && !done()
                && admit(&mut checked.lock().unwrap(), &candidate.repo)
            {
                self.check(
                    std::slice::from_ref(&candidate.repo),
                    skill,
                    false,
                    done,
                    &mut error,
                );
            }
        }
        (hits, error)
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
        let checked = Mutex::new(Vec::new());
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
                    .then(|| scope.spawn(|| self.hints(skill, collections, previous, &done)));
            let other = (!skill.name.eq_ignore_ascii_case(&skill.id))
                .then(|| scope.spawn(|| by_name(&skill.id)));
            let (mut hits, mut error) = by_name(&skill.name);
            if let Some(other) = other {
                let (more, other_error) = other.join().unwrap();
                hits.extend(more);
                error = error.or(other_error);
            }

            self.cache.lock().unwrap().sort_candidates(&mut hits);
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
            for pair in checked.chunks(2) {
                if done() {
                    break;
                }
                thread::scope(|scope| {
                    let second = pair
                        .get(1)
                        .map(|r| scope.spawn(|| self.verify(r, skill, false, &done)));
                    if let Err(e) = self.verify(&pair[0], skill, false, &done) {
                        error = Some(e);
                    }
                    if let Some(second) = second
                        && let Err(e) = second.join().unwrap()
                    {
                        error = Some(e);
                    }
                });
            }
            self.check(&checked, skill, true, &done, &mut error);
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

    pub fn search_with_fixture_history(forge: Forge) -> Search {
        Search {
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
        Catalog::git_tree(repo, "main", tmp, "HEAD", None)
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
            let origin = search.hints(&Skill::read(&path)?, &collections, None, || false)?;
            if let Some(origin) = &origin {
                assert_eq!(origin.branch, "main");
                assert_eq!(origin.repo, collections[0].0);
            }
            assert_eq!(origin.as_ref().map(|r| r.path.as_str()), expected);
        }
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
            let fallback = search.hints(&skill, &repos[1..2], None, || false)?.unwrap();
            assert!(fallback.repo.ends_with("/unrated"));
            assert_eq!(
                search.hints(&skill, &repos, None, || false)?.unwrap().repo,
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
        static CLONES: AtomicUsize = AtomicUsize::new(0);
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
        search.history = |repo, branch, done| {
            CLONES.fetch_add(1, Ordering::Relaxed);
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
        assert_eq!(CLONES.load(Ordering::Relaxed), 1);
        assert_eq!(
            search
                .cached_origin(&current.manifest_oid, None)
                .unwrap()
                .path,
            ""
        );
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
