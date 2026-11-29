use crate::{
    files::{self, Changes},
    inventory::{CLAUDE, Group, SHARED, Skill, SourceHint},
    lookup::{Issue, LookupFailure},
    origin::{Origin, git_origin, parse_link, relative, safe_component},
    platform::{entry_info, link_to},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub origin: Origin,
    pub baseline: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub automatic: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SearchAttempt {
    Miss(String),
    Incomplete {
        key: String,
        #[serde(flatten)]
        failure: LookupFailure,
    },
}

impl SearchAttempt {
    pub fn issue(&self) -> Issue {
        match self {
            Self::Miss(_) => Issue::NoMatch,
            Self::Incomplete { failure, .. } => failure.issue(),
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Miss(_) => "No verified match".to_owned(),
            Self::Incomplete { failure, .. } => failure.summary(),
        }
    }

    pub fn key(&self) -> &str {
        match self {
            Self::Miss(key) | Self::Incomplete { key, .. } => key,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub records: BTreeMap<PathBuf, Record>,
    #[serde(default)]
    pub searched: BTreeMap<PathBuf, SearchAttempt>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    local: BTreeSet<PathBuf>,
}

pub enum Source<'a> {
    Remote(&'a Origin),
    System,
    Local,
    Unknown,
}

impl State {
    fn track(&mut self, path: &Path, origin: Origin, automatic: bool) {
        self.records.insert(
            path.to_owned(),
            Record {
                origin,
                baseline: None,
                automatic,
            },
        );
        self.searched.remove(path);
        self.local.remove(path);
    }

    pub fn github_collections(&self) -> Vec<(String, String)> {
        let mut counts = BTreeMap::new();
        for record in self.records.values() {
            let origin = &record.origin;
            if !origin.path.is_empty() && origin.repo.starts_with("https://github.com/") {
                *counts
                    .entry((&origin.repo, &origin.branch))
                    .or_insert(0usize) += 1;
            }
        }
        let mut ranked: Vec<_> = counts.into_iter().collect();
        ranked.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        ranked
            .into_iter()
            .map(|((repo, branch), _)| (repo.clone(), branch.clone()))
            .collect()
    }

    pub fn source(&self, skill: &Skill) -> Source<'_> {
        if let Some(record) = self.records.get(&skill.real) {
            Source::Remote(&record.origin)
        } else if self.local.contains(&skill.real) {
            Source::Local
        } else if skill.system.is_some() {
            Source::System
        } else {
            Source::Unknown
        }
    }
}

pub struct Store {
    pub home: PathBuf,
    pub state: State,
    file: PathBuf,
    lock: fs::File,
}

fn lock_hint(entry: &serde_json::Value) -> Option<SourceHint> {
    use crate::inventory::{git_oid, source_ref};
    if entry["sourceType"] == "local" {
        return None;
    }
    let url = match entry["sourceUrl"].as_str() {
        Some(url) => url.to_owned(),
        None if entry["sourceType"]
            .as_str()
            .is_none_or(|kind| kind == "github") =>
        {
            format!("https://github.com/{}", entry["source"].as_str()?)
        }
        None => return None,
    };
    let repo = parse_link(&url).ok()?.0;
    let path = entry["skillPath"].as_str().and_then(|path| {
        let path = path.strip_prefix("./").unwrap_or(path);
        let dir = path
            .strip_suffix("/SKILL.md")
            .unwrap_or(if path == "SKILL.md" { "" } else { path });
        relative(dir).then_some(dir)
    });
    let branch = match entry["ref"].as_str() {
        Some(name) => source_ref(name)?,
        None => "",
    };
    Some(SourceHint {
        origin: Origin {
            repo,
            branch: branch.to_owned(),
            path: path.unwrap_or("").to_owned(),
        },
        path_known: path.is_some(),
        tree_sha: None,
        commit: entry["commit"].as_str().and_then(git_oid),
    })
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = self.lock.unlock();
    }
}

impl Store {
    pub fn open(home: &Path) -> Result<Self> {
        let home = home.canonicalize()?;
        let dir = home.join(".local/state/squirrel");
        fs::create_dir_all(&dir)?;
        // ponytail: one interactive writer per user; use per-operation locks if concurrent sessions are needed.
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("lock"))?;
        lock.try_lock()
            .context("Could not lock the origin records. Another squ session may be running")?;
        let file = dir.join("origins.json");
        let state = match fs::File::open(&file) {
            Ok(f) => serde_json::from_reader(f).with_context(|| {
                format!("Could not read the origin records at {}", file.display())
            })?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => State::default(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            home,
            state,
            file,
            lock,
        })
    }

    fn save(&mut self, state: State) -> Result<()> {
        let mut tmp = NamedTempFile::new_in(self.file.parent().unwrap())?;
        serde_json::to_writer_pretty(tmp.as_file_mut(), &state)?;
        tmp.write_all(b"\n")?;
        tmp.as_file().sync_all()?;
        tmp.persist(&self.file)
            .context("Could not save the origin records")?;
        self.state = state;
        Ok(())
    }

    fn save_for(&mut self, skill: &Skill, state: State) -> Result<()> {
        ensure!(
            skill.entry.canonicalize()? == skill.real,
            "The installation path changed. Refresh the list"
        );
        self.save(state)
    }

    pub fn bind(&mut self, skill: &Skill, origin: Origin) -> Result<()> {
        self.save_origin(skill, origin, false)
    }

    pub fn save_origin(&mut self, skill: &Skill, origin: Origin, automatic: bool) -> Result<()> {
        let mut state = self.state.clone();
        state.track(&skill.real, origin, automatic);
        self.save_for(skill, state)
    }

    pub fn bind_cached_origins(
        &mut self,
        groups: &[Group],
        origin_for: impl Fn(&Skill, Option<&Origin>) -> Option<Origin>,
    ) -> Result<Vec<PathBuf>> {
        let mut state = self.state.clone();
        let mut bound = Vec::new();
        for skill in groups.iter().flat_map(|group| &group.skills) {
            let previous = match state.records.get(&skill.real) {
                Some(record) if record.automatic => Some(&record.origin),
                None if matches!(state.source(skill), Source::Unknown) => None,
                _ => continue,
            };
            if let Some(origin) = origin_for(skill, previous)
                && !previous.is_some_and(|old| old.tracks(&origin))
                && Skill::read(&skill.entry).is_ok_and(|now| {
                    now.real == skill.real && now.manifest_oid == skill.manifest_oid
                })
            {
                state.track(&skill.real, origin, true);
                bound.push(skill.real.clone());
            }
        }
        if !bound.is_empty() {
            self.save(state)?;
        }
        Ok(bound)
    }

    pub fn set_local(&mut self, skill: &Skill, local: bool) -> Result<()> {
        let mut state = self.state.clone();
        if local {
            state.records.remove(&skill.real);
            state.local.insert(skill.real.clone());
        } else {
            state.local.remove(&skill.real);
        }
        state.searched.remove(&skill.real);
        self.save_for(skill, state)
    }

    pub fn finish_lookup(
        &mut self,
        skill: &Skill,
        result: Result<Option<Origin>, LookupFailure>,
    ) -> Result<()> {
        if !matches!(self.state.source(skill), Source::Unknown) {
            return Ok(());
        }
        let attempt = match result {
            Ok(Some(origin)) => return self.save_origin(skill, origin, true),
            Ok(None) => SearchAttempt::Miss(skill.search_key()),
            Err(failure) => SearchAttempt::Incomplete {
                key: skill.search_key(),
                failure,
            },
        };
        let mut state = self.state.clone();
        state.searched.insert(skill.real.clone(), attempt);
        self.save_for(skill, state)
    }

    pub fn attempt(&self, skill: &Skill) -> Option<&SearchAttempt> {
        self.state
            .searched
            .get(&skill.real)
            .filter(|attempt| attempt.key() == skill.search_key())
    }

    pub fn groups(&self) -> Vec<Group> {
        crate::inventory::inventory(&self.home, |root| {
            self.state
                .records
                .keys()
                .chain(self.state.searched.keys())
                .chain(self.state.local.iter())
                .any(|p| p.starts_with(root))
        })
    }

    pub fn adopt(&mut self, groups: &mut [Group]) -> Result<()> {
        let read_lock = |path| {
            fs::read(path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        };
        let global = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .and_then(|p| read_lock(p.join("skills/.skill-lock.json")))
            .or_else(|| read_lock(self.home.join(".agents/.skill-lock.json")));
        let project = read_lock(self.home.join("skills-lock.json"));
        let mut state = self.state.clone();
        for group in groups {
            for skill in &mut group.skills {
                let unknown = matches!(state.source(skill), Source::Unknown);
                if !unknown
                    && !state
                        .records
                        .get(&skill.real)
                        .is_some_and(|record| record.automatic)
                {
                    continue;
                }
                let managed = skill.real.starts_with(self.home.join(".agents/skills"));
                let mut installed = None;
                for (lock, global_lock) in [(&global, true), (&project, false)] {
                    let Some(hint) = lock
                        .as_ref()
                        .and_then(|data| lock_hint(&data["skills"][&skill.id]))
                    else {
                        continue;
                    };
                    if managed && global_lock && hint.path_known {
                        installed = Some(hint.origin.clone());
                    }
                    if hint.origin.repo.starts_with("https://github.com/")
                        && !skill.source_hints.contains(&hint)
                    {
                        if !skill.github_repos.contains(&hint.origin.repo) {
                            skill.github_repos.insert(0, hint.origin.repo.clone());
                        }
                        skill.source_hints.push(hint);
                    }
                }
                if unknown && let Some(origin) = installed.or_else(|| git_origin(&skill.real)) {
                    state.track(&skill.real, origin, false);
                }
            }
        }
        if state.records != self.state.records {
            self.save(state)?;
        }
        Ok(())
    }

    pub fn import(&mut self, input: &Path, groups: &[Group]) -> Result<PathBuf> {
        let path = if input.file_name().is_some_and(|s| s == "SKILL.md") {
            input.parent().context("Missing directory")?
        } else {
            input
        };
        let skill = Skill::read(path)?;
        self.transfer(&skill, false, false, groups)
    }

    fn transfer(
        &mut self,
        skill: &Skill,
        keep: bool,
        merge: bool,
        groups: &[Group],
    ) -> Result<PathBuf> {
        ensure!(
            safe_component(&skill.id) && !skill.id.starts_with('.'),
            "Invalid installation name"
        );
        let real = skill.entry.canonicalize()?;
        let root = self.home.join(".agents/skills");
        fs::create_dir_all(&root)?;
        let root = root.canonicalize()?;
        let dest = root.join(&skill.id);
        let from = skill
            .entry
            .parent()
            .context("Missing parent directory")?
            .canonicalize()?
            .join(skill.entry.file_name().unwrap());
        if from == dest {
            return Ok(dest);
        }
        ensure!(
            !root.starts_with(&real) && !real.starts_with(&dest) || real == dest,
            "The source and destination directories overlap"
        );
        let linked = fs::symlink_metadata(&from)?.is_symlink();
        if merge && linked && real.parent() == Some(root.as_path()) {
            if !keep {
                self.uninstall(&Skill::read(&from)?)?;
            }
            return Ok(real);
        }
        let local = self.state.local.contains(&real);
        let old = self.state.records.get(&real).cloned().or_else(|| {
            if local || skill.system.is_some() {
                return None;
            }
            git_origin(&real).map(|origin| Record {
                origin,
                baseline: None,
                automatic: false,
            })
        });
        let mut tx = Changes::default();
        let mut state = self.state.clone();
        let existing = fs::canonicalize(&dest).ok();
        let mut write = !files::exists(&dest);
        if !write {
            let other = existing
                .as_ref()
                .context("A broken link already exists at the destination")?;
            if !merge {
                if *other == real {
                    return Ok(dest);
                }
                bail!(
                    "The destination {} already exists. Kept {}",
                    dest.display(),
                    from.display()
                );
            }
            if *other != real {
                let same_origin = match (&old, state.records.get(other)) {
                    (Some(a), Some(b)) => a.origin == b.origin,
                    (Some(_), None) => !state.local.contains(other),
                    (None, Some(_)) => !local,
                    _ => true,
                };
                ensure!(
                    same_origin && files::digest(&real, true)? == files::digest(other, true)?,
                    "Name conflict. Kept both {} and {}",
                    from.display(),
                    dest.display()
                );
            }
            // Replace a shared link back to a private installation before removing that installation.
            if dest.is_symlink() && *other == real && !linked {
                tx.hide(&dest)?;
                write = true;
            }
        }
        if write {
            if existing.is_none() {
                state.local.remove(&dest);
                state.records.remove(&dest);
                state.searched.remove(&dest);
            }
            let staged = tx.temp(&root)?;
            files::copy_skill(&real, &staged, true)?;
            tx.rename(&staged, &dest)?;
        }
        let new_real = dest.canonicalize()?;
        if local {
            state.records.remove(&new_real);
            state.local.insert(new_real.clone());
        } else if let Some(record) = old {
            state.local.remove(&new_real);
            state
                .records
                .entry(new_real.clone())
                .and_modify(|saved| saved.automatic &= record.automatic)
                .or_insert(record);
        }
        if state.local.contains(&new_real) || state.records.contains_key(&new_real) {
            state.searched.remove(&new_real);
        } else if let Some(searched) = state.searched.get(&real).cloned() {
            state.searched.insert(new_real.clone(), searched);
        }
        if !keep {
            if !linked && real != new_real {
                for alias in groups.iter().flat_map(|g| &g.skills).filter(|s| {
                    s.entry != dest
                        && s.entry.is_symlink()
                        && s.entry.canonicalize().ok().as_ref() == Some(&real)
                }) {
                    tx.hide(&alias.entry)?;
                    let tmp = tx.temp(alias.entry.parent().unwrap())?;
                    link_to(&new_real, &tmp)?;
                    tx.rename(&tmp, &alias.entry)?;
                }
                state.records.remove(&real);
                state.searched.remove(&real);
                state.local.remove(&real);
            }
            tx.hide(&from)?;
        }
        self.save(state)?;
        tx.finish();
        Ok(dest)
    }

    pub fn organize(&mut self, groups: &[Group], selected: &HashSet<PathBuf>) -> Vec<String> {
        let mut errors = Vec::new();
        for group in groups.iter().filter(|g| g.name != SHARED) {
            for skill in group.skills.iter().filter(|s| selected.contains(&s.entry)) {
                if let Err(e) = self.transfer(skill, group.name == CLAUDE, true, groups) {
                    errors.push(format!("{} · {e:#}", skill.entry.display()));
                }
            }
        }
        errors
    }

    pub fn uninstall(&mut self, skill: &Skill) -> Result<()> {
        self.uninstall_many(std::slice::from_ref(skill))
    }

    pub fn uninstall_many(&mut self, skills: &[Skill]) -> Result<()> {
        let mut state = self.state.clone();
        let mut paths = BTreeMap::new();
        // Resolve every selection while targets and chains of links still exist.
        for skill in skills {
            ensure!(
                skill.entry.canonicalize().ok().as_ref() == Some(&skill.real),
                "Installation changed at {}. Review the selection again",
                skill.entry.display()
            );
            let parent = skill
                .entry
                .parent()
                .context("Missing installation directory")?;
            let path = parent
                .canonicalize()?
                .join(skill.entry.file_name().context("Missing skill name")?);
            let (identity, linked) = entry_info(&path)?;
            if !linked {
                state.records.remove(&skill.real);
                state.searched.remove(&skill.real);
                state.local.remove(&skill.real);
            }
            paths.insert(path, identity);
        }
        let mut tx = Changes::default();
        for (path, identity) in paths {
            let staged = tx.hide(&path)?;
            ensure!(
                entry_info(&staged)?.0 == identity,
                "Installation changed at {}. Review the selection again",
                path.display()
            );
        }
        self.save(state)?;
        tx.finish();
        Ok(())
    }

    pub fn install(
        &mut self,
        root: &Path,
        id: &str,
        payload: &Path,
        record: Record,
    ) -> Result<PathBuf> {
        ensure!(
            safe_component(id) && !id.starts_with('.'),
            "Invalid skill directory name"
        );
        ensure!(
            root == self.home.join(".agents/skills") || root == self.home.join(".claude/skills"),
            "Unknown installation destination"
        );
        fs::create_dir_all(root)?;
        let dest = root.canonicalize()?.join(id);
        ensure!(
            !files::exists(&dest),
            "The destination {} already exists",
            dest.display()
        );
        let mut tx = Changes::default();
        let staged = tx.temp(root)?;
        files::copy_skill(payload, &staged, false)?;
        tx.rename(&staged, &dest)?;
        let mut state = self.state.clone();
        state.records.insert(dest.clone(), record);
        state.searched.remove(&dest);
        state.local.remove(&dest);
        self.save(state)?;
        tx.finish();
        Ok(dest)
    }

    pub fn update(&mut self, skill: &Skill, payload: &Path, mut record: Record) -> Result<()> {
        let dest = &skill.real;
        ensure!(
            skill.entry.canonicalize()? == *dest,
            "The installation path changed. Check for updates again"
        );
        ensure!(
            self.state
                .records
                .get(dest)
                .is_some_and(|r| r.origin == record.origin),
            "The origin changed. Check for updates again"
        );
        record.automatic = self.state.records[dest].automatic;
        let mut tx = Changes::default();
        let staged = tx.temp(dest.parent().context("Missing parent directory")?)?;
        let promote = dest.is_file() && fs::read_dir(payload)?.count() > 1;
        let target = if promote {
            dest.with_extension("")
        } else {
            dest.clone()
        };
        let aliases = if promote {
            ensure!(
                !files::exists(&target),
                "A directory already exists at {}. Kept the single-file installation",
                target.display()
            );
            self.groups()
                .into_iter()
                .flat_map(|g| g.skills)
                .filter(|s| s.entry.is_symlink() && s.real == *dest)
                .map(|s| s.entry)
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        if dest.is_file() && !promote {
            fs::copy(payload.join("SKILL.md"), &staged)?;
        } else {
            files::copy_skill(payload, &staged, false)?;
        }
        let backup = tx.hide(dest)?;
        if files::exists(&backup.join(".git")) {
            tx.rename(&backup.join(".git"), &staged.join(".git"))?;
        }
        tx.rename(&staged, &target)?;
        for alias in aliases {
            tx.hide(&alias)?;
            let tmp = tx.temp(alias.parent().unwrap())?;
            link_to(&target, &tmp)?;
            tx.rename(&tmp, &alias)?;
        }
        let mut state = self.state.clone();
        state.records.remove(dest);
        state.searched.remove(dest);
        state.local.remove(&target);
        state.searched.remove(&target);
        state.records.insert(target, record);
        self.save(state)?;
        tx.finish();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::link_to as symlink;
    use tempfile::tempdir;

    fn put(root: &Path, relative: &str, text: &str) -> Result<PathBuf> {
        let path = root.join(relative);
        fs::create_dir_all(&path)?;
        fs::write(path.join("SKILL.md"), text)?;
        Ok(path)
    }

    fn all_entries(groups: &[Group]) -> HashSet<PathBuf> {
        groups
            .iter()
            .flat_map(|g| g.skills.iter().map(|s| s.entry.clone()))
            .collect()
    }

    #[test]
    fn organize_and_remove_independent_installs() -> Result<()> {
        let tmp = tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let home = store.home.clone();
        let codex = put(&home, ".codex/skills/review", "---\nname: Review\n---\n")?;
        let claude = put(&home, ".claude/skills/pdf", "pdf")?;
        let opencode = home.join(".config/opencode/skills");
        fs::create_dir_all(&opencode)?;
        fs::write(opencode.join("flat.md"), "flat")?;
        let origin = Origin {
            repo: "https://github.com/acme/review".into(),
            branch: "main".into(),
            path: String::new(),
        };
        store.bind(&Skill::read(&codex)?, origin.clone())?;
        let groups = store.groups();
        assert_eq!(
            groups.iter().map(|g| g.skills.len()).collect::<Vec<_>>(),
            [0, 1, 1, 1]
        );
        assert!(store.organize(&groups, &all_entries(&groups)).is_empty());
        let shared = home.join(".agents/skills");
        assert!(!codex.exists() && claude.exists());
        assert_eq!(fs::read_to_string(shared.join("flat/SKILL.md"))?, "flat");
        assert_eq!(store.state.records[&shared.join("review")].origin, origin);
        store.save_origin(&Skill::read(&shared.join("review"))?, origin.clone(), true)?;
        let pinned = put(&home, ".claude/skills/review", "---\nname: Review\n---\n")?;
        store.bind(&Skill::read(&pinned)?, origin.clone())?;
        let groups = store.groups();
        assert!(store.organize(&groups, &all_entries(&groups)).is_empty());
        assert!(!store.state.records[&shared.join("review")].automatic);
        store.uninstall(&Skill::read(&shared.join("pdf"))?)?;
        assert!(claude.is_dir());
        drop(store);
        assert_eq!(
            Store::open(&home)?.state.records[&shared.join("review")].origin,
            origin
        );
        Ok(())
    }

    #[test]
    fn conflicts_and_links_preserve_originals() -> Result<()> {
        let tmp = tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let home = store.home.clone();
        let shared = put(&home, ".agents/skills/conflict", "existing")?;
        let conflict = put(&home, ".codex/skills/conflict", "private")?;
        let external = put(&home, "work/external", "external")?;
        let real = put(&home, ".codex/skills/tool", "tool")?;
        let claude = home.join(".claude/skills");
        fs::create_dir_all(&claude)?;
        symlink(&real, claude.join("tool"))?;
        symlink(&external, home.join(".codex/skills/external"))?;
        symlink(&shared, home.join(".codex/skills/shared-alias"))?;
        let groups = store.groups();
        let issues = store.organize(&groups, &all_entries(&groups));
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(conflict.is_dir() && external.is_dir() && !real.exists());
        assert_eq!(fs::read_to_string(claude.join("tool/SKILL.md"))?, "tool");
        assert!(claude.join("tool").is_symlink());
        store.uninstall(&Skill::read(&claude.join("tool"))?)?;
        assert!(home.join(".agents/skills/tool/SKILL.md").is_file());
        assert!(store.import(&conflict, &store.groups()).is_err());
        assert_eq!(fs::read_to_string(shared.join("SKILL.md"))?, "existing");
        Ok(())
    }

    #[test]
    fn local_classification_follows_moves_and_copies_and_ends_at_removal() -> Result<()> {
        let tmp = tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let home = store.home.clone();
        let moving = put(&home, ".codex/skills/mine", "personal")?;
        let copying = put(&home, ".claude/skills/notes", "notes")?;
        for path in [&moving, &copying] {
            store.set_local(&Skill::read(path)?, true)?;
        }
        let groups = store.groups();
        assert!(store.organize(&groups, &all_entries(&groups)).is_empty());
        drop(store);

        let mut store = Store::open(&home)?;
        let shared = home.join(".agents/skills");
        assert_eq!(
            store.state.local,
            [shared.join("mine"), shared.join("notes"), copying.clone()].into()
        );
        let duplicate = put(&home, ".codex/skills/mine", "personal")?;
        store.bind(
            &Skill::read(&duplicate)?,
            Origin {
                repo: "https://github.com/demo/pack".into(),
                branch: "main".into(),
                path: "mine".into(),
            },
        )?;
        let groups = store.groups();
        assert_eq!(
            store.organize(&groups, &[duplicate.clone()].into()).len(),
            1
        );
        assert!(duplicate.is_dir());
        store.uninstall(&Skill::read(&shared.join("mine"))?)?;
        let replacement = put(&shared, "mine", "different installation")?;
        assert!(matches!(
            store.state.source(&Skill::read(&replacement)?),
            Source::Unknown
        ));
        assert!(matches!(
            store.state.source(&Skill::read(&copying)?),
            Source::Local
        ));
        Ok(())
    }

    #[test]
    fn local_import_records_do_not_imply_authorship() -> Result<()> {
        let tmp = tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let shared = store.home.join(".agents/skills");
        let personal = put(&shared, "personal", "my work")?;
        let published = put(&shared, "published", "downloaded")?;
        let copied = put(&store.home, ".codex/skills/copied", "detached copy")?;
        fs::write(
            store.home.join(".agents/.skill-lock.json"),
            serde_json::to_vec(&serde_json::json!({
                "skills": {
                    "personal": {"sourceType":"local","source":"someone/personal","skillPath":"SKILL.md"},
                    "published": {"sourceType":"github","source":"example/collection","skillPath":"./skills/published/SKILL.md"},
                    "copied": {"sourceType":"github","source":"another/team-manual"}
                }
            }))?,
        )?;
        let mut groups = store.groups();
        store.adopt(&mut groups)?;
        let hint = groups
            .iter()
            .flat_map(|g| &g.skills)
            .find(|s| s.real == copied)
            .unwrap();
        assert!(matches!(store.state.source(hint), Source::Unknown));
        assert!(!hint.source_hints[0].path_known);
        assert_eq!(
            hint.github_repos,
            ["https://github.com/another/team-manual"]
        );
        assert!(matches!(
            store.state.source(&Skill::read(&personal)?),
            Source::Unknown
        ));
        assert_eq!(
            store.state.records[&published].origin.to_string(),
            "https://github.com/example/collection/tree/HEAD/skills/published"
        );
        Ok(())
    }

    #[test]
    fn project_lock_is_a_path_and_revision_hint_for_detached_copies() -> Result<()> {
        let tmp = tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let copy = put(&store.home, ".claude/skills/custom-name", "detached")?;
        fs::write(
            store.home.join("skills-lock.json"),
            serde_json::to_vec(&serde_json::json!({
                "skills":{"custom-name":{"sourceType":"github","source":"org/skills","ref":"refs/heads/stable",
                    "commit":"a".repeat(40),"skillPath":"./skills/published-name/SKILL.md"}}
            }))?,
        )?;
        let mut groups = store.groups();
        store.adopt(&mut groups)?;
        let skill = groups
            .iter()
            .flat_map(|g| &g.skills)
            .find(|s| s.real == copy)
            .unwrap();
        assert!(matches!(store.state.source(skill), Source::Unknown));
        let hint = &skill.source_hints[0];
        assert!(hint.path_known);
        assert_eq!(hint.origin.path, "skills/published-name");
        assert_eq!(hint.origin.branch, "stable");
        assert_eq!(hint.commit, Some("a".repeat(40)));
        Ok(())
    }

    #[test]
    fn import_and_failed_metadata_commit_are_atomic() -> Result<()> {
        let tmp = tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let home = store.home.clone();
        let local = put(&home, "downloads/demo", "demo")?;
        fs::write(local.join("tool.sh"), "echo test")?;
        let dest = store.import(&local, &store.groups())?;
        assert!(!local.exists() && dest.join("tool.sh").is_file());
        let skill = Skill::read(&dest)?;
        store.file = home.join("missing-parent/state");
        assert!(store.uninstall(&skill).is_err());
        assert!(dest.join("tool.sh").is_file());
        Ok(())
    }

    #[test]
    fn batch_removal_preserves_originals_on_failure_and_handles_link_chains() -> Result<()> {
        let tmp = tempdir()?;
        let mut store = Store::open(tmp.path())?;
        let target = put(&store.home, ".agents/skills/item", "shared")?;
        let other = put(&store.home, ".codex/skills/item", "independent")?;
        let link = store.home.join(".codex/skills/link");
        let via = store.home.join(".codex/skills/via");
        symlink(&target, &link)?;
        symlink(&link, &via)?;
        let selected = [&target, &link, &via].map(|p| Skill::read(p).unwrap());
        let saved = store.file.clone();
        store.file = store.home.join("missing/state");
        assert!(store.uninstall_many(&selected).is_err());
        assert!(target.is_dir() && link.is_symlink() && via.is_symlink());
        store.file = saved;
        fs::rename(&via, store.home.join("old-via"))?;
        symlink(&other, &via)?;
        assert!(store.uninstall_many(&selected).is_err());
        assert!(target.is_dir() && link.is_symlink());
        fs::rename(&via, store.home.join("old-other"))?;
        symlink(&link, &via)?;
        store.uninstall_many(&selected)?;
        assert!(!files::exists(&target) && !files::exists(&link) && !files::exists(&via));
        assert_eq!(fs::read_to_string(other.join("SKILL.md"))?, "independent");
        Ok(())
    }
}
