use crate::{
    inventory::{CLAUDE, Group, SHARED, Skill, SystemSkill},
    lookup::{LookupFailure, LookupStatus},
    origin::Origin,
    remote::{Choice, Forge, Manifests, Search},
    store::{Record, SearchAttempt, Source, Store},
};
use anyhow::{Context, Result, anyhow, ensure};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    List,
    Update,
    Consolidate,
    Remove,
}
impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Update => "Update",
            Self::Consolidate => "Consolidate",
            Self::Remove => "Remove",
        }
    }
}

fn count(n: usize, noun: &str) -> String {
    let suffix = if n == 1 { "" } else { "s" };
    format!("{n} {noun}{suffix}")
}

#[derive(Clone)]
enum Field {
    Local,
    Link,
    Origin(Skill),
}
#[derive(Clone)]
enum Intent {
    Install(PathBuf),
    Bind(Skill),
}
#[derive(Clone, Copy)]
enum Wait {
    Task(&'static str),
    RemoteSkills {
        started: Instant,
        counts: Option<(usize, usize)>,
    },
}

fn remote_read_bar(elapsed: Duration, counts: Option<(usize, usize)>) -> String {
    const WIDTH: usize = 12;
    if let Some((read, total)) = counts {
        let filled = read * WIDTH / total;
        return format!(
            "[{}{}] {read}/{total}",
            "#".repeat(filled),
            "-".repeat(WIDTH - filled)
        );
    }
    let travel = WIDTH - 3;
    let step = (elapsed.as_millis() / 120 % (2 * travel) as u128) as usize;
    let left = step.min(2 * travel - step);
    format!("[{}###{}]", " ".repeat(left), " ".repeat(travel - left))
}

#[derive(Clone)]
enum Screen {
    Home,
    OriginIssues,
    Groups(Mode),
    Skills(Mode, Option<PathBuf>),
    Install,
    Input(Field),
    Targets(String),
    Choose(Intent, Vec<Choice>),
    Details(Skill),
    Delete(Vec<Skill>),
    UpdateAll,
    Wait(u64, Wait),
    Report(String, Vec<String>),
}
struct Frame {
    screen: Screen,
    index: usize,
    text: String,
    searching: bool,
    editing: bool,
}
impl Frame {
    fn new(screen: Screen) -> Self {
        Self {
            screen,
            index: 0,
            text: String::new(),
            searching: false,
            editing: false,
        }
    }
}

enum Action {
    Menu(usize),
    Group(Mode, PathBuf),
    Skill(Skill),
    Local,
    Link,
    Target(String, PathBuf),
    Choice(Intent, Choice),
    None,
}
pub struct Row {
    pub left: String,
    pub right: String,
    action: Action,
}
impl Row {
    fn new(left: impl Into<String>, right: impl Into<String>, action: Action) -> Self {
        Self {
            left: left.into(),
            right: right.into(),
            action,
        }
    }
}
pub struct Page {
    pub title: String,
    pub selection: Option<(usize, usize)>,
    pub home: bool,
    pub empty_message: Option<&'static str>,
    pub numbered: bool,
    pub wrap: bool,
    pub subtitle: String,
    pub rows: Vec<Row>,
    pub footer: &'static str,
    pub note: String,
    pub origins: Option<OriginProgress>,
    pub issue_summary: Option<String>,
    pub index: usize,
}

type Outcome<T> = std::result::Result<T, String>;
type Download = (TempDir, Record);
enum Message {
    SearchStarted,
    SearchWorkerIdle,
    Found(Arc<Lookup>, Result<Option<Origin>, LookupFailure>),
    CollectionHistory((String, String), Option<Arc<Manifests>>),
    Checked(u64, PathBuf, Origin, Outcome<Option<String>>),
    ReadProgress(u64, Option<(usize, usize)>),
    Choices(u64, Intent, Outcome<Vec<Choice>>),
    Install(u64, PathBuf, String, Outcome<Download>),
    Updates(u64, Vec<(Skill, Outcome<Download>)>, Vec<String>),
}

enum Check {
    Pending,
    Current,
    Available(String),
    Failed(String),
}

pub struct App {
    pub store: Store,
    groups: Vec<Group>,
    stack: Vec<Frame>,
    forge: Forge,
    tx: Sender<Message>,
    rx: Receiver<Message>,
    search: Option<OriginQueue>,
    search_threads: Vec<thread::JoinHandle<()>>,
    pending: HashMap<PathBuf, Arc<Lookup>>,
    checks: HashMap<PathBuf, Check>,
    generation: Arc<AtomicU64>,
    ticket: u64,
    chosen: HashSet<PathBuf>,
    co: bool,
    pub note: String,
    pub quit: bool,
}

const ORIGIN_TIMEOUT: Duration = Duration::from_secs(60);
const COLLECTION_HISTORY_TIMEOUT: Duration = Duration::from_secs(30);
const UPDATE_WORKERS: usize = 2;

pub struct OriginProgress {
    pub checked: usize,
    pub total: usize,
    pub found: usize,
}

struct OriginQueue {
    index: Search,
    jobs: Sender<Arc<Lookup>>,
    waiting: VecDeque<Arc<Lookup>>,
    idle: usize,
    history: Sender<(Origin, Arc<Manifests>)>,
    // Each confirmed branch gets one background history pass per session.
    histories: HashMap<(String, String), bool>,
    outcomes: HashMap<PathBuf, bool>,
    stopped: Arc<AtomicBool>,
}

impl OriginQueue {
    fn dispatch(&mut self) -> Result<()> {
        while self.idle > 0 {
            let Some(job) = self.waiting.pop_front() else {
                break;
            };
            if !job.done() {
                self.jobs
                    .send(job)
                    .context("The origin search stopped unexpectedly")?;
                self.idle -= 1;
            }
        }
        Ok(())
    }

    fn record(&mut self, path: PathBuf, matched: bool) {
        *self.outcomes.entry(path).or_default() |= matched;
    }

    fn progress(&self, pending: usize) -> OriginProgress {
        OriginProgress {
            checked: self.outcomes.len(),
            total: self.outcomes.len() + pending,
            found: self.outcomes.values().filter(|matched| **matched).count(),
        }
    }
}

impl Drop for OriginQueue {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

struct Lookup {
    skill: Skill,
    collections: Arc<Vec<(String, String)>>,
    previous: Option<Origin>,
    deadline: OnceLock<Instant>,
    status: Arc<LookupStatus>,
    finished: AtomicBool,
}

impl Lookup {
    fn accepts(&self, source: Source<'_>) -> bool {
        match source {
            Source::Unknown => self.previous.is_none(),
            Source::Remote(origin) => self.previous.as_ref() == Some(origin),
            _ => false,
        }
    }

    fn timed_out(&self) -> bool {
        self.deadline
            .get()
            .is_some_and(|end| Instant::now() >= *end)
    }

    fn done(&self) -> bool {
        self.finished.load(Ordering::Relaxed) || self.timed_out()
    }

    fn cancel(&self) {
        self.finished.store(true, Ordering::Relaxed);
    }

    fn report(self: &Arc<Self>, answer: Result<Option<Origin>>, out: &Sender<Message>) {
        if self.finished.swap(true, Ordering::Relaxed) {
            return;
        }
        let result = match answer {
            Ok(Some(origin)) => Ok(Some(origin)),
            other => {
                let limit = self.timed_out().then_some(ORIGIN_TIMEOUT.as_secs());
                self.status
                    .failure(other.err(), limit)
                    .map_or(Ok(None), Err)
            }
        };
        let _ = out.send(Message::Found(self.clone(), result));
    }
}

fn origin_worker_count(search: &Search) -> usize {
    if search.uses_code_search() { 3 } else { 2 }
}

fn origin_workers(
    search: Search,
    out: Sender<Message>,
) -> (OriginQueue, Vec<thread::JoinHandle<()>>) {
    let mut threads = Vec::new();
    let (input, jobs) = mpsc::channel::<Arc<Lookup>>();
    let jobs = Arc::new(Mutex::new(jobs));
    let workers = origin_worker_count(&search);
    for _ in 0..workers {
        let jobs = jobs.clone();
        let search = search.clone();
        let out = out.clone();
        threads.push(thread::spawn(move || {
            loop {
                let next = jobs.lock().unwrap().recv();
                let Ok(job) = next else { break };
                if !job.done() {
                    job.deadline.get_or_init(|| Instant::now() + ORIGIN_TIMEOUT);
                    let _ = out.send(Message::SearchStarted);
                    let answer = search.tracking(job.status.clone()).discover(
                        &job.skill,
                        &job.collections,
                        job.previous.as_ref(),
                        || job.done(),
                    );
                    job.report(answer, &out);
                }
                let _ = out.send(Message::SearchWorkerIdle);
            }
        }));
    }
    let (history, jobs) = mpsc::channel::<(Origin, Arc<Manifests>)>();
    let stopped = Arc::new(AtomicBool::new(false));
    let stop = stopped.clone();
    let index = search.clone();
    threads.push(thread::spawn(move || {
        for (origin, collection) in jobs {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let deadline = Instant::now() + COLLECTION_HISTORY_TIMEOUT;
            let done = || stop.load(Ordering::Relaxed) || Instant::now() >= deadline;
            let full = index.with_history(&collection, &done).ok();
            let _ = out.send(Message::CollectionHistory(
                (origin.repo, origin.branch),
                full,
            ));
        }
    }));
    (
        OriginQueue {
            index: search,
            jobs: input,
            waiting: VecDeque::new(),
            idle: workers,
            history,
            histories: HashMap::new(),
            outcomes: HashMap::new(),
            stopped,
        },
        threads,
    )
}

impl Drop for App {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        for job in self.pending.values() {
            job.cancel();
        }
        drop(self.search.take());
        for worker in self.search_threads.drain(..) {
            let _ = worker.join();
        }
    }
}

impl App {
    pub fn open(home: &Path, forge: Forge) -> Result<Self> {
        Self::with_search(home, forge, Search::new(forge))
    }

    fn with_search(home: &Path, forge: Forge, index: Search) -> Result<Self> {
        let store = Store::open(home)?;
        let (tx, rx) = mpsc::channel();
        let (search, search_threads) = origin_workers(index, tx.clone());
        let mut app = Self {
            store,
            groups: vec![],
            stack: vec![Frame::new(Screen::Home)],
            forge,
            tx,
            rx,
            search: Some(search),
            search_threads,
            pending: HashMap::new(),
            checks: HashMap::new(),
            generation: Arc::default(),
            ticket: 0,
            chosen: HashSet::new(),
            co: false,
            note: String::new(),
            quit: false,
        };
        app.refresh()?;
        app.search.as_mut().unwrap().dispatch()?;
        Ok(app)
    }
    fn frame(&self) -> &Frame {
        self.stack.last().unwrap()
    }
    fn frame_mut(&mut self) -> &mut Frame {
        self.stack.last_mut().unwrap()
    }
    fn push(&mut self, screen: Screen) {
        self.stack.push(Frame::new(screen));
        self.co = false;
    }
    fn pop(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
        }
        self.co = false;
    }
    fn short(&self, path: &Path) -> String {
        path.strip_prefix(&self.store.home)
            .map(|rel| {
                format!(
                    "~/{}",
                    rel.to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/")
                )
            })
            .unwrap_or_else(|_| path.display().to_string())
    }
    fn refresh(&mut self) -> Result<()> {
        self.refresh_origins(false)
    }

