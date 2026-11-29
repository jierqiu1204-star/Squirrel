use crate::origin::{parse_link, relative};
use anyhow::{Context, Result, anyhow, ensure};
use flate2::bufread::GzDecoder;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::Read,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use url::{Host, Url};

const SCHEMA: u32 = 1;
const INDEX_URL: &str = match option_env!("SQUIRREL_GITSKILLS_INDEX_URL") {
    Some(base) => base,
    None => "https://jierqiu1204-star.github.io/squirrel-index/",
};
const MAX_LATEST_BYTES: u64 = 32 * 1024;
const MAX_SHARD_BYTES: u64 = 32 * 1024;
const MAX_DECODED_BYTES: u64 = 256 * 1024;
const MAX_ROWS_PER_OID: usize = 16;
const MAX_SHARDS: usize = 64;
const LATEST_TTL: Duration = Duration::from_secs(15 * 60);
const FAILED_TTL: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub(crate) repo: String,
    pub(crate) manifest_path: String,
    pub(crate) stars: Option<u64>,
}

pub(crate) struct GitSkills {
    base: Url,
    cache: Mutex<Cache>,
}

impl GitSkills {
    pub(crate) fn configured() -> Option<Self> {
        Self::from_url(INDEX_URL).ok()
    }

    pub(crate) fn enabled() -> bool {
        !INDEX_URL.is_empty()
    }

    pub(crate) fn from_url(base: &str) -> Result<Self> {
        let base = Url::parse(base).context("Invalid GitSkills index URL")?;
        let ip_loopback = match base.host() {
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            _ => false,
        };
        ensure!(
            base.has_host()
                && (base.scheme() == "https" || (base.scheme() == "http" && ip_loopback))
                && base.username().is_empty()
                && base.password().is_none()
                && base.query().is_none()
                && base.fragment().is_none(),
            "Invalid GitSkills index URL"
        );
        Ok(Self {
            base,
            cache: Mutex::default(),
        })
    }

    pub(crate) fn lookup(
        &self,
        oid: &str,
        fetch: impl Fn(&Url, u64) -> Result<Option<Vec<u8>>>,
    ) -> Result<Vec<Hit>> {
        ensure!(hex(oid, 40), "Invalid local Git blob fingerprint");
        let latest = self.cache.lock().unwrap().latest();
        let latest = latest.get(|| {
            let bytes = fetch(&self.url(&["latest.json"]), MAX_LATEST_BYTES)?
                .context("GitSkills index manifest was not found")?;
            Latest::parse(&bytes)
        })?;
        let short = &oid[..4];
        let prefix = if latest.split.contains(short) {
            &oid[..6]
        } else {
            short
        };
        let shard = self.cache.lock().unwrap().shard(&latest.snapshot, prefix)?;
        let hits = shard.get(|| {
            let filename = format!("{prefix}.json.gz");
            let url = self.url(&["v1", &latest.snapshot, &prefix[..2], &filename]);
            match fetch(&url, MAX_SHARD_BYTES)? {
                Some(bytes) => parse_shard(&bytes, &latest.snapshot, prefix),
                None => Ok(HashMap::new()),
            }
        })?;
        Ok(hits.get(oid).cloned().unwrap_or_default())
    }

    fn url(&self, parts: &[&str]) -> Url {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .expect("validated GitSkills index base has URL path segments")
            .pop_if_empty()
            .extend(parts);
        url
    }
}

struct Fetching<T> {
    started: Instant,
    response: OnceLock<Result<T, String>>,
}

impl<T> Fetching<T> {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            response: OnceLock::new(),
        }
    }

    fn expired(&self, success_ttl: Option<Duration>) -> bool {
        self.response
            .get()
            .and_then(|response| {
                if response.is_ok() {
                    success_ttl
                } else {
                    Some(FAILED_TTL)
                }
            })
            .is_some_and(|ttl| self.started.elapsed() >= ttl)
    }

    fn get(&self, fetch: impl FnOnce() -> Result<T>) -> Result<&T> {
        self.response
            .get_or_init(|| fetch().map_err(|error| format!("{error:#}")))
            .as_ref()
            .map_err(|message| anyhow!(message.clone()))
    }
}

type Hits = HashMap<String, Vec<Hit>>;

struct CachedShard {
    snapshot: String,
    prefix: String,
    response: Arc<Fetching<Hits>>,
}

#[derive(Default)]
struct Cache {
    latest: Option<Arc<Fetching<Latest>>>,
    shards: VecDeque<CachedShard>,
}

impl Cache {
    fn latest(&mut self) -> Arc<Fetching<Latest>> {
        if let Some(latest) = &self.latest
            && !latest.expired(Some(LATEST_TTL))
        {
            return latest.clone();
        }
        let latest = Arc::new(Fetching::new());
        self.latest = Some(latest.clone());
        latest
    }

