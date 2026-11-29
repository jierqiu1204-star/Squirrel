use anyhow::{Context, Result, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use sha1::{Digest, Sha1};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemSkill {
    CodexOriginal,
    CodexCopy,
    Skillbox,
}

impl SystemSkill {
    pub fn provider(self) -> &'static str {
        match self {
            Self::CodexOriginal | Self::CodexCopy => "Codex",
            Self::Skillbox => "Skillbox",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Skill {
    pub name: String,
    pub id: String,
    pub manifest_oid: String,
    pub lf_oid: Option<String>,
    pub source_hints: Vec<SourceHint>,
    pub github_repos: Vec<String>,
    pub system: Option<SystemSkill>,
    pub entry: PathBuf,
    pub real: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SourceHint {
    pub origin: crate::origin::Origin,
    pub path_known: bool,
    pub tree_sha: Option<String>,
    pub commit: Option<String>,
}

pub fn git_oid(value: &str) -> Option<String> {
    (value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
}

pub fn source_ref(value: &str) -> Option<&str> {
    let name = value
        .strip_prefix("refs/heads/")
        .or_else(|| value.strip_prefix("refs/tags/"))
        .unwrap_or(value);
    (!name.is_empty()
        && !name.starts_with('-')
        && !name.contains([':', '\\', '?', '#'])
        && crate::origin::relative(name))
    .then_some(name)
}

fn github_metadata(text: &str) -> Option<SourceHint> {
    #[derive(Deserialize)]
    struct Header {
        metadata: serde_yaml_ng::Value,
    }
    let metadata = frontmatter::<Header>(text)?.metadata;
    let field = |key: &str| metadata.get(key)?.as_str();
    let repo = field("github-repo")?;
    let url = if repo.starts_with("https://") {
        repo.to_owned()
    } else if repo.contains('/') {
        format!("https://github.com/{repo}")
    } else {
        format!("https://github.com/{}/{repo}", field("github-owner")?)
    };
    let (repo, tail) = crate::origin::parse_link(&url).ok()?;
    if !repo.starts_with("https://github.com/") || !tail.is_empty() {
        return None;
    }
    let raw = field("github-path")?;
    let path = raw
        .strip_suffix("/SKILL.md")
        .unwrap_or(if raw == "SKILL.md" { "" } else { raw });
    let branch = source_ref(field("github-ref")?)?;
    let sha = git_oid(field("github-tree-sha")?)?;
    if !crate::origin::relative(path) {
        return None;
    }
    Some(SourceHint {
        origin: crate::origin::Origin {
            repo,
            path: path.to_owned(),
            branch: branch.to_owned(),
        },
        path_known: true,
        tree_sha: Some(sha),
        commit: field("github-pinned").and_then(git_oid),
    })
}

fn blob_oid(bytes: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", bytes.len()));
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}

fn frontmatter<T: DeserializeOwned>(text: &str) -> Option<T> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut header = String::new();
    for line in lines {
        if matches!(line.trim_end(), "---" | "...") {
            return serde_yaml_ng::from_str(&header).ok();
        }
        header.push_str(line);
        header.push('\n');
    }
    None
}

pub fn declared_name(text: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Header {
        name: String,
    }
    let name = frontmatter::<Header>(text)?.name;
    (!name.trim().is_empty()).then(|| name.trim().to_owned())
}

pub const MAX_REPO_HINTS: usize = 3;

fn github_repos(text: &str) -> Vec<String> {
    let mut repos: Vec<String> = Vec::new();
    for link in text.split("https://github.com/").skip(1) {
        let path = link
            .split(|c: char| !c.is_ascii_alphanumeric() && !"-_./".contains(c))
            .next()
            .unwrap_or_default();
        let mut parts = path.split('/');
        let (Some(owner), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        let url = format!("https://github.com/{owner}/{}", name.trim_end_matches('.'));
        if let Ok((repo, _)) = crate::origin::parse_link(&url)
            && !repos.iter().any(|r| r.eq_ignore_ascii_case(&repo))
        {
            repos.push(repo);
            if repos.len() == MAX_REPO_HINTS {
                break;
            }
        }
    }
    repos
}

impl Skill {
    pub fn read(path: &Path) -> Result<Self> {
        let real = fs::canonicalize(path).with_context(|| path.display().to_string())?;
        let (manifest, id) = if real.is_dir() {
            (real.join("SKILL.md"), path.file_name())
        } else {
            ensure!(
                real.is_file() && path.extension() == Some(OsStr::new("md")),
                "Choose a skill directory or Markdown file"
            );
            (real.clone(), path.file_stem())
        };
        let id = id
            .and_then(OsStr::to_str)
            .context("Could not read the skill directory name")?
            .to_owned();
        let text = fs::read_to_string(&manifest)
            .with_context(|| format!("Could not read {}", manifest.display()))?;
        Ok(Self {
            name: declared_name(&text).unwrap_or_else(|| id.clone()),
            manifest_oid: blob_oid(text.as_bytes()),
            lf_oid: text
                .contains("\r\n")
                .then(|| blob_oid(text.replace("\r\n", "\n").as_bytes())),
            source_hints: github_metadata(&text).into_iter().collect(),
            github_repos: github_repos(&text),
            system: None,
            id,
            entry: path.to_owned(),
            real,
        })
    }

    pub fn fingerprints(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.manifest_oid.as_str()).chain(self.lf_oid.as_deref())
    }

    pub fn search_key(&self) -> String {
        let policy = if crate::gitskills::GitSkills::enabled() {
            "github-v8"
        } else {
            "github-v7"
        };
        let mut key = format!(
            "{policy}\0{}\0{}\0{}",
            self.manifest_oid, self.name, self.id
        );
        for hint in &self.source_hints {
            for part in [
                hint.origin.repo.as_str(),
                &hint.origin.branch,
                &hint.origin.path,
                if hint.path_known { "path" } else { "repo" },
                hint.commit.as_deref().unwrap_or(""),
            ] {
                key.push('\0');
                key.push_str(part);
            }
        }
        key
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub name: &'static str,
    pub root: PathBuf,
    pub skills: Vec<Skill>,
    pub warning: Option<String>,
}

pub const SHARED: &str = "Shared";
pub const CLAUDE: &str = "Claude Code";

fn skillbox_helpers(home: &Path) -> HashSet<String> {
    let registered = fs::read(home.join(".skillbox/managed.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    registered
        .as_ref()
        .and_then(|data| data["directories"].as_object())
        .into_iter()
        .flat_map(|entries| entries.values())
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?;
            (matches!(name, "capture-skill" | "import-skill")
                && entry["skill_id"].as_str().is_some_and(|id| !id.is_empty()))
            .then(|| name.to_owned())
        })
        .collect()
}

fn is_skillbox_helper(skill: &Skill, registered: &HashSet<String>) -> bool {
    if !registered.contains(&skill.name) {
        return false;
    }
    #[derive(Deserialize)]
    struct Header {
        name: String,
        description: String,
    }
    let file = if skill.real.is_dir() {
        skill.real.join("SKILL.md")
    } else {
        skill.real.clone()
    };
    let Some(header) = fs::read_to_string(file)
        .ok()
        .and_then(|s| frontmatter::<Header>(&s))
    else {
        return false;
    };
    header.name == skill.name
        && header
            .description
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word.eq_ignore_ascii_case("Skillbox"))
}

pub fn inventory(home: &Path, recorded: impl Fn(&Path) -> bool) -> Vec<Group> {
    let agents = [
        (SHARED, ".agents"),
        ("Codex", ".codex"),
        (CLAUDE, ".claude"),
        ("OpenCode", ".config/opencode"),
        ("OpenCode", ".opencode"),
        ("Cursor", ".cursor"),
        ("Gemini", ".gemini"),
        ("GitHub Copilot", ".copilot"),
        ("Windsurf", ".codeium/windsurf"),
        ("Cline", ".cline"),
        ("Roo Code", ".roo"),
        ("Goose", ".config/goose"),
        ("Amp", ".config/amp"),
        ("Qwen", ".qwen"),
        ("Pi", ".pi/agent"),
    ];
    let mut groups = Vec::new();
    let registered = skillbox_helpers(home);
    let mut originals = Vec::new();
    let mut system_warning = None;
    let system_root = home.join(".codex/skills/.system");
    if system_root.is_dir()
        && let Err(e) = scan_dir(&system_root, false, 0, &mut originals, &mut system_warning)
    {
        system_warning = Some(format!("{e:#}"));
    }
    for original in &mut originals {
        original.system = Some(SystemSkill::CodexOriginal);
    }
    for (name, config) in agents {
        let root = home.join(config).join("skills");
        // ~/.opencode may contain only the installer binary.
        let configured = if config == ".opencode" {
            root.is_dir()
        } else {
            root.parent().is_some_and(Path::is_dir)
        };
        if name != SHARED && !configured && !recorded(&root) {
            continue;
        }
        let mut group = Group {
            name,
            root,
            skills: Vec::new(),
            warning: None,
        };
        if group.root.exists()
            && let Err(e) = scan_dir(
                &group.root,
                name == "OpenCode",
                0,
                &mut group.skills,
                &mut group.warning,
            )
        {
            group.warning = Some(format!("{e:#}"));
        }
        for skill in &mut group.skills {
            if originals.iter().any(|original| {
                original.real == skill.real
                    || (original.name == skill.name && original.manifest_oid == skill.manifest_oid)
            }) {
                skill.system = Some(SystemSkill::CodexCopy);
            } else if is_skillbox_helper(skill, &registered) {
                skill.system = Some(SystemSkill::Skillbox);
            }
        }
        if config == ".codex" {
            group.skills.extend(originals.iter().cloned());
            group.warning = group.warning.or_else(|| system_warning.clone());
        }
        group.skills.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.entry.cmp(&b.entry))
        });
        groups.push(group);
    }
    groups
}

fn scan_dir(
    root: &Path,
    flat: bool,
    depth: usize,
    out: &mut Vec<Skill>,
    warning: &mut Option<String>,
) -> Result<()> {
    for item in fs::read_dir(root).with_context(|| root.display().to_string())? {
        let item = item?;
        let path = item.path();
        let name = item.file_name();
        if name.to_string_lossy().starts_with('.') || name == "node_modules" {
            continue;
        }
        if path.join("SKILL.md").is_file()
            || (flat && depth == 0 && path.is_file() && path.extension() == Some(OsStr::new("md")))
        {
            match Skill::read(&path) {
                Ok(s) => out.push(s),
                Err(e) => *warning = Some(format!("{e:#}")),
            }
        } else if depth < 6
            && item.file_type()?.is_dir()
            && let Err(e) = scan_dir(&path, flat, depth + 1, out, warning)
        {
            *warning = Some(format!("{e:#}"));
        }
    }
    Ok(())
}