    fn refresh_origins(&mut self, retry: bool) -> Result<()> {
        self.groups = self.store.groups();
        self.store.adopt(&mut self.groups)?;
        self.pending.retain(|path, job| {
            let keep = self.groups.iter().flat_map(|g| &g.skills).any(|s| {
                job.accepts(self.store.state.source(s))
                    && s.entry == job.skill.entry
                    && s.real == *path
                    && s.search_key() == job.skill.search_key()
            });
            if !keep {
                job.cancel();
            }
            keep
        });
        let retry_path = match &self.frame().screen {
            Screen::Details(s) if retry => Some(s.real.clone()),
            _ => None,
        };
        let collections = Arc::new(self.store.state.github_collections());
        for s in self.groups.iter().flat_map(|g| &g.skills) {
            let retry_this = retry && retry_path.as_ref().is_none_or(|path| path == &s.real);
            let previous = match self.store.state.source(s) {
                Source::Unknown => None,
                Source::Remote(origin)
                    if retry_path.as_ref() == Some(&s.real)
                        && s.system.is_none()
                        && origin.repo.starts_with("https://github.com/") =>
                {
                    Some(origin.clone())
                }
                _ => continue,
            };
            if self.pending.contains_key(&s.real)
                || (!retry_this && self.store.attempt(s).is_some())
            {
                continue;
            }
            let lookup = Arc::new(Lookup {
                skill: s.clone(),
                collections: collections.clone(),
                previous,
                deadline: OnceLock::new(),
                status: Arc::default(),
                finished: AtomicBool::new(false),
            });
            let queue = self.search.as_mut().unwrap();
            if self.pending.is_empty() && !queue.histories.values().any(|busy| *busy) {
                queue.outcomes.clear();
            }
            queue.outcomes.remove(&s.real);
            self.pending.insert(s.real.clone(), lookup.clone());
            queue.waiting.push_back(lookup);
        }
        Ok(())
    }
    fn start_checks(&mut self) {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.checks.clear();
        let mut branches = BTreeMap::<_, Vec<_>>::new();
        for s in self.groups.iter().flat_map(|g| &g.skills) {
            if s.system != Some(SystemSkill::CodexOriginal)
                && let Some(r) = self.store.state.records.get(&s.real)
                && self.checks.insert(s.real.clone(), Check::Pending).is_none()
            {
                branches
                    .entry((r.origin.repo.clone(), r.origin.branch.clone()))
                    .or_default()
                    .push((s.real.clone(), r.clone()));
            }
        }
        let workers = branches.len().min(UPDATE_WORKERS);
        let jobs = Arc::new(Mutex::new(branches.into_iter()));
        let forge = self.forge;
        for _ in 0..workers {
            let jobs = jobs.clone();
            let active = self.generation.clone();
            let tx = self.tx.clone();
            thread::spawn(move || {
                while active.load(Ordering::Relaxed) == generation {
                    let next = jobs.lock().unwrap().next();
                    let Some(((repo, branch), installs)) = next else {
                        break;
                    };
                    let catalog = forge.catalog(&repo, &branch).map_err(|e| format!("{e:#}"));
                    for (path, record) in installs {
                        if active.load(Ordering::Relaxed) != generation {
                            return;
                        }
                        let result = match &catalog {
                            Ok(cat) => forge
                                .update_key(cat, &path, &record)
                                .map_err(|e| format!("{e:#}")),
                            Err(e) => Err(e.clone()),
                        };
                        if tx
                            .send(Message::Checked(generation, path, record.origin, result))
                            .is_err()
                        {
                            return;
                        }
                    }
                }
            });
        }
    }