    fn shard(&mut self, snapshot: &str, prefix: &str) -> Result<Arc<Fetching<Hits>>> {
        if let Some(index) = self
            .shards
            .iter()
            .position(|shard| shard.snapshot == snapshot && shard.prefix == prefix)
        {
            let shard = self.shards.remove(index).unwrap();
            if !shard.response.expired(None) {
                let response = shard.response.clone();
                self.shards.push_back(shard);
                return Ok(response);
            }
        }
        if self.shards.len() >= MAX_SHARDS {
            let oldest_loaded = self
                .shards
                .iter()
                .position(|shard| shard.response.response.get().is_some())
                .context("GitSkills shard cache is busy")?;
            self.shards.remove(oldest_loaded);
        }
        let response = Arc::new(Fetching::new());
        self.shards.push_back(CachedShard {
            snapshot: snapshot.to_owned(),
            prefix: prefix.to_owned(),
            response: response.clone(),
        });
        Ok(response)
    }
}

struct Latest {
    snapshot: String,
    split: HashSet<String>,
}

#[derive(Deserialize)]
struct LatestWire {
    schema: u32,
    snapshot: String,
    source_revision: String,
    collected_at: String,
    license: String,
    split: Vec<String>,
}

impl Latest {
    fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() as u64 <= MAX_LATEST_BYTES,
            "GitSkills index manifest is too large"
        );
        let value: LatestWire =
            serde_json::from_slice(bytes).context("Invalid GitSkills index manifest")?;
        ensure!(value.schema == SCHEMA, "Unsupported GitSkills index schema");
        ensure!(
            snapshot_component(&value.snapshot)
                && !value.source_revision.trim().is_empty()
                && value.source_revision.len() <= 128
                && !value.source_revision.chars().any(char::is_control)
                && year_month(&value.collected_at)
                && value.license == "CC-BY-4.0",
            "Invalid GitSkills index metadata"
        );
        let mut split = HashSet::new();
        for prefix in value.split {
            ensure!(
                hex(&prefix, 4) && split.insert(prefix),
                "Invalid GitSkills split prefix"
            );
        }
        Ok(Self {
            snapshot: value.snapshot,
            split,
        })
    }
}

type WireRows = (u64, Vec<(String, String, Option<u64>)>);

#[derive(Deserialize)]
struct ShardWire {
    schema: u32,
    snapshot: String,
    prefix: String,
    hits: HashMap<String, WireRows>,
}

fn parse_shard(bytes: &[u8], snapshot: &str, prefix: &str) -> Result<Hits> {
    ensure!(
        bytes.len() as u64 <= MAX_SHARD_BYTES,
        "Compressed GitSkills shard is too large"
    );
    let mut gzip = GzDecoder::new(bytes);
    let mut decoded = Vec::new();
    gzip.by_ref()
        .take(MAX_DECODED_BYTES + 1)
        .read_to_end(&mut decoded)
        .context("Invalid GitSkills shard gzip")?;
    ensure!(
        decoded.len() as u64 <= MAX_DECODED_BYTES,
        "Decoded GitSkills shard is too large"
    );
    ensure!(gzip.get_ref().is_empty(), "Invalid GitSkills shard gzip");
    let shard: ShardWire = serde_json::from_slice(&decoded).context("Invalid GitSkills shard")?;
    ensure!(
        shard.schema == SCHEMA && shard.snapshot == snapshot && shard.prefix == prefix,
        "GitSkills shard does not match its index manifest"
    );
    let mut hits = HashMap::with_capacity(shard.hits.len());
    for (oid, (total, rows)) in shard.hits {
        ensure!(
            hex(&oid, 40)
                && oid.starts_with(prefix)
                && rows.len() <= MAX_ROWS_PER_OID
                && total >= rows.len() as u64,
            "Invalid GitSkills shard entries"
        );
        let rows: Vec<_> = rows
            .into_iter()
            .filter_map(|(repo, path, stars)| candidate(repo, path, stars))
            .collect();
        if !rows.is_empty() {
            hits.insert(oid, rows);
        }
    }
    Ok(hits)
}

fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn snapshot_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn year_month(value: &str) -> bool {
    let Some((year, month)) = value.split_once('-') else {
        return false;
    };
    year.len() == 4
        && month.len() == 2
        && year
            .bytes()
            .chain(month.bytes())
            .all(|b| b.is_ascii_digit())
        && matches!(month.parse::<u8>(), Ok(1..=12))
}

fn candidate(repo: String, manifest_path: String, stars: Option<u64>) -> Option<Hit> {
    let (owner, name) = repo.split_once('/')?;
    if !snapshot_component(owner)
        || !snapshot_component(name)
        || manifest_path.len() > 1024
        || !(manifest_path == "SKILL.md" || manifest_path.ends_with("/SKILL.md"))
        || !relative(&manifest_path)
    {
        return None;
    }
    let repo = format!("https://github.com/{repo}");
    let (canonical, tail) = parse_link(&repo).ok()?;
    if canonical != repo || !tail.is_empty() {
        return None;
    }
    Some(Hit {
        repo,
        manifest_path,
        stars,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use serde_json::json;
    use std::{
        io::Write,
        sync::atomic::{AtomicUsize, Ordering},
        thread,
    };

    const SNAPSHOT: &str = "2026-07-test";
    const OID: &str = "abcdef0123456789abcd0123456789abcdef0123";

    fn metadata(split: &[&str]) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "schema": 1, "snapshot": SNAPSHOT, "source_revision": "abc123",
            "collected_at": "2026-07", "license": "CC-BY-4.0", "split": split
        }))
        .unwrap()
    }

    fn compressed(bytes: &[u8]) -> Vec<u8> {
        let mut out = GzEncoder::new(Vec::new(), Compression::fast());
        out.write_all(bytes).unwrap();
        out.finish().unwrap()
    }

    fn shard(prefix: &str) -> Vec<u8> {
        compressed(
            &serde_json::to_vec(&json!({
                "schema": 1, "snapshot": SNAPSHOT, "prefix": prefix, "hits": {
                    (OID): [4, [
                        ["owner/repo", "skills/example/SKILL.md", 42],
                        ["owner/repo", "second/SKILL.md", null],
                        ["wrong/part/shape", "SKILL.md", null],
                        ["owner/repo", "../SKILL.md", null]
                    ]]
                }
            }))
            .unwrap(),
        )
    }

    #[test]
    fn lookup_uses_six_hex_for_split_prefix_and_returns_only_valid_exact_paths() {
        let index = GitSkills::from_url("https://example.org/index").unwrap();
        let hits = index
            .lookup(OID, |url, limit| {
                assert_eq!(limit, 32 * 1024);
                match url.path() {
                    "/index/latest.json" => Ok(Some(metadata(&["abcd"]))),
                    "/index/v1/2026-07-test/ab/abcdef.json.gz" => Ok(Some(shard("abcdef"))),
                    _ => panic!("unexpected URL {url}"),
                }
            })
            .unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].repo, "https://github.com/owner/repo");
        assert_eq!(hits[0].manifest_path, "skills/example/SKILL.md");
        assert_eq!(hits[0].stars, Some(42));
        assert_eq!(hits[1].manifest_path, "second/SKILL.md");
        assert_eq!(hits[1].stars, None);
    }

    #[test]
    fn concurrent_lookups_share_metadata_and_an_immutable_missing_shard() {
        let index = GitSkills::from_url("http://127.0.0.1:1234").unwrap();
        let downloads = AtomicUsize::new(0);
        let fetch = |url: &Url, _: u64| {
            downloads.fetch_add(1, Ordering::Relaxed);
            match url.path() {
                "/latest.json" => Ok(Some(metadata(&[]))),
                "/v1/2026-07-test/ab/abcd.json.gz" => Ok(None),
                _ => panic!("unexpected URL {url}"),
            }
        };
        thread::scope(|scope| {
            let first = scope.spawn(|| index.lookup(OID, fetch));
            let second = index.lookup(OID, fetch);
            assert!(second.unwrap().is_empty());
            assert!(first.join().unwrap().unwrap().is_empty());
        });
        assert_eq!(downloads.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn oversized_corrupt_or_misaddressed_shards_are_rejected() {
        assert!(parse_shard(&vec![0; MAX_SHARD_BYTES as usize + 1], SNAPSHOT, "abcd").is_err());
        let too_large = compressed(&vec![0; MAX_DECODED_BYTES as usize + 1]);
        assert!(parse_shard(&too_large, SNAPSHOT, "abcd").is_err());
        let valid = shard("abcd");
        assert!(parse_shard(&valid[..valid.len() - 2], SNAPSHOT, "abcd").is_err());
        assert!(parse_shard(&valid, "other-snapshot", "abcd").is_err());
        assert!(parse_shard(&valid, SNAPSHOT, "abc0").is_err());
        let mut trailing = valid;
        trailing.push(0);
        assert!(parse_shard(&trailing, SNAPSHOT, "abcd").is_err());
    }

    #[test]
    fn allows_https_and_explicit_loopback_ip_but_rejects_unsafe_base_urls() {
        for url in [
            "https://example.org/base",
            "http://127.0.0.1:8787",
            "http://[::1]:8787",
        ] {
            assert!(GitSkills::from_url(url).is_ok());
        }
        for url in [
            "http://example.org",
            "http://localhost:8787",
            "https://user:password@example.org",
            "https://example.org/index?auth=secret",
            "file:///index",
        ] {
            assert!(GitSkills::from_url(url).is_err());
        }
        assert!(Latest::parse(&metadata(&["ABCD"])).is_err());
        assert!(Latest::parse(&metadata(&["abcd", "abcd"])).is_err());
    }
}