    fn wait(&mut self, work: Wait) -> u64 {
        self.ticket += 1;
        self.push(Screen::Wait(self.ticket, work));
        self.ticket
    }
    fn waiting(&self, id: u64) -> bool {
        matches!(&self.frame().screen,Screen::Wait(n,_) if *n==id)
    }
    fn resolve(&mut self, link: String, intent: Intent) {
        let ticket = self.wait(Wait::RemoteSkills {
            started: Instant::now(),
            counts: None,
        });
        let forge = self.forge;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = forge
                .resolve(&link, |counts| {
                    let _ = tx.send(Message::ReadProgress(ticket, counts));
                })
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Message::Choices(ticket, intent, result));
        });
    }
    fn choose(&mut self, intent: Intent, c: Choice) -> Result<()> {
        match intent {
            Intent::Bind(skill) => {
                self.store.bind(&skill, c.origin)?;
                if let Some(job) = self.pending.remove(&skill.real) {
                    job.cancel();
                }
                self.return_to_list();
                self.note = format!("Saved the remote origin for {}", skill.name);
            }
            Intent::Install(root) => {
                let ticket = self.wait(Wait::Task("Downloading skill…"));
                let forge = self.forge;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    let result = forge.fetch_choice(&c).map_err(|e| format!("{e:#}"));
                    let _ = tx.send(Message::Install(ticket, root, c.id, result));
                });
            }
        }
        Ok(())
    }
    fn return_to_list(&mut self) {
        while self.stack.len() > 1
            && !matches!(
                self.frame().screen,
                Screen::Skills(..) | Screen::Details(_) | Screen::Install | Screen::Groups(_)
            )
        {
            self.pop();
        }
    }

    fn origin_label(&self, skill: &Skill) -> String {
        match self.store.state.source(skill) {
            Source::Remote(origin) => origin.to_string(),
            Source::System => "System skill".into(),
            Source::Local => "Local skill".into(),
            Source::Unknown => "No tracked origin".into(),
        }
    }

    fn list_origin(&self, skill: &Skill) -> String {
        if matches!(self.store.state.source(skill), Source::Unknown) {
            if let Some(job) = self.pending.get(&skill.real) {
                return if job.deadline.get().is_none() {
                    "Queued".into()
                } else if let Some(stage) = job.status.stage() {
                    format!("Checking · {}", stage.label())
                } else {
                    "Searching…".into()
                };
            }
            if let Some(attempt) = self.store.attempt(skill) {
                return attempt.summary();
            }
        }
        self.origin_label(skill)
    }

    fn origin_issues(&self) -> impl Iterator<Item = (&Group, &Skill, &SearchAttempt)> {
        let mut seen = HashSet::new();
        self.groups
            .iter()
            .flat_map(|g| g.skills.iter().map(move |s| (g, s)))
            .filter_map(move |(g, s)| {
                if self.pending.contains_key(&s.real)
                    || !matches!(self.store.state.source(s), Source::Unknown)
                    || !seen.insert(&s.real)
                {
                    return None;
                }
                self.store.attempt(s).map(|attempt| (g, s, attempt))
            })
    }

    fn issue_summary(&self) -> Option<String> {
        let mut counts = BTreeMap::new();
        for (_, _, attempt) in self.origin_issues() {
            *counts.entry(attempt.issue()).or_insert(0usize) += 1;
        }
        if counts.is_empty() {
            return None;
        }
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts.sort_by_key(|(issue, count)| {
            (
                *issue == crate::lookup::Issue::NoMatch,
                std::cmp::Reverse(*count),
                *issue,
            )
        });
        let mut parts = vec!["F Issues".to_owned()];
        parts.extend(
            counts
                .into_iter()
                .map(|(issue, n)| format!("{} {n}", issue.label())),
        );
        Some(parts.join(" · "))
    }

    fn groups_for(&self, mode: Mode) -> impl Iterator<Item = &Group> {
        self.groups
            .iter()
            .filter(move |g| mode != Mode::Consolidate || g.name != SHARED)
    }

    fn eligible(&self, mode: Mode, skill: &Skill) -> bool {
        (mode == Mode::List || skill.system != Some(SystemSkill::CodexOriginal))
            && (mode != Mode::Update
                || matches!(self.checks.get(&skill.real), Some(Check::Available(_))))
    }

    fn skills_for(&self, mode: Mode) -> impl Iterator<Item = (&Group, &Skill)> {
        self.groups_for(mode)
            .flat_map(|g| g.skills.iter().map(move |s| (g, s)))
            .filter(move |(_, s)| self.eligible(mode, s))
    }

    fn pending_checks(&self) -> usize {
        self.checks
            .values()
            .filter(|c| matches!(c, Check::Pending))
            .count()
    }

    fn apply_updates(&mut self, all: bool) -> Result<()> {
        if all && self.pending_checks() > 0 {
            self.push(Screen::UpdateAll);
            return Ok(());
        }
        let mut jobs = vec![];
        let mut seen = HashSet::new();
        for (_, s) in self.skills_for(Mode::Update) {
            if (all || self.chosen.contains(&s.entry))
                && seen.insert(s.real.clone())
                && let Some(Check::Available(key)) = self.checks.get(&s.real)
                && let Some(record) = self.store.state.records.get(&s.real)
            {
                jobs.push((s.clone(), record.origin.clone(), key.clone()));
            }
        }
        let mut skipped = Vec::new();
        if all {
            for (path, check) in &self.checks {
                if let Check::Failed(e) = check {
                    skipped.push(format!("Check failed · {} · {e}", self.short(path)));
                }
            }
            skipped.sort();
            if jobs.is_empty() {
                if skipped.is_empty() {
                    self.note = "No updates available".into();
                } else {
                    skipped.insert(0, "No confirmed updates".into());
                    self.push(Screen::Report("Update results".into(), skipped));
                }
                return Ok(());
            }
        }
        ensure!(
            !jobs.is_empty(),
            "Press Space to select at least one skill to update"
        );
        let ticket = self.wait(Wait::Task(if all {
            "Updating all skills…"
        } else {
            "Fetching selected updates…"
        }));
        let tx = self.tx.clone();
        let forge = self.forge;
        thread::spawn(move || {
            let items = jobs
                .into_iter()
                .map(|(s, origin, key)| {
                    let result = forge
                        .fetch(&origin)
                        .and_then(|d| {
                            ensure!(
                                d.1.baseline.as_ref() == Some(&key),
                                "The remote skill changed. Check for updates again"
                            );
                            Ok(d)
                        })
                        .map_err(|e| format!("{e:#}"));
                    (s, result)
                })
                .collect();
            let _ = tx.send(Message::Updates(ticket, items, skipped));
        });
        Ok(())
    }

    pub fn drain(&mut self) -> bool {
        for job in self.pending.values() {
            if job.timed_out() {
                let best = self
                    .search
                    .as_ref()
                    .unwrap()
                    .index
                    .cached_origin(&job.skill, None);
                job.report(Ok(best), &self.tx);
            }
        }
        let mut changed = self.pending.values().any(|job| job.status.take_changed());
        while let Ok(msg) = self.rx.try_recv() {
            changed = true;
            if let Err(e) = self.receive(msg) {
                self.note = format!("{e:#}");
            }
        }
        // Apply all completed collection matches before giving a free worker its next lookup.
        if let Err(e) = self.search.as_mut().unwrap().dispatch() {
            self.note = format!("{e:#}");
            changed = true;
        }
        changed
    }

    pub fn animating(&self) -> bool {
        matches!(
            self.frame().screen,
            Screen::Wait(_, Wait::RemoteSkills { counts: None, .. })
        )
    }

    fn bind_cached_origins(&mut self) -> Result<bool> {
        let queue = self.search.as_mut().unwrap();
        let bound = self
            .store
            .bind_cached_origins(&self.groups, |skill, previous| {
                if previous.is_none()
                    && let Some(origin) = queue.index.confirmed_collection_origin(skill)
                {
                    return Some(origin);
                }
                if self.pending.contains_key(&skill.real) {
                    return None;
                }
                queue.index.cached_origin(skill, previous)
            })?;
        let changed = !bound.is_empty();
        for path in bound {
            if let Some(job) = self.pending.remove(&path) {
                job.cancel();
            }
            queue.record(path, true);
        }
        Ok(changed)
    }

    fn expand_collection(&mut self, origin: Origin) -> Result<()> {
        let collection = self
            .search
            .as_ref()
            .unwrap()
            .index
            .confirm_collection(&origin);
        self.bind_cached_origins()?;
        let Some(collection) = collection else {
            return Ok(());
        };
        let index = &self.search.as_ref().unwrap().index;
        let needs_history = self.groups.iter().flat_map(|group| &group.skills).any(|s| {
            collection.needs_history(s)
                && (matches!(self.store.state.source(s), Source::Unknown)
                    || self.store.state.records.get(&s.real).is_some_and(|record| {
                        record.automatic
                            && index.outranks(&origin.repo, &record.origin.repo)
                            && index.cached_origin(s, Some(&record.origin)).is_some()
                    }))
        });
        if needs_history {
            let queue = self.search.as_mut().unwrap();
            let key = (origin.repo.clone(), origin.branch.clone());
            if let std::collections::hash_map::Entry::Vacant(entry) = queue.histories.entry(key) {
                queue
                    .history
                    .send((origin, collection))
                    .context("The collection history lookup stopped unexpectedly")?;
                entry.insert(true);
            }
        }
        Ok(())
    }

    fn recheck_open_updates(&mut self) {
        if self
            .stack
            .iter()
            .any(|f| matches!(f.screen, Screen::Skills(Mode::Update, _)))
        {
            self.start_checks();
        }
    }

    fn receive(&mut self, msg: Message) -> Result<()> {
        match msg {
            Message::SearchWorkerIdle => self.search.as_mut().unwrap().idle += 1,
            Message::Found(job, result) => {
                let s = &job.skill;
                if !self
                    .pending
                    .get(&s.real)
                    .is_some_and(|current| Arc::ptr_eq(current, &job))
                {
                    return Ok(());
                }
                self.pending.remove(&s.real);
                if !job.accepts(self.store.state.source(s)) {
                    return Ok(());
                }
                let Some(current) = self
                    .groups
                    .iter()
                    .flat_map(|g| &g.skills)
                    .find(|v| v.real == s.real && v.entry == s.entry)
                    .and_then(|v| {
                        let mut current = Skill::read(&v.entry).ok()?;
                        current.source_hints.clone_from(&v.source_hints);
                        Some(current)
                    })
                else {
                    return self.refresh();
                };
                if current.real != s.real || current.search_key() != s.search_key() {
                    return self.refresh();
                }
                let index = &self.search.as_ref().unwrap().index;
                let found = if let Some(old) = &job.previous {
                    let best = index.cached_origin(s, Some(old));
                    if let Some(origin) = &best
                        && !old.tracks(origin)
                    {
                        self.store.save_origin(&current, origin.clone(), true)?;
                        self.note = format!("Updated the origin for {}", s.name);
                    } else if let Err(failure) = &result {
                        self.note = format!("Recheck for {} · {}", s.name, failure.detail());
                    } else {
                        self.note = format!("Kept the existing origin for {}", s.name);
                    }
                    best
                } else {
                    let best = index
                        .confirmed_collection_origin(s)
                        .or_else(|| index.cached_origin(s, None));
                    let result = best.map_or(result, |origin| Ok(Some(origin)));
                    let found = result.as_ref().ok().cloned().flatten();
                    self.store.finish_lookup(&current, result)?;
                    found
                };
                self.search
                    .as_mut()
                    .unwrap()
                    .record(s.real.clone(), found.is_some());
                if let Some(origin) = found {
                    self.expand_collection(origin)?;
                    self.recheck_open_updates();
                }
            }
            Message::CollectionHistory(key, index) => {
                let still_tracked = self
                    .store
                    .state
                    .records
                    .values()
                    .any(|r| r.origin.repo == key.0 && r.origin.branch == key.1);
                self.search.as_mut().unwrap().histories.insert(key, false);
                if still_tracked && index.is_some() && self.bind_cached_origins()? {
                    self.recheck_open_updates();
                }
            }
            Message::Checked(gen_id, p, origin, result)
                if gen_id == self.generation.load(Ordering::Relaxed)
                    && self
                        .store
                        .state
                        .records
                        .get(&p)
                        .is_some_and(|r| r.origin == origin) =>
            {
                self.checks.insert(
                    p,
                    match result {
                        Ok(Some(key)) => Check::Available(key),
                        Ok(None) => Check::Current,
                        Err(e) => Check::Failed(e),
                    },
                );
                if matches!(self.frame().screen, Screen::UpdateAll) && self.pending_checks() == 0 {
                    self.pop();
                    self.apply_updates(true)?;
                }
            }
            Message::ReadProgress(id, progress) => {
                if let Screen::Wait(ticket, Wait::RemoteSkills { counts, .. }) =
                    &mut self.frame_mut().screen
                    && *ticket == id
                {
                    *counts = progress;
                }
            }
            Message::Choices(id, intent, result) if self.waiting(id) => {
                self.pop();
                let mut choices = result.map_err(|e| anyhow!(e))?;
                if choices.len() == 1 {
                    self.choose(intent, choices.remove(0))?;
                } else {
                    self.push(Screen::Choose(intent, choices));
                }
            }
            Message::Install(id, root, name, result) if self.waiting(id) => {
                self.pop();
                let (tmp, record) = result.map_err(|e| anyhow!(e))?;
                let dest = self.store.install(&root, &name, tmp.path(), record)?;
                self.return_to_list();
                self.refresh()?;
                self.note = format!("Installed {}", self.short(&dest));
            }
            Message::Updates(id, items, skipped) if self.waiting(id) => {
                self.pop();
                let mut lines = vec![];
                for (s, item) in items {
                    let result = item
                        .map_err(|e| anyhow!(e))
                        .and_then(|(tmp, r)| self.store.update(&s, tmp.path(), r));
                    lines.push(match result {
                        Ok(()) => format!("Updated {}", self.short(&s.entry)),
                        Err(e) => format!("{} · {e:#}", self.short(&s.entry)),
                    });
                }
                lines.extend(skipped);
                self.chosen.clear();
                self.refresh()?;
                self.start_checks();
                self.push(Screen::Report("Update results".into(), lines));
            }
            _ => (),
        }
        Ok(())
    }

    fn rows(&self) -> Vec<Row> {
        let frame = self.frame();
        match &frame.screen {
            Screen::Home => [
                (Mode::List.label(), "Find installed skills by agent"),
                ("Install", "Import a local skill or install from a URL"),
                (Mode::Update.label(), "Update selected skills or update all"),
                ("Consolidate", "Move or copy skills to ~/.agents/skills/"),
                (Mode::Remove.label(), "Remove selected skill installations"),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (l, r))| Row::new(l, r, Action::Menu(i)))
            .collect(),
            Screen::Groups(mode) => {
                let counts: Vec<_> = self
                    .groups_for(*mode)
                    .map(|g| g.skills.iter().filter(|s| self.eligible(*mode, s)).count())
                    .collect();
                let max = *counts.iter().max().unwrap_or(&0);
                self.groups_for(*mode)
                    .zip(counts)
                    .map(|(g, n)| {
                        let blocks = if max == 0 { 0 } else { (n * 8).div_ceil(max) };
                        let bar = format!("{}{}", "█".repeat(blocks), " ".repeat(8 - blocks));
                        Row::new(
                            format!("{bar}  {}  {}", g.name, self.short(&g.root)),
                            count(
                                n,
                                if *mode == Mode::Update {
                                    "update"
                                } else {
                                    "skill"
                                },
                            ),
                            Action::Group(*mode, g.root.clone()),
                        )
                    })
                    .collect()
            }
            Screen::Skills(mode, root) => {
                let query = frame.text.to_lowercase();
                self.skills_for(*mode)
                    .filter(|(g, s)| {
                        root.as_ref().is_none_or(|r| r == &g.root)
                            && s.name.to_lowercase().contains(&query)
                    })
                    .map(|(g, s)| {
                        let left = if *mode != Mode::List {
                            let mark = if self.chosen.contains(&s.entry) {
                                "●"
                            } else {
                                "○"
                            };
                            format!("{mark} {}", s.name)
                        } else if root.is_none() {
                            format!("{} · {}", g.name, s.name)
                        } else {
                            s.name.clone()
                        };
                        let right = match mode {
                            Mode::Consolidate => {
                                let action = if g.name == CLAUDE { "Copy" } else { "Move" };
                                format!("{action} · {}", self.short(&s.entry))
                            }
                            Mode::Remove => self.short(&s.entry),
                            Mode::List | Mode::Update => {
                                let origin = self.list_origin(s);
                                if *mode == Mode::Update && root.is_none() {
                                    format!("{} · {origin}", self.short(&s.entry))
                                } else {
                                    origin
                                }
                            }
                        };
                        Row::new(left, right, Action::Skill(s.clone()))
                    })
                    .collect()
            }
            Screen::Install => vec![
                Row::new(
                    "Import local skill",
                    "Move to ~/.agents/skills/",
                    Action::Local,
                ),
                Row::new("Install from URL", "GitHub / Gitee", Action::Link),
            ],
            Screen::Targets(link) => [".agents/skills", ".claude/skills"]
                .into_iter()
                .map(|s| {
                    Row::new(
                        format!("~/{s}/"),
                        "",
                        Action::Target(link.clone(), self.store.home.join(s)),
                    )
                })
                .collect(),
            Screen::Choose(intent, choices) => choices
                .iter()
                .map(|c| {
                    Row::new(
                        &c.name,
                        if c.origin.path.is_empty() {
                            "/"
                        } else {
                            &c.origin.path
                        },
                        Action::Choice(intent.clone(), c.clone()),
                    )
                })
                .collect(),
            Screen::Delete(skills) => {
                let mut rows = Vec::new();
                for skill in skills {
                    rows.push(Row::new(self.short(&skill.entry), "", Action::None));
                    if !skill.entry.is_symlink() {
                        for (_, alias) in self.skills_for(Mode::List).filter(|(_, a)| {
                            a.real == skill.real
                                && a.entry != skill.entry
                                && !self.chosen.contains(&a.entry)
                        }) {
                            rows.push(Row::new(
                                format!("Linked from {}", self.short(&alias.entry)),
                                "",
                                Action::None,
                            ));
                        }
                    }
                }
                rows
            }
            Screen::Details(s) => {
                let mut rows = vec![
                    Row::new(self.short(&s.entry), "", Action::None),
                    Row::new(self.origin_label(s), "", Action::None),
                ];
                if let Some(system) = s.system {
                    rows.push(Row::new(
                        format!("Provided by {}", system.provider()),
                        "",
                        Action::None,
                    ));
                } else if matches!(self.store.state.source(s), Source::Unknown)
                    && !self.pending.contains_key(&s.real)
                    && let Some(attempt) = self.store.attempt(s)
                {
                    let message = match attempt {
                        SearchAttempt::Miss(_) => {
                            "No match among the checked GitHub repositories".into()
                        }
                        SearchAttempt::Incomplete { failure, .. } => {
                            format!("Origin lookup incomplete · {}", failure.detail())
                        }
                    };
                    rows.push(Row::new(message, "", Action::None));
                }
                rows
            }
            Screen::OriginIssues => self
                .origin_issues()
                .map(|(g, s, attempt)| {
                    Row::new(
                        format!("{} · {} · {}", s.name, g.name, attempt.summary()),
                        "",
                        Action::Skill(s.clone()),
                    )
                })
                .collect(),
            Screen::Report(_, lines) => lines
                .iter()
                .map(|l| Row::new(l, "", Action::None))
                .collect(),
            _ => vec![],
        }
    }

    pub fn page(&self) -> Page {
        let frame = self.frame();
        let mut subtitle = String::new();
        let mut footer = "↑↓ Select  |  Enter Open  |  Esc Back";
        let title = match &frame.screen {
            Screen::OriginIssues => {
                footer = "↑↓ Scroll  |  Enter Details  |  R Retry  |  Esc Back";
                "Origin issues".into()
            }
            Screen::Home => {
                footer = "↑↓ / 1–5 Select  |  Enter Open  |  Q Quit";
                subtitle = crate::TAGLINE.into();
                concat!("Squirrel v", env!("CARGO_PKG_VERSION")).into()
            }
            Screen::Groups(m) => {
                footer = match m {
                    Mode::List => "↑↓  |  Enter Open  |  / Search  |  R Refresh  |  Esc Back",
                    Mode::Update => {
                        "↑↓  |  Enter Open  |  Tab All skills  |  A Update all  |  R Recheck  |  Q Cancel"
                    }
                    _ => "↑↓  |  Enter Open  |  Tab All skills  |  Q Cancel",
                };
                subtitle = "Select an installation directory.".into();
                if *m == Mode::List {
                    m.label().into()
                } else {
                    format!("{} · Directories", m.label())
                }
            }
            Screen::Skills(m, root) => {
                footer = match m {
                    Mode::List => {
                        "↑↓  |  Enter Details  |  / Search  |  CO Change origin  |  Esc Back"
                    }
                    Mode::Update => {
                        "↑↓  |  Space Select  |  Enter Update  |  A Update all  |  / Search  |  Tab Dirs  |  R Recheck  |  Q Cancel"
                    }
                    Mode::Consolidate => {
                        "↑↓  |  Space Select  |  Enter Consolidate  |  / Search  |  Tab Dirs  |  Q Cancel"
                    }
                    Mode::Remove => {
                        "↑↓  |  Space Select  |  Enter Review  |  / Search  |  Tab Dirs  |  Q Cancel"
                    }
                };
                if *m == Mode::List {
                    subtitle = "Select a skill to view its path and origin.".into();
                } else {
                    subtitle = root.as_ref().map(|r| self.short(r)).unwrap_or_default();
                    if *m == Mode::Consolidate {
                        if !subtitle.is_empty() {
                            subtitle.push_str("  →  ");
                        }
                        subtitle.push_str("Destination  ~/.agents/skills/");
                    }
                }
                if frame.searching {
                    subtitle = format!("/ {}{}", frame.text, if frame.editing { "▏" } else { "" });
                }
                if frame.editing {
                    footer = "Type to filter  |  ↑↓  |  Enter Done  |  Esc Back";
                }
                if *m == Mode::List {
                    format!(
                        "List · {}",
                        root.as_ref()
                            .map(|r| self.short(r))
                            .unwrap_or_else(|| "All installed skills".into())
                    )
                } else {
                    format!("Select Skills to {}", m.label())
                }
            }
            Screen::Install => {
                subtitle = "Choose a source for the skill.".into();
                "Install".into()
            }
            Screen::Input(field) => {
                footer = "Enter Submit  |  Esc Cancel";
                subtitle = format!("› {}▏", frame.text);
                match field {
                    Field::Link => "Enter a GitHub or Gitee URL".into(),
                    Field::Local => "Enter a local skill path".into(),
                    Field::Origin(s) => {
                        footer = "Paste a URL or type local  |  Enter Submit  |  Esc Cancel";
                        format!("Change origin for {}", s.name)
                    }
                }
            }
            Screen::Targets(_) => "Install · Choose a destination".into(),
            Screen::Choose(_, _) => "Select a skill from the repository".into(),
            Screen::Details(s) => {
                footer = match self.store.state.source(s) {
                    Source::Unknown => {
                        "L Mark as local  |  R Retry  |  CO Change origin  |  Esc Back"
                    }
                    Source::Local => "L Unmark local  |  CO Change origin  |  Esc Back",
                    Source::Remote(origin)
                        if s.system.is_none() && origin.repo.starts_with("https://github.com/") =>
                    {
                        "R Recheck origin  |  CO Change origin  |  Esc Back"
                    }
                    Source::System | Source::Remote(_) => "CO Change origin  |  Esc Back",
                };
                format!("{} · {}", Mode::List.label(), s.name)
            }
            Screen::Delete(skills) => {
                footer = "↑↓ Scroll  |  Enter Confirm removal  |  Esc Back  |  Q Cancel";
                subtitle = "Review the installation paths below.".into();
                format!("Remove {}?", count(skills.len(), "installation"))
            }
            Screen::UpdateAll => {
                footer = "Esc Cancel";
                subtitle = "Updates will start when the remaining checks finish.".into();
                "Update All".into()
            }
            Screen::Wait(_, work) => {
                footer = "Esc Cancel";
                match work {
                    Wait::Task(title) => (*title).into(),
                    Wait::RemoteSkills { started, counts } => {
                        subtitle = remote_read_bar(started.elapsed(), *counts);
                        "Reading remote skills…".into()
                    }
                }
            }
            Screen::Report(title, _) => {
                footer = "↑↓ Scroll  |  Esc Back";
                title.clone()
            }
        };
        let rows = self.rows();
        let index = frame.index.min(rows.len().saturating_sub(1));
        let selection = match frame.screen {
            Screen::Skills(mode, _) if mode != Mode::List => Some(self.skills_for(mode).fold(
                (0, 0),
                |(selected, total), (_, s)| {
                    (
                        selected + usize::from(self.chosen.contains(&s.entry)),
                        total + 1,
                    )
                },
            )),
            _ => None,
        };
        let mut check_note = String::new();
        if matches!(
            frame.screen,
            Screen::Groups(Mode::Update) | Screen::Skills(Mode::Update, _) | Screen::UpdateAll
        ) {
            let pending = self.pending_checks();
            if pending > 0 {
                check_note = format!("Checking {} for updates…", count(pending, "skill"));
            }
            let mut failed = self.checks.values().filter_map(|check| match check {
                Check::Failed(e) => Some(e),
                _ => None,
            });
            if let Some(e) = failed.next() {
                if !check_note.is_empty() {
                    check_note.push_str(" · ");
                }
                check_note.push_str(&format!(
                    "{} failed ({e})",
                    count(failed.count() + 1, "check")
                ));
            }
        }
        let queue = self.search.as_ref().unwrap();
        let checking_history = queue.histories.values().any(|active| *active);
        let origin_overview = matches!(
            frame.screen,
            Screen::Home | Screen::Groups(Mode::List) | Screen::Skills(Mode::List, _)
        );
        let issue_summary = if origin_overview {
            self.issue_summary()
        } else {
            None
        };
        let mut showing_lookup = false;
        let note = if self.co {
            "Press O to change the origin".into()
        } else if !self.note.is_empty() {
            self.note.clone()
        } else if !check_note.is_empty() {
            check_note
        } else if matches!(frame.screen, Screen::OriginIssues)
            && let Some(Row {
                action: Action::Skill(s),
                ..
            }) = rows.get(index)
            && let Some(attempt) = self.store.attempt(s)
        {
            match attempt {
                SearchAttempt::Miss(_) => {
                    "No matching manifest at the checked repository paths".into()
                }
                SearchAttempt::Incomplete { failure, .. } => failure.reason.clone(),
            }
        } else if let Screen::Details(s) = &frame.screen {
            if let Some(job) = self.pending.get(&s.real) {
                showing_lookup = true;
                if job.deadline.get().is_some() {
                    job.status.stage().map_or_else(
                        || "Searching GitHub for this skill’s origin…".into(),
                        |stage| format!("Checking · {}", stage.label()),
                    )
                } else {
                    "Queued for GitHub origin search…".into()
                }
            } else if checking_history && matches!(self.store.state.source(s), Source::Unknown) {
                showing_lookup = true;
                "Checking collection history…".into()
            } else {
                String::new()
            }
        } else if let Some(e) = self.groups.iter().find_map(|g| g.warning.as_ref()) {
            format!("Could not finish reading a directory · {e}")
        } else if !self.pending.is_empty() {
            showing_lookup = true;
            let queued = self
                .pending
                .values()
                .filter(|job| job.deadline.get().is_none())
                .count();
            let active = self.pending.len() - queued;
            let mut note = if active > 0 {
                format!("Searching GitHub for {}…", count(active, "origin"))
            } else {
                String::new()
            };
            if queued > 0 {
                if active > 0 {
                    note.push_str(" · ");
                }
                note.push_str(&format!("{} queued", count(queued, "origin")));
            }
            note
        } else if checking_history {
            showing_lookup = true;
            "Checking collection history…".into()
        } else {
            let mut note = String::new();
            if origin_overview && !queue.outcomes.is_empty() {
                let result = queue.progress(0);
                note = format!(
                    "{}/{} origins confirmed this run",
                    result.found, result.checked
                );
            }
            if issue_summary.is_some() {
                if !note.is_empty() {
                    note.push_str(" · ");
                }
                note.push_str("R Retry");
            } else if !origin_overview && !matches!(frame.screen, Screen::OriginIssues) {
                let untracked = self.origin_issues().count();
                if untracked > 0 {
                    note = format!(
                        "{} without a tracked origin · R Retry",
                        count(untracked, "skill")
                    );
                }
            }
            note
        };
        let show_counts =
            showing_lookup || origin_overview || matches!(frame.screen, Screen::Details(_));
        let origins = (show_counts && (!self.pending.is_empty() || checking_history))
            .then(|| queue.progress(self.pending.len()));
        Page {
            home: matches!(frame.screen, Screen::Home),
            selection,
            empty_message: if rows.is_empty() {
                match frame.screen {
                    Screen::Skills(_, _) if frame.searching => Some("No matching skills"),
                    Screen::Skills(Mode::Update, _) if self.pending_checks() > 0 => None,
                    Screen::Skills(Mode::Update, _) => Some("No confirmed updates"),
                    Screen::Skills(Mode::Consolidate, _) => Some("No skills to consolidate"),
                    Screen::Skills(Mode::Remove, _) => Some("No installations to remove"),
                    Screen::Skills(Mode::List, _) => Some("No skills to display"),
                    Screen::OriginIssues => Some("No completed lookups with issues"),
                    _ => None,
                }
            } else {
                None
            },
            numbered: matches!(
                frame.screen,
                Screen::Home
                    | Screen::Groups(_)
                    | Screen::Install
                    | Screen::Targets(_)
                    | Screen::Choose(..)
            ),
            wrap: matches!(
                frame.screen,
                Screen::Details(_) | Screen::Delete(_) | Screen::Report(..) | Screen::OriginIssues
            ),
            title,
            subtitle,
            footer,
            rows,
            index,
            note,
            origins,
            issue_summary,
        }
    }

    fn activate(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Menu(i) => {
                self.chosen.clear();
                self.refresh()?;
                match i {
                    0 => self.push(Screen::Groups(Mode::List)),
                    1 => self.push(Screen::Install),
                    2 => {
                        self.start_checks();
                        self.push(Screen::Skills(Mode::Update, None));
                    }
                    3 => self.push(Screen::Skills(Mode::Consolidate, None)),
                    4 => self.push(Screen::Skills(Mode::Remove, None)),
                    _ => (),
                }
            }
            Action::Group(m, r) => self.push(Screen::Skills(m, Some(r))),
            Action::Skill(s) => self.push(Screen::Details(s)),
            Action::Local => self.push(Screen::Input(Field::Local)),
            Action::Link => self.push(Screen::Input(Field::Link)),
            Action::Target(link, root) => self.resolve(link, Intent::Install(root)),
            Action::Choice(intent, c) => self.choose(intent, c)?,
            Action::None => (),
        }
        Ok(())
    }
    fn submit(&mut self, field: Field) -> Result<()> {
        let value = self.frame().text.trim().to_owned();
        ensure!(!value.is_empty(), "Enter a path or URL");
        match field {
            Field::Local => {
                #[cfg(windows)]
                let value = value
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .unwrap_or(&value);
                let input = Path::new(&value);
                let path = if let Ok(rest) = input.strip_prefix("~") {
                    self.store.home.join(rest)
                } else {
                    std::env::current_dir()?.join(input)
                };
                let dest = self.store.import(&path, &self.groups)?;
                self.pop();
                self.refresh()?;
                self.note = format!("Imported {}", self.short(&dest));
            }
            Field::Link => {
                crate::origin::parse_link(&value)?;
                if self.store.home.join(".claude").is_dir() {
                    self.push(Screen::Targets(value));
                } else {
                    self.resolve(
                        value,
                        Intent::Install(self.store.home.join(".agents/skills")),
                    );
                }
            }
            Field::Origin(s) if value.eq_ignore_ascii_case("local") => {
                self.store.set_local(&s, true)?;
                self.pop();
                self.refresh()?;
                self.note = format!("Marked {} as local", s.name);
            }
            Field::Origin(s) => {
                crate::origin::parse_link(&value)?;
                self.resolve(value, Intent::Bind(s));
            }
        }
        Ok(())
    }
    pub fn paste(&mut self, text: &str) {
        let f = self.frame_mut();
        if matches!(f.screen, Screen::Input(_)) || f.editing {
            f.text.extend(text.chars().filter(|c| !c.is_control()));
        }
    }

    fn apply_selection(&mut self, mode: Mode) -> Result<()> {
        if mode == Mode::Update {
            return self.apply_updates(false);
        }
        let selected: Vec<_> = self
            .skills_for(mode)
            .filter(|(_, s)| self.chosen.contains(&s.entry))
            .map(|(_, s)| s.clone())
            .collect();
        ensure!(
            !selected.is_empty(),
            "Press Space to select at least one installation"
        );
        if mode == Mode::Remove {
            self.push(Screen::Delete(selected));
        } else {
            let errors = self.store.organize(&self.groups, &self.chosen);
            let mut lines = vec![format!(
                "Consolidated {} of {} installations",
                selected.len() - errors.len(),
                selected.len()
            )];
            lines.extend(errors);
            self.chosen.clear();
            self.refresh()?;
            self.push(Screen::Report("Consolidation results".into(), lines));
        }
        Ok(())
    }

    pub fn key(&mut self, key: KeyEvent) -> Result<()> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return Ok(());
        }
        if key.code == KeyCode::Esc {
            self.note.clear();
            if self.frame().searching
                && matches!(self.frame().screen, Screen::Skills(m, _) if m != Mode::List)
            {
                let frame = self.frame_mut();
                frame.searching = false;
                frame.editing = false;
                frame.text.clear();
                frame.index = 0;
            } else {
                self.pop();
            }
            return Ok(());
        }
        let screen = self.frame().screen.clone();
        let typing = matches!(screen, Screen::Input(_)) || self.frame().editing;
        if typing {
            match key.code {
                KeyCode::Enter => {
                    if let Screen::Input(field) = screen {
                        self.note.clear();
                        self.submit(field)?;
                    } else {
                        self.frame_mut().editing = false;
                    }
                }
                KeyCode::Backspace => {
                    let f = self.frame_mut();
                    f.text.pop();
                    f.index = 0;
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    let f = self.frame_mut();
                    f.text.push(c);
                    f.index = 0;
                }
                KeyCode::Up | KeyCode::Down if self.frame().editing => {
                    self.move_selection(key.code == KeyCode::Down)
                }
                _ => (),
            }
            return Ok(());
        }
        let co = self.co;
        self.co = false;
        self.note.clear();
        match key.code {
            KeyCode::Up | KeyCode::Down => self.move_selection(key.code == KeyCode::Down),
            KeyCode::Char('q' | 'Q') if matches!(screen, Screen::Home) => self.quit = true,
            KeyCode::Char('f' | 'F')
                if matches!(
                    screen,
                    Screen::Home | Screen::Groups(Mode::List) | Screen::Skills(Mode::List, _)
                ) && self.origin_issues().next().is_some() =>
            {
                self.push(Screen::OriginIssues)
            }
            KeyCode::Char('q' | 'Q')
                if matches!(screen, Screen::Delete(_))
                    || matches!(screen, Screen::Skills(m, _) | Screen::Groups(m) if m != Mode::List) =>
            {
                self.chosen.clear();
                self.stack.truncate(1);
            }
            KeyCode::Tab => match screen {
                Screen::Skills(m, None) if m != Mode::List => self.push(Screen::Groups(m)),
                Screen::Skills(m, Some(_)) | Screen::Groups(m) if m != Mode::List => self.pop(),
                _ => (),
            },
            KeyCode::Char('a' | 'A')
                if matches!(
                    screen,
                    Screen::Skills(Mode::Update, _) | Screen::Groups(Mode::Update)
                ) =>
            {
                self.apply_updates(true)?;
            }
            KeyCode::Char(c @ '1'..='9') if self.page().numbered => {
                let index = c.to_digit(10).unwrap() as usize - 1;
                if index < self.rows().len() {
                    self.frame_mut().index = index;
                }
            }
            KeyCode::Char('l' | 'L') => {
                if let Screen::Details(skill) = screen {
                    let local = match self.store.state.source(&skill) {
                        Source::Unknown => true,
                        Source::Local => false,
                        _ => return Ok(()),
                    };
                    self.store.set_local(&skill, local)?;
                    self.refresh()?;
                }
            }
            KeyCode::Char('r' | 'R') => {
                self.refresh_origins(true)?;
                if matches!(
                    screen,
                    Screen::Groups(Mode::Update) | Screen::Skills(Mode::Update, _)
                ) {
                    self.start_checks();
                }
            }
            KeyCode::Char('/') if matches!(screen, Screen::Skills(m, _) if m != Mode::List) => {
                let frame = self.frame_mut();
                frame.searching = true;
                frame.editing = true;
                frame.index = 0;
            }
            KeyCode::Char('/')
                if matches!(
                    screen,
                    Screen::Groups(Mode::List) | Screen::Skills(Mode::List, _)
                ) =>
            {
                let root = if let Screen::Skills(_, r) = screen {
                    r
                } else {
                    None
                };
                if !self.frame().searching {
                    self.push(Screen::Skills(Mode::List, root));
                }
                let f = self.frame_mut();
                f.searching = true;
                f.editing = true;
            }
            KeyCode::Char('c' | 'C')
                if matches!(screen, Screen::Skills(Mode::List, _) | Screen::Details(_)) =>
            {
                self.co = true
            }
            KeyCode::Char('o' | 'O') if co => {
                let skill = if let Screen::Details(s) = screen {
                    Some(s)
                } else {
                    self.selected_skill()
                };
                if let Some(s) = skill {
                    self.push(Screen::Input(Field::Origin(s)));
                }
            }
            KeyCode::Char(' ') if matches!(screen, Screen::Skills(m, _) if m != Mode::List) => {
                if let Some(s) = self.selected_skill()
                    && !self.chosen.remove(&s.entry)
                {
                    self.chosen.insert(s.entry);
                }
            }
            KeyCode::Enter => match screen {
                Screen::Skills(m, _) if m != Mode::List => self.apply_selection(m)?,
                Screen::Delete(skills) => {
                    self.store.uninstall_many(&skills)?;
                    self.pop();
                    self.chosen.clear();
                    self.refresh()?;
                    self.note = format!("Removed {}", count(skills.len(), "installation"));
                }
                _ => {
                    let idx = self.page().index;
                    if let Some(row) = self.rows().into_iter().nth(idx) {
                        self.activate(row.action)?;
                    }
                }
            },
            _ => (),
        }
        Ok(())
    }
    fn selected_skill(&self) -> Option<Skill> {
        let row = self.rows().into_iter().nth(self.page().index)?;
        if let Action::Skill(s) = row.action {
            Some(s)
        } else {
            None
        }
    }
    fn move_selection(&mut self, down: bool) {
        let max = self.rows().len().saturating_sub(1);
        let f = self.frame_mut();
        f.index = if down {
            f.index.saturating_add(1).min(max)
        } else {
            f.index.min(max).saturating_sub(1)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::tests::fixture;
    use std::{
        fs,
        time::{Duration, Instant},
    };
    use tempfile::tempdir;

    fn key(app: &mut App, code: KeyCode) -> Result<()> {
        app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    fn char_key(app: &mut App, c: char) -> Result<()> {
        key(app, KeyCode::Char(c))
    }
    fn choose_row(app: &mut App, n: char) -> Result<()> {
        char_key(app, n)?;
        key(app, KeyCode::Enter)
    }
    fn local_skill(home: &Path, relative: &str) -> Result<PathBuf> {
        let path = home.join(relative);
        fs::create_dir_all(&path)?;
        fs::write(path.join("SKILL.md"), "local version")?;
        Ok(path)
    }

    #[cfg(windows)]
    #[test]
    fn imports_a_quoted_native_path_from_the_menu() -> Result<()> {
        let temp = tempdir()?;
        let path = local_skill(temp.path(), "drafts/会议 notes")?;
        let mut app = App::open(temp.path(), Forge { get: fixture })?;
        choose_row(&mut app, '2')?;
        choose_row(&mut app, '1')?;
        app.paste(r#""~\drafts\会议 notes""#);
        key(&mut app, KeyCode::Enter)?;
        assert!(!path.exists());
        assert!(
            app.store
                .home
                .join(".agents/skills/会议 notes/SKILL.md")
                .is_file()
        );
        Ok(())
    }
    fn until(app: &mut App, condition: impl Fn(&App) -> bool) {
        let until = Instant::now() + Duration::from_secs(4);
        loop {
            app.drain();
            if condition(app) {
                return;
            }
            assert!(
                Instant::now() < until,
                "{} · {}",
                app.page().title,
                app.page().note
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn remote_read_progress_belongs_to_the_active_request() -> Result<()> {
        let home = tempdir()?;
        let mut app = App::open(home.path(), Forge { get: fixture })?;
        let reading = Wait::RemoteSkills {
            started: Instant::now(),
            counts: None,
        };
        let cancelled = app.wait(reading);
        key(&mut app, KeyCode::Esc)?;
        let current = app.wait(reading);
        app.receive(Message::ReadProgress(cancelled, Some((2, 2))))?;
        assert!(app.animating());
        app.receive(Message::ReadProgress(current, Some((1, 3))))?;
        assert_eq!(app.page().subtitle, "[####--------] 1/3");
        assert!(!app.animating());
        key(&mut app, KeyCode::Esc)?;
        assert_eq!(app.page().subtitle, crate::TAGLINE);
        Ok(())
    }

    #[test]
    fn keyboard_install_search_change_origin_and_uninstall() -> Result<()> {
        let tmp = tempdir()?;
        let mut app = App::open(tmp.path(), Forge { get: fixture })?;
        assert_eq!(
            app.page()
                .rows
                .iter()
                .map(|r| (r.left.as_str(), r.right.as_str()))
                .collect::<Vec<_>>(),
            [
                ("List", "Find installed skills by agent"),
                ("Install", "Import a local skill or install from a URL"),
                ("Update", "Update selected skills or update all"),
                ("Consolidate", "Move or copy skills to ~/.agents/skills/"),
                ("Remove", "Remove selected skill installations"),
            ]
        );
        choose_row(&mut app, '2')?;
        choose_row(&mut app, '2')?;
        app.paste("https://github.com/demo/pack");
        key(&mut app, KeyCode::Enter)?;
        until(&mut app, |a| matches!(a.frame().screen, Screen::Choose(..)));
        let idx = app
            .page()
            .rows
            .iter()
            .position(|r| r.left == "review")
            .unwrap();
        for _ in 0..idx {
            key(&mut app, KeyCode::Down)?;
        }
        key(&mut app, KeyCode::Enter)?;
        let installed = app.store.home.join(".agents/skills/folder");
        until(&mut app, |_| installed.is_dir());
        key(&mut app, KeyCode::Esc)?;
        choose_row(&mut app, '1')?;
        char_key(&mut app, '/')?;
        app.paste("ViE");
        key(&mut app, KeyCode::Enter)?;
        assert_eq!(app.page().rows.len(), 1);
        char_key(&mut app, 'C')?;
        char_key(&mut app, 'O')?;
        app.paste("https://gitee.com/demo/pack/tree/main/skills/folder");
        key(&mut app, KeyCode::Enter)?;
        until(&mut app, |a| {
            a.store.state.records[&installed]
                .origin
                .repo
                .starts_with("https://gitee.com/")
        });
        for _ in 0..2 {
            key(&mut app, KeyCode::Esc)?;
        }
        choose_row(&mut app, '5')?;
        char_key(&mut app, ' ')?;
        key(&mut app, KeyCode::Enter)?;
        assert_eq!(app.page().title, "Remove 1 installation?");
        key(&mut app, KeyCode::Esc)?;
        assert!(installed.is_dir());
        key(&mut app, KeyCode::Enter)?;
        key(&mut app, KeyCode::Enter)?;
        assert!(!installed.exists());
        Ok(())
    }

    #[test]
    fn discovery_uses_only_github_and_retries_a_previous_policy_miss() -> Result<()> {
        use serde_json::json;
        let api = Forge {
            get: |url, _| {
                assert_eq!(url.host_str(), Some("api.github.com"));
                match url.path() {
                    "/search/code" => Ok(json!({"items":[]})),
                    "/search/repositories"
                        if url
                            .query_pairs()
                            .any(|(k, v)| k == "q" && v == "\"example\" in:description,readme") =>
                    {
                        Ok(json!({"items":[{"full_name":"example/pack","default_branch":"main"}]}))
                    }
                    "/search/repositories" | "/search/commits" => Ok(json!({"items":[]})),
                    "/repos/example/pack/git/trees/main" => Ok(
                        json!({"tree":[{"type":"blob","mode":"100644","path":"skills/example/SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}),
                    ),
                    path if path.contains("/git/trees/") => Ok(json!({"tree":[]})),
                    _ => Ok(json!({"default_branch":"main"})),
                }
            },
        };
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let local = local_skill(&home, ".agents/skills/example")?;
        fs::write(local.join("SKILL.md"), "hello\n")?;
        let dir = home.join(".local/state/squirrel");
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("origins.json"),
            json!({"searched":{local.to_str().unwrap():{"key":"github-v4\0ce013625030ba8dba906f756967f9e9ca394464a\0example\0example","reason":"Search timed out after 30 seconds"}}}).to_string(),
        )?;
        let mut app = App::open(&home, api)?;
        until(&mut app, |a| a.store.state.records.contains_key(&local));
        assert_eq!(
            app.store.state.records[&local].origin.to_string(),
            "https://github.com/example/pack/tree/main/skills/example"
        );
        assert!(app.store.state.searched.is_empty());
        Ok(())
    }

    #[test]
    fn manifest_links_and_a_tracked_sibling_work_when_global_search_fails() -> Result<()> {
        use serde_json::json;
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let sibling = local_skill(&home, ".agents/skills/already-installed")?;
        let shared = local_skill(&home, ".agents/skills/forecast")?;
        let single = local_skill(&home, ".agents/skills/skyline")?;
        fs::write(shared.join("SKILL.md"), "hello\n")?;
        fs::write(
            single.join("SKILL.md"),
            "---\nname: skyline\nmetadata:\n  repository: https://github.com/cloud-lab/handbook.git\n---\nSee [notes](https://github.com/cloud-lab/handbook/issues/7).\n",
        )?;
        assert_eq!(
            Skill::read(&single)?.github_repos,
            ["https://github.com/cloud-lab/handbook"]
        );
        let mut store = Store::open(&home)?;
        store.bind(
            &Skill::read(&sibling)?,
            Origin {
                repo: "https://github.com/atlas-lab/almanac".into(),
                branch: "stable".into(),
                path: "region/west".into(),
            },
        )?;
        drop(store);
        let api = Forge {
            get: |url, _| {
                let (path, sha) = match url.path() {
                    "/repos/cloud-lab/handbook" => return Ok(json!({"default_branch":"trunk"})),
                    "/repos/atlas-lab/almanac" => return Ok(json!({"stargazers_count":2})),
                    "/repos/cloud-lab/handbook/git/trees/trunk" => {
                        ("SKILL.md", "b9d65694354f595a09f09bcc10a5d6a28918e04e")
                    }
                    "/repos/atlas-lab/almanac/git/trees/stable" => (
                        "region/east/SKILL.md",
                        "ce013625030ba8dba906f756967f9e9ca394464a",
                    ),
                    p if p.starts_with("/search/") => {
                        anyhow::bail!("GitHub search returned error: 403")
                    }
                    _ => panic!("Unexpected request {url}"),
                };
                Ok(json!({"tree":[{"type":"blob","mode":"100644","path":path,"sha":sha}]}))
            },
        };
        let mut app = App::open(&home, api)?;
        until(&mut app, |a| a.pending.is_empty());
        assert_eq!(
            app.store.state.records[&single].origin.to_string(),
            "https://github.com/cloud-lab/handbook/tree/trunk"
        );
        assert_eq!(
            app.store.state.records[&shared].origin.to_string(),
            "https://github.com/atlas-lab/almanac/tree/stable/region/east"
        );
        Ok(())
    }

    #[test]
    fn recheck_prefers_the_most_starred_verified_collection_and_preserves_pinned_copies()
    -> Result<()> {
        use serde_json::json;
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let member = local_skill(&home, ".agents/skills/folder")?;
        let automatic = local_skill(&home, ".claude/skills/automatic")?;
        let pinned = local_skill(&home, ".codex/skills/pinned")?;
        for path in [&member, &automatic, &pinned] {
            fs::write(path.join("SKILL.md"), "---\nname: declared\n---\nProof.\n")?;
        }
        let copy = Origin {
            repo: "https://github.com/archive/copy".into(),
            branch: "main".into(),
            path: "mirror/item".into(),
        };
        let mut store = Store::open(&home)?;
        store.bind(&Skill::read(&member)?, copy.clone())?;
        store.bind(&Skill::read(&pinned)?, copy.clone())?;
        store.finish_lookup(&Skill::read(&automatic)?, Ok(Some(copy.clone())))?;
        drop(store);
        {
            let mut app = App::open(&home, Forge { get: fixture })?;
            let before = app.store.state.records[&member].clone();
            app.push(Screen::Details(Skill::read(&member)?));
            char_key(&mut app, 'R')?;
            until(&mut app, |a| a.pending.is_empty());
            assert_eq!(app.store.state.records[&member], before);
            assert!(!app.store.state.searched.contains_key(&member));
        }
        let api = Forge {
            get: |url, _| {
                let path = url.path();
                let query = url
                    .query_pairs()
                    .find(|(k, _)| k == "q")
                    .map(|(_, v)| v.into_owned());
                if path == "/search/repositories" {
                    assert!(url.query_pairs().any(|(k, v)| k == "sort" && v == "stars"));
                }
                match (path, query.as_deref()) {
                    ("/search/repositories", Some("\"declared\" topic:agent-skills in:readme")) => {
                        Ok(json!({"items":[
                            {"full_name":"archive/copy", "default_branch":"main", "stargazers_count":0},
                            {"full_name":"popular/catalog", "default_branch":"main", "stargazers_count":9000}
                        ]}))
                    }
                    ("/search/commits", Some("\"folder\" skill")) => Ok(json!({"items":[
                        {"repository":{"full_name":"upstream/collection","default_branch":"release"}}
                    ]})),
                    (p, _) if p.starts_with("/search/") => Ok(json!({"items":[]})),
                    ("/repos/archive/copy", _) => Ok(json!({"stargazers_count":0})),
                    ("/repos/upstream/collection", _) => Ok(json!({"stargazers_count":1200})),
                    ("/repos/popular/catalog/git/trees/main", _) => Ok(json!({"tree":[
                        {"type":"blob","mode":"100644","path":"a/SKILL.md","sha":"5f7377fe9812fc2f2ed38a9f5bd70c55dcdac3ad"},
                        {"type":"blob","mode":"100644","path":"b/SKILL.md","sha":"5f7377fe9812fc2f2ed38a9f5bd70c55dcdac3ad"}
                    ]})),
                    (p, _) => {
                        let dir = match p {
                            "/repos/archive/copy/git/trees/main" => "mirror/item",
                            "/repos/upstream/collection/git/trees/release" => "tools/original",
                            _ => anyhow::bail!("Unexpected fixture URL {url}"),
                        };
                        Ok(json!({"tree":[
                            {"type":"blob","mode":"100644","path":format!("{dir}/SKILL.md"),"sha":"5f7377fe9812fc2f2ed38a9f5bd70c55dcdac3ad"},
                            {"type":"blob","mode":"100644","path":"skills/other/SKILL.md","sha":"other"}
                        ]}))
                    }
                }
            },
        };
        let mut app = App::open(&home, api)?;
        assert!(app.pending.is_empty());
        app.push(Screen::Details(Skill::read(&member)?));
        assert!(app.page().footer.contains("R Recheck origin"));
        char_key(&mut app, 'R')?;
        until(&mut app, |a| a.pending.is_empty());
        drop(app);
        let saved = Store::open(&home)?.state.clone();
        for path in [&member, &automatic] {
            assert_eq!(
                saved.records[path].origin.to_string(),
                "https://github.com/upstream/collection/tree/release/tools/original"
            );
            assert!(saved.records[path].automatic);
        }
        assert_eq!(saved.records[&pinned].origin, copy);
        assert!(!saved.records[&pinned].automatic);
        Ok(())
    }

    #[test]
    fn a_slow_index_query_does_not_block_the_next_installation() -> Result<()> {
        use serde_json::json;
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let slow = local_skill(&home, ".agents/skills/a-slow")?;
        let fast = local_skill(&home, ".agents/skills/z-fast")?;
        fs::write(fast.join("SKILL.md"), "hello\n")?;
        let api = Forge {
            get: |url, stop| {
                if url
                    .query_pairs()
                    .any(|(k, v)| k == "q" && v.contains("a-slow"))
                {
                    let done = stop.expect("cancellable origin lookup");
                    while !done() {
                        thread::sleep(Duration::from_millis(5));
                    }
                    anyhow::bail!("Origin lookup stopped");
                }
                match url.path() {
                    "/search/code" | "/search/commits" => Ok(json!({"items":[]})),
                    "/search/repositories" => Ok(
                        json!({"items":[{"full_name":"tools/z-fast","default_branch":"main","stargazers_count":2}]}),
                    ),
                    "/repos/tools/z-fast/git/trees/main" => Ok(
                        json!({"tree":[{"type":"blob","mode":"100644","path":"SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}),
                    ),
                    _ => panic!("Unexpected request {url}"),
                }
            },
        };
        let mut app = App::open(&home, api)?;
        until(&mut app, |a| a.store.state.records.contains_key(&fast));
        assert!(app.pending.contains_key(&slow));
        Ok(())
    }

    #[test]
    fn queued_installation_gets_its_full_deadline_when_a_worker_starts() -> Result<()> {
        use serde_json::json;
        static RELEASE: AtomicBool = AtomicBool::new(false);
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let last = local_skill(&home, ".agents/skills/z-last")?;
        fs::write(last.join("SKILL.md"), "hello\n")?;
        let api = Forge {
            get: |url, stop| {
                if let Some((_, query)) = url.query_pairs().find(|(k, _)| k == "q") {
                    if query.contains("-busy") {
                        let stopped = stop.unwrap();
                        while !RELEASE.load(Ordering::Relaxed) && !stopped() {
                            thread::sleep(Duration::from_millis(2));
                        }
                    }
                    return Ok(if query == "\"z-last\" in:name" {
                        json!({"items":[{"full_name":"example/z-last","default_branch":"main","stargazers_count":2}]})
                    } else {
                        json!({"items":[]})
                    });
                }
                assert_eq!(url.path(), "/repos/example/z-last/git/trees/main");
                Ok(
                    json!({"tree":[{"type":"blob","mode":"100644","path":"SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}),
                )
            },
        };
        let search = Search::new(api);
        let workers = origin_worker_count(&search);
        let mut busy = Vec::new();
        for i in 0..workers {
            busy.push(local_skill(&home, &format!(".agents/skills/{i}-busy"))?);
        }
        let mut app = App::with_search(&home, api, search)?;
        until(&mut app, |app| {
            busy.iter()
                .all(|path| app.pending[path].deadline.get().is_some())
        });
        let queued = app.pending[&last].clone();
        assert!(queued.deadline.get().is_none());
        assert!(app.page().note.contains("1 origin queued"));
        let progress = app.page().origins.unwrap();
        assert_eq!(
            (progress.checked, progress.total, progress.found),
            (0, workers + 1, 0)
        );
        app.push(Screen::Details(queued.skill.clone()));
        assert!(app.page().note.starts_with("Queued"));
        app.pop();
        let released = Instant::now();
        RELEASE.store(true, Ordering::Relaxed);
        until(&mut app, |app| app.pending.is_empty());
        assert!(app.store.state.records.contains_key(&last));
        assert!(app.page().origins.is_none());
        let progress = app.search.as_ref().unwrap().progress(0);
        assert_eq!(
            (progress.checked, progress.total, progress.found),
            (workers + 1, workers + 1, 1)
        );
        assert!(*queued.deadline.get().unwrap() >= released + ORIGIN_TIMEOUT);
        Ok(())
    }

    #[test]
    fn confirmed_collection_claims_queued_active_and_cached_members_across_agents() -> Result<()> {
        use serde_json::json;
        use std::sync::atomic::AtomicUsize;
        static TREES: AtomicUsize = AtomicUsize::new(0);
        static EXPECTED_ACTIVE: AtomicUsize = AtomicUsize::new(0);
        static ACTIVE_REQUESTS: AtomicUsize = AtomicUsize::new(0);
        static STOPPED: AtomicUsize = AtomicUsize::new(0);
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let put = |path: &str, text: &str| -> Result<PathBuf> {
            let path = local_skill(&home, path)?;
            fs::write(path.join("SKILL.md"), text)?;
            Ok(path)
        };
        let seed = put(".agents/skills/z-seed", "collection")?;
        let queued = put(".agents/skills/zz-queued", "world\n")?;
        let unresolved = put(".agents/skills/zzz-unresolved", "ambiguous")?;
        let cached = put(".codex/skills/renamed", "hello\n")?;
        let copy = put(".claude/skills/another-name", "hello\n")?;
        let edited = put(".agents/skills/edited", "hello\n")?;
        let ambiguous = put(".agents/skills/ambiguous", "ambiguous")?;
        let mine = put(".agents/skills/mine", "hello\n")?;
        let tracked = put(".claude/skills/manual", "hello\n")?;
        let system = put(".codex/skills/.system/system-helper", "hello\n")?;
        let mut store = Store::open(&home)?;
        for p in [&cached, &edited, &ambiguous] {
            store.finish_lookup(&Skill::read(p)?, Ok(None))?;
        }
        store.finish_lookup(&Skill::read(&copy)?, Err("Earlier timeout".into()))?;
        store.set_local(&Skill::read(&mine)?, true)?;
        let manual = Origin {
            repo: "https://gitee.com/example/manual".into(),
            branch: "main".into(),
            path: String::new(),
        };
        store.bind(&Skill::read(&tracked)?, manual.clone())?;
        drop(store);

        let api = Forge {
            get: |url, stop| {
                let q = url
                    .query_pairs()
                    .find(|(k, _)| k == "q")
                    .map(|(_, v)| v.into_owned());
                if let Some(q) = q {
                    if q.contains("-pending\"") {
                        ACTIVE_REQUESTS.fetch_add(1, Ordering::Relaxed);
                        let done = stop.unwrap();
                        while !done() {
                            thread::sleep(Duration::from_millis(5));
                        }
                        STOPPED.fetch_add(1, Ordering::Relaxed);
                        anyhow::bail!("Cancelled in-flight name search");
                    }
                    if q.contains("\"zzz-unresolved\"") {
                        return Ok(json!({"items":[]}));
                    }
                    assert!(q.contains("\"z-seed\""), "Unexpected public search {q}");
                    let done = stop.unwrap();
                    while ACTIVE_REQUESTS.load(Ordering::Relaxed)
                        < EXPECTED_ACTIVE.load(Ordering::Relaxed)
                        && !done()
                    {
                        thread::sleep(Duration::from_millis(2));
                    }
                    return Ok(if url.path() != "/search/repositories" {
                        json!({"items":[]})
                    } else {
                        json!({"items":[{"full_name":"other/z-seed","default_branch":"stable","stargazers_count":4}]})
                    });
                }
                assert_eq!(url.path(), "/repos/other/z-seed/git/trees/stable");
                TREES.fetch_add(1, Ordering::Relaxed);
                Ok(json!({"tree":[
                    {"type":"blob","mode":"100644","path":"departments/seed/SKILL.md","sha":"275a12ecb550f4b176ef404bb6f338151308269f"},
                    {"type":"blob","mode":"100644","path":"tools/east/SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"},
                    {"type":"blob","mode":"100644","path":"nested/west/SKILL.md","sha":"cc628ccd10742baea8241c5924df992b5c019f71"},
                    {"type":"blob","mode":"100644","path":"one/SKILL.md","sha":"bb35bab6d558f05e25b573b556c468f7534732f6"},
                    {"type":"blob","mode":"100644","path":"two/SKILL.md","sha":"bb35bab6d558f05e25b573b556c468f7534732f6"}
                ]}))
            },
        };
        let search = Search::new(api);
        let active_count = origin_worker_count(&search) - 1;
        EXPECTED_ACTIVE.store(active_count, Ordering::Relaxed);
        let mut active = Vec::new();
        for i in 0..active_count {
            active.push(put(&format!(".agents/skills/{i}-pending"), "hello\n")?);
        }
        let mut app = App::with_search(&home, api, search)?;
        let in_flight: Vec<_> = active
            .iter()
            .map(|path| app.pending[path].clone())
            .collect();
        let waiting = app.pending[&queued].clone();
        fs::write(edited.join("SKILL.md"), "edited after inventory")?;
        until(&mut app, |a| {
            a.pending.is_empty() && STOPPED.load(Ordering::Relaxed) == active_count
        });
        assert!(in_flight.iter().all(|job| job.done()));
        assert!(waiting.deadline.get().is_none());
        assert_eq!(ACTIVE_REQUESTS.load(Ordering::Relaxed), active_count);
        assert_eq!(app.store.state.records[&queued].origin.path, "nested/west");
        assert!(matches!(
            app.store.attempt(&Skill::read(&unresolved)?),
            Some(SearchAttempt::Miss(_))
        ));
        for job in in_flight {
            app.receive(Message::Found(job, Err("Late public result".into())))?;
        }
        let progress = app.search.as_ref().unwrap().progress(0);
        let matched = active.len() + 4;
        assert_eq!(
            (progress.checked, progress.total, progress.found),
            (matched + 1, matched + 1, matched)
        );
        assert_eq!(
            app.store.state.records[&seed].origin.path,
            "departments/seed"
        );
        assert!(app.search.as_ref().unwrap().histories.is_empty());
        assert_eq!(TREES.load(Ordering::Relaxed), 1);
        drop(app);
        let store = Store::open(&home)?;
        for p in active.iter().chain([&cached, &copy]) {
            assert_eq!(
                store.state.records[p].origin.to_string(),
                "https://github.com/other/z-seed/tree/stable/tools/east"
            );
            assert!(!store.state.searched.contains_key(p));
        }
        for p in [&edited, &ambiguous, &mine, &system] {
            assert!(!store.state.records.contains_key(p));
        }
        assert_eq!(store.state.records[&tracked].origin, manual);
        assert!(matches!(
            store.state.source(&Skill::read(&mine)?),
            Source::Local
        ));
        Ok(())
    }

    #[test]
    fn rechecking_the_same_collection_matches_active_cached_and_new_historical_members()
    -> Result<()> {
        use crate::remote::tests::search_with_fixture_history;
        use serde_json::json;
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let seed = local_skill(&home, ".agents/skills/almanac")?;
        let old = local_skill(&home, ".claude/skills/renamed-member")?;
        let active = local_skill(&home, ".agents/skills/in-flight")?;
        let ambiguous = local_skill(&home, ".agents/skills/duplicate")?;
        fs::write(seed.join("SKILL.md"), "collection")?;
        fs::write(old.join("SKILL.md"), "before move")?;
        fs::write(active.join("SKILL.md"), "before move")?;
        fs::write(ambiguous.join("SKILL.md"), "ambiguous")?;
        let mut store = Store::open(&home)?;
        store.bind(
            &Skill::read(&seed)?,
            Origin {
                repo: "https://github.com/atlas/almanac".into(),
                branch: "main".into(),
                path: String::new(),
            },
        )?;
        for path in [&old, &ambiguous] {
            store.finish_lookup(&Skill::read(path)?, Ok(None))?;
        }
        drop(store);
        let api = Forge {
            get: |url, stop| {
                if let Some((_, q)) = url.query_pairs().find(|(k, _)| k == "q") {
                    if q.contains("\"in-flight\"") {
                        let done = stop.unwrap();
                        while !done() {
                            thread::sleep(Duration::from_millis(5));
                        }
                        anyhow::bail!("Cancelled after the shared history check");
                    }
                    assert!(q.contains("\"almanac\""));
                    return Ok(if url.path() != "/search/repositories" {
                        json!({"items":[]})
                    } else {
                        json!({"items":[{"full_name":"atlas/almanac","default_branch":"main","stargazers_count":2}]})
                    });
                }
                if url.path() == "/repos/atlas/almanac" {
                    return Ok(json!({"stargazers_count":2}));
                }
                assert_eq!(url.path(), "/repos/atlas/almanac/git/trees/main");
                Ok(json!({"tree":[
                    {"type":"blob","mode":"100644","path":"SKILL.md","sha":"275a12ecb550f4b176ef404bb6f338151308269f"},
                    {"type":"blob","mode":"100644","path":"skills/folder/SKILL.md","sha":"f6625a75c103e451bb2f9f612a2ef87981295f04"}
                ]}))
            },
        };
        let mut app = App::with_search(&home, api, search_with_fixture_history(api))?;
        app.push(Screen::Details(Skill::read(&seed)?));
        char_key(&mut app, 'R')?;
        until(&mut app, |a| {
            a.pending.is_empty() && a.store.state.records.contains_key(&old)
        });
        assert_eq!(app.store.state.records[&seed].origin.path, "");
        assert!(!app.store.state.records[&seed].automatic);
        assert_eq!(
            app.store.state.records[&active].origin,
            app.store.state.records[&old].origin
        );
        assert_eq!(
            app.store.state.records[&old].origin.to_string(),
            "https://github.com/atlas/almanac/tree/main/skills/folder"
        );
        assert!(!app.store.state.records.contains_key(&ambiguous));
        assert!(app.store.state.searched.contains_key(&ambiguous));
        assert_eq!(
            app.search
                .as_ref()
                .unwrap()
                .histories
                .values()
                .copied()
                .collect::<Vec<_>>(),
            [false]
        );
        let later = local_skill(&home, ".agents/skills/added-later")?;
        fs::write(later.join("SKILL.md"), "before move")?;
        app.refresh()?;
        until(&mut app, |a| a.pending.is_empty());
        assert_eq!(
            app.store.state.records[&later].origin,
            app.store.state.records[&old].origin
        );
        Ok(())
    }

    #[test]
    fn change_origin_can_stop_tracking_an_installed_skill() -> Result<()> {
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let path = local_skill(&home, ".agents/skills/folder")?;
        fs::write(
            home.join(".agents/.skill-lock.json"),
            r#"{"skills":{"folder":{"source":"demo/pack","sourceType":"github","skillPath":"skills/folder/SKILL.md"}}}"#,
        )?;
        let api = Forge { get: fixture };
        let mut app = App::open(&home, api)?;
        assert!(app.store.state.records.contains_key(&path));
        choose_row(&mut app, '1')?;
        key(&mut app, KeyCode::Enter)?;
        for submit in [false, true] {
            char_key(&mut app, 'C')?;
            char_key(&mut app, 'O')?;
            app.paste(" Local ");
            if submit {
                key(&mut app, KeyCode::Enter)?;
            } else {
                key(&mut app, KeyCode::Esc)?;
                assert!(app.store.state.records.contains_key(&path));
            }
        }
        assert_eq!(app.page().rows[0].right, "Local skill");
        assert!(!app.store.state.records.contains_key(&path));
        drop(app);

        let mut app = App::open(&home, api)?;
        let skill = Skill::read(&path)?;
        assert!(matches!(app.store.state.source(&skill), Source::Local));
        assert!(app.pending.is_empty());
        app.start_checks();
        assert!(app.checks.is_empty());
        assert_eq!(fs::read_to_string(path.join("SKILL.md"))?, "local version");
        Ok(())
    }

    #[test]
    fn local_choice_survives_edits_and_controls_future_searches() -> Result<()> {
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let path = local_skill(&home, ".agents/skills/personal")?;
        let api = Forge { get: fixture };
        let mut app = App::open(&home, api)?;
        let searching = app.pending[&path].clone();
        choose_row(&mut app, '1')?;
        key(&mut app, KeyCode::Enter)?;
        key(&mut app, KeyCode::Enter)?;
        assert!(app.page().footer.contains("L Mark as local"));
        char_key(&mut app, 'L')?;
        assert!(app.pending.is_empty());
        let remote = Origin {
            repo: "https://github.com/demo/pack".into(),
            branch: "main".into(),
            path: "skills/folder".into(),
        };
        app.receive(Message::Found(searching, Ok(Some(remote.clone()))))?;
        assert_eq!(app.page().rows[1].left, "Local skill");
        assert!(app.page().footer.contains("L Unmark local"));
        drop(app);

        fs::write(path.join("SKILL.md"), "my revised skill")?;
        let mut app = App::open(&home, api)?;
        char_key(&mut app, 'R')?;
        assert!(app.pending.is_empty());
        choose_row(&mut app, '1')?;
        key(&mut app, KeyCode::Enter)?;
        assert_eq!(app.page().rows[0].right, "Local skill");
        key(&mut app, KeyCode::Enter)?;
        char_key(&mut app, 'L')?;
        assert!(app.pending.contains_key(&path));
        until(&mut app, |a| a.pending.is_empty());
        assert_eq!(app.page().rows[1].left, "No tracked origin");
        assert!(app.page().rows.iter().any(|r| r.left.contains("No match")));

        char_key(&mut app, 'L')?;
        char_key(&mut app, 'C')?;
        char_key(&mut app, 'O')?;
        app.paste(&remote.to_string());
        key(&mut app, KeyCode::Enter)?;
        until(&mut app, |a| a.store.state.records.contains_key(&path));
        assert_eq!(app.page().rows[1].left, remote.to_string());
        assert_eq!(
            fs::read_to_string(path.join("SKILL.md"))?,
            "my revised skill"
        );
        Ok(())
    }

    #[test]
    fn bundled_and_moved_skills_show_their_provider_without_searching() -> Result<()> {
        use serde_json::json;
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let shared = home.join(".agents/skills");
        let mut directories = serde_json::Map::new();
        for name in ["capture-skill", "import-skill"] {
            let moved = local_skill(&home, &format!(".agents/skills/{name}"))?;
            fs::write(
                moved.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: A Skillbox helper\n---\n"),
            )?;
            let original = home.join(".codex/skills").join(name);
            directories.insert(
                original.to_string_lossy().into_owned(),
                json!({"name":name,"skill_id":name,"version":"1"}),
            );
        }
        fs::create_dir(home.join(".skillbox"))?;
        fs::write(
            home.join(".skillbox/managed.json"),
            json!({"directories":directories}).to_string(),
        )?;
        let original = local_skill(&home, ".codex/skills/.system/creator")?;
        local_skill(&home, ".agents/skills/creator")?;
        let unrelated = local_skill(&home, ".claude/skills/import-skill")?;
        fs::write(
            unrelated.join("SKILL.md"),
            "---\nname: import-skill\ndescription: Import my personal notes\n---\n",
        )?;
        let mut app = App::open(&home, Forge { get: fixture })?;
        assert_eq!(app.pending.keys().collect::<Vec<_>>(), vec![&unrelated]);
        until(&mut app, |a| a.pending.is_empty());
        app.push(Screen::Skills(Mode::List, Some(shared)));
        let rows = app.page().rows;
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.right == "System skill"));
        let helpers = app.groups[0].skills.clone();
        for s in helpers {
            app.push(Screen::Details(s.clone()));
            let provider = if s.name == "creator" {
                "Codex"
            } else {
                "Skillbox"
            };
            assert!(
                app.page()
                    .rows
                    .iter()
                    .any(|r| r.left == format!("Provided by {provider}"))
            );
            char_key(&mut app, 'R')?;
            assert!(app.pending.is_empty());
            app.pop();
        }
        assert!(app.skills_for(Mode::List).any(|(_, s)| s.entry == original));
        assert!(
            !app.skills_for(Mode::Consolidate)
                .any(|(_, s)| s.entry == original)
        );
        assert!(
            !app.skills_for(Mode::Remove)
                .any(|(_, s)| s.entry == original)
        );
        let (_, other) = app
            .skills_for(Mode::List)
            .find(|(_, s)| s.entry == unrelated)
            .unwrap();
        assert_eq!(app.origin_label(other), "No tracked origin");
        Ok(())
    }

    #[test]
    fn lookup_issues_show_causes_on_home_and_in_the_list_after_reopening() -> Result<()> {
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        for name in ["tls-skill", "limited-skill", "missing-skill"] {
            local_skill(&home, &format!(".agents/skills/{name}"))?;
        }
        let forge = Forge {
            get: |url, _| {
                let q = url.query_pairs().find(|(k, _)| k == "q").unwrap().1;
                if q.contains("tls-skill") {
                    anyhow::bail!("api.github.com · curl: (60) schannel: certificate check failed");
                }
                if q.contains("limited-skill") {
                    anyhow::bail!("GitHub API rate limit (HTTP 403), retry in 42s");
                }
                Ok(serde_json::json!({"items":[]}))
            },
        };
        let mut app = App::open(&home, forge)?;
        until(&mut app, |app| app.pending.is_empty());
        drop(app);
        let mut app = App::open(&home, forge)?;
        assert!(app.pending.is_empty());
        let page = app.page();
        let summary = page.issue_summary.unwrap();
        for label in ["F Issues", "Rate limit 1", "TLS error 1", "No match 1"] {
            assert!(summary.contains(label), "{summary}");
        }
        char_key(&mut app, 'f')?;
        let page = app.page();
        assert_eq!(page.title, "Origin issues");
        assert!(
            page.rows
                .iter()
                .any(|r| r.left.contains("tls-skill")
                    && r.left.contains("TLS error · GitHub search"))
        );
        assert!(
            page.rows.iter().any(|r| r.left.contains("limited-skill")
                && r.left.contains("Rate limit · GitHub search"))
        );
        assert!(
            page.rows
                .iter()
                .any(|r| r.left.contains("missing-skill") && r.left.contains("No verified match"))
        );
        let selected = page
            .rows
            .iter()
            .position(|r| r.left.contains("limited-skill"))
            .unwrap();
        app.frame_mut().index = selected;
        assert!(app.page().note.contains("42s"));
        key(&mut app, KeyCode::Esc)?;
        choose_row(&mut app, '1')?;
        choose_row(&mut app, '1')?;
        let rows = app.page().rows;
        assert!(
            rows.iter()
                .any(|r| r.left == "tls-skill" && r.right == "TLS error · GitHub search")
        );
        Ok(())
    }

    #[test]
    fn expired_lookup_stays_idle_on_reopen_and_can_be_retried() -> Result<()> {
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let path = local_skill(&home, ".agents/skills/example")?;
        let skill = Skill::read(&path)?;
        let mut app = App::open(&home, Forge { get: fixture })?;
        let expired = Arc::new(Lookup {
            skill: skill.clone(),
            collections: Arc::default(),
            previous: None,
            deadline: OnceLock::from(Instant::now()),
            status: Arc::default(),
            finished: AtomicBool::new(false),
        });
        app.pending
            .insert(path.clone(), expired.clone())
            .unwrap()
            .cancel();
        app.drain();
        assert!(app.pending.is_empty());
        assert!(
            matches!(app.store.attempt(&skill), Some(SearchAttempt::Incomplete { failure, .. }) if failure.reason.contains("timed out"))
        );
        let late = Origin {
            repo: "https://github.com/example/old".into(),
            branch: "main".into(),
            path: String::new(),
        };
        expired.report(Ok(Some(late)), &app.tx);
        app.drain();
        assert!(!app.store.state.records.contains_key(&path));
        drop(app);

        let mut app = App::open(&home, Forge { get: fixture })?;
        app.refresh()?;
        assert!(app.pending.is_empty());
        assert!(app.page().note.contains("R Retry"));
        app.push(Screen::Details(skill.clone()));
        assert!(app.page().rows.iter().any(|r| r.left.contains("timed out")));
        char_key(&mut app, 'R')?;
        assert_eq!(app.pending.len(), 1);
        until(&mut app, |a| a.pending.is_empty());
        assert!(matches!(
            app.store.attempt(&skill),
            Some(SearchAttempt::Miss(_))
        ));
        drop(app);
        assert!(App::open(&home, Forge { get: fixture })?.pending.is_empty());
        Ok(())
    }

    #[test]
    fn changed_manifest_discards_an_in_flight_match() -> Result<()> {
        let tmp = tempdir()?;
        let local = local_skill(tmp.path(), ".agents/skills/review")?;
        let mut app = App::open(tmp.path(), Forge { get: fixture })?;
        let previous = Skill::read(&local)?;
        fs::write(local.join("SKILL.md"), "edited version")?;
        app.receive(Message::Found(
            app.pending[&previous.real].clone(),
            Ok(Some(Origin {
                repo: "https://github.com/example/pack".into(),
                branch: "main".into(),
                path: "skills/review".into(),
            })),
        ))?;
        until(&mut app, |a| a.pending.is_empty());
        let current = Skill::read(&local)?;
        assert!(!app.store.state.records.contains_key(&current.real));
        assert_eq!(
            app.store.state.searched[&current.real].key(),
            current.search_key()
        );
        Ok(())
    }

    #[test]
    fn late_discovery_preserves_manual_origin() -> Result<()> {
        let tmp = tempdir()?;
        let path = tmp.path().join(".agents/skills/review");
        fs::create_dir_all(&path)?;
        fs::write(path.join("SKILL.md"), "review")?;
        let mut app = App::open(tmp.path(), Forge { get: fixture })?;
        let s = Skill::read(&path)?;
        let manual = Origin {
            repo: "https://gitee.com/demo/pack".into(),
            branch: "main".into(),
            path: "skills/folder".into(),
        };
        app.store.bind(&s, manual.clone())?;
        let automatic = Origin {
            repo: "https://github.com/demo/pack".into(),
            ..manual.clone()
        };
        app.receive(Message::Found(
            app.pending[&s.real].clone(),
            Ok(Some(automatic)),
        ))?;
        assert_eq!(app.store.state.records[&s.real].origin, manual);
        assert_eq!(fs::read_to_string(path.join("SKILL.md"))?, "review");
        Ok(())
    }

    #[test]
    fn keyboard_targets_and_selected_updates() -> Result<()> {
        let tmp = tempdir()?;
        fs::create_dir(tmp.path().join(".claude"))?;
        let root = tmp.path().join(".agents/skills");
        for id in ["a", "b"] {
            fs::create_dir_all(root.join(id))?;
            fs::write(root.join(id).join("SKILL.md"), id)?;
        }
        let mut app = App::open(tmp.path(), Forge { get: fixture })?;
        choose_row(&mut app, '2')?;
        choose_row(&mut app, '2')?;
        app.paste("https://github.com/demo/pack/tree/main/skills/folder");
        key(&mut app, KeyCode::Enter)?;
        assert_eq!(
            app.page()
                .rows
                .iter()
                .map(|r| r.left.as_str())
                .collect::<Vec<_>>(),
            ["~/.agents/skills/", "~/.claude/skills/"]
        );
        choose_row(&mut app, '2')?;
        until(&mut app, |a| {
            a.store
                .home
                .join(".claude/skills/folder/SKILL.md")
                .is_file()
        });
        let third = local_skill(tmp.path(), ".codex/skills/third")?;
        for path in [root.join("a"), root.join("b"), third.clone()] {
            app.store.bind(
                &Skill::read(&path)?,
                Origin {
                    repo: "https://github.com/demo/pack".into(),
                    branch: "main".into(),
                    path: "skills/folder".into(),
                },
            )?;
        }
        key(&mut app, KeyCode::Esc)?;
        choose_row(&mut app, '3')?;
        until(&mut app, |a| a.page().selection == Some((0, 3)));
        char_key(&mut app, ' ')?;
        key(&mut app, KeyCode::Tab)?;
        choose_row(&mut app, '2')?;
        char_key(&mut app, ' ')?;
        assert_eq!(app.page().selection, Some((2, 3)));
        key(&mut app, KeyCode::Enter)?;
        until(&mut app, |a| a.page().title == "Update results");
        assert!(root.join("a/tool.sh").is_file() && third.join("tool.sh").is_file());
        assert_eq!(fs::read_to_string(root.join("b/SKILL.md"))?, "b");
        Ok(())
    }

    #[test]
    fn checklists_keep_marks_across_search_and_directories() -> Result<()> {
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let moved = local_skill(&home, ".codex/skills/move-me")?;
        let untouched = local_skill(&home, ".codex/skills/keep-me")?;
        let copied = local_skill(&home, ".claude/skills/copy-me")?;
        let shared = home.join(".agents/skills");
        let mut app = App::open(&home, Forge { get: fixture })?;
        choose_row(&mut app, '4')?;
        assert_eq!(app.page().selection, Some((0, 3)));
        assert!(key(&mut app, KeyCode::Enter).is_err());
        key(&mut app, KeyCode::Down)?;
        char_key(&mut app, ' ')?;
        char_key(&mut app, ' ')?;
        assert_eq!(app.page().selection, Some((0, 3)));
        char_key(&mut app, ' ')?;
        char_key(&mut app, '/')?;
        app.paste("COPY");
        key(&mut app, KeyCode::Enter)?;
        assert_eq!(app.page().rows.len(), 1);
        assert!(app.page().rows[0].right.starts_with("Copy"));
        char_key(&mut app, ' ')?;
        assert_eq!(app.page().rows[0].left, "● copy-me");
        assert_eq!(app.page().selection, Some((2, 3)));
        key(&mut app, KeyCode::Tab)?;
        choose_row(&mut app, '1')?;
        assert_eq!(app.page().rows.len(), 2);
        key(&mut app, KeyCode::Enter)?;
        assert_eq!(app.page().title, "Consolidation results");
        assert!(untouched.exists() && !moved.exists() && copied.exists());
        assert!(
            shared.join("move-me/SKILL.md").is_file() && shared.join("copy-me/SKILL.md").is_file()
        );
        assert!(!shared.join("keep-me").exists());
        key(&mut app, KeyCode::Esc)?;
        char_key(&mut app, 'Q')?;

        for cancel in [true, false] {
            choose_row(&mut app, '5')?;
            assert_eq!(app.page().selection, Some((0, 4)));
            key(&mut app, KeyCode::Down)?; // shared/move-me
            char_key(&mut app, ' ')?;
            key(&mut app, KeyCode::Tab)?;
            choose_row(&mut app, '3')?; // Claude Code
            char_key(&mut app, ' ')?;
            assert_eq!(app.page().selection, Some((2, 4)));
            key(&mut app, KeyCode::Enter)?;
            assert_eq!(app.page().title, "Remove 2 installations?");
            assert_eq!(
                app.page()
                    .rows
                    .iter()
                    .map(|r| r.left.as_str())
                    .collect::<Vec<_>>(),
                ["~/.agents/skills/move-me", "~/.claude/skills/copy-me"]
            );
            if cancel {
                key(&mut app, KeyCode::Esc)?;
                assert_eq!(app.page().selection, Some((2, 4)));
                char_key(&mut app, 'q')?;
                assert!(copied.exists() && shared.join("move-me").exists());
            } else {
                key(&mut app, KeyCode::Enter)?;
                assert!(!copied.exists() && !shared.join("move-me").exists());
                assert!(untouched.exists() && shared.join("copy-me/SKILL.md").is_file());
            }
        }
        Ok(())
    }

    #[test]
    fn update_checks_share_a_branch_tree_while_other_repositories_make_progress() -> Result<()> {
        use std::sync::atomic::AtomicUsize;
        static TREES: AtomicUsize = AtomicUsize::new(0);
        static RELEASE: AtomicBool = AtomicBool::new(false);
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let mut store = Store::open(&home)?;
        for (name, repo) in [("one", "slow"), ("two", "slow"), ("three", "swift")] {
            let path = local_skill(&home, &format!(".agents/skills/{name}"))?;
            fs::write(path.join("SKILL.md"), b"hello\n")?;
            store.bind(
                &Skill::read(&path)?,
                Origin {
                    repo: format!("https://github.com/demo/{repo}"),
                    branch: "main".into(),
                    path: String::new(),
                },
            )?;
        }
        drop(store);
        let mut app = App::open(
            &home,
            Forge {
                get: |url, _| {
                    assert!(url.path().ends_with("/git/trees/main"));
                    TREES.fetch_add(1, Ordering::Relaxed);
                    if url.path().starts_with("/repos/demo/slow/") {
                        let end = Instant::now() + Duration::from_secs(4);
                        while !RELEASE.load(Ordering::Relaxed) && Instant::now() < end {
                            thread::sleep(Duration::from_millis(2));
                        }
                    }
                    Ok(
                        serde_json::json!({"tree":[{"type":"blob","mode":"100644","path":"SKILL.md","sha":"ce013625030ba8dba906f756967f9e9ca394464a"}]}),
                    )
                },
            },
        )?;
        choose_row(&mut app, '3')?;
        let fast = home.join(".agents/skills/three");
        until(&mut app, |app| matches!(app.checks[&fast], Check::Current));
        assert_eq!(app.pending_checks(), 2);
        RELEASE.store(true, Ordering::Relaxed);
        until(&mut app, |app| app.pending_checks() == 0);
        assert_eq!(TREES.load(Ordering::Relaxed), 2);
        Ok(())
    }

    #[test]
    fn one_key_updates_all_directories_after_checks_finish() -> Result<()> {
        let tmp = tempdir()?;
        let home = tmp.path().canonicalize()?;
        let a = local_skill(&home, ".agents/skills/alpha")?;
        let b = local_skill(&home, ".codex/skills/beta")?;
        let failed = local_skill(&home, ".codex/skills/unavailable")?;
        let alias = home.join(".claude/skills/alias");
        fs::create_dir_all(alias.parent().unwrap())?;
        crate::platform::link_to(&a, &alias)?;
        let mut store = Store::open(&home)?;
        for (entry, remote) in [
            (&a, "skills/folder"),
            (&b, "skills/folder"),
            (&failed, "missing"),
        ] {
            store.bind(
                &Skill::read(entry)?,
                Origin {
                    repo: "https://github.com/demo/pack".into(),
                    branch: "main".into(),
                    path: remote.into(),
                },
            )?;
        }
        drop(store);
        let mut app = App::open(&home, Forge { get: fixture })?;
        choose_row(&mut app, '3')?;
        key(&mut app, KeyCode::Tab)?;
        choose_row(&mut app, '1')?;
        char_key(&mut app, '/')?;
        app.paste("hidden");
        key(&mut app, KeyCode::Enter)?;
        char_key(&mut app, 'A')?;
        assert!(matches!(app.frame().screen, Screen::UpdateAll));
        key(&mut app, KeyCode::Esc)?;
        until(&mut app, |a| a.pending_checks() == 0);
        assert!(!a.join("tool.sh").exists() && !b.join("tool.sh").exists());
        assert_eq!(app.page().selection, Some((0, 3)));
        assert!(app.page().rows.is_empty());
        char_key(&mut app, 'R')?;
        char_key(&mut app, 'a')?;
        until(&mut app, |a| a.page().title == "Update results");
        let result = app.page();
        assert_eq!(
            result
                .rows
                .iter()
                .filter(|r| r.left.starts_with("Updated "))
                .count(),
            2
        );
        assert!(result.rows.iter().any(|r| {
            r.left
                .starts_with("Check failed · ~/.codex/skills/unavailable")
        }));
        assert!(a.join("tool.sh").is_file() && b.join("tool.sh").is_file() && alias.is_symlink());
        assert_eq!(
            fs::read_to_string(failed.join("SKILL.md"))?,
            "local version"
        );
        Ok(())
    }
}
