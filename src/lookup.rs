use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    InstallRecord,
    Fingerprint,
    #[serde(rename = "github_search", alias = "git_hub_search")]
    GitHubSearch,
    Repository,
    History,
    #[serde(other)]
    Unknown,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Self::InstallRecord => "Install record",
            Self::Fingerprint => "GitSkills index",
            Self::GitHubSearch => "GitHub search",
            Self::Repository => "Repository tree",
            Self::History => "Git history",
            Self::Unknown => "Origin lookup",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Issue {
    RateLimit,
    Access,
    Auth,
    Tls,
    Dns,
    Network,
    Timeout,
    Incomplete,
    NoMatch,
}

impl Issue {
    pub fn label(self) -> &'static str {
        match self {
            Self::RateLimit => "Rate limit",
            Self::Access => "Access denied",
            Self::Auth => "Authentication",
            Self::Tls => "TLS error",
            Self::Dns => "DNS error",
            Self::Network => "Connection failed",
            Self::Timeout => "Timed out",
            Self::Incomplete => "Incomplete",
            Self::NoMatch => "No match",
        }
    }

    fn classify(reason: &str) -> Self {
        let text = reason.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
        if has(&["rate limit", "rate-limit", "http 429", "error: 429"]) {
            Self::RateLimit
        } else if has(&[
            "schannel",
            "certificate",
            "ssl certificate",
            "tls handshake",
            "curl: (35)",
            "curl: (60)",
        ]) {
            Self::Tls
        } else if has(&[
            "bad credentials",
            "requires authentication",
            "gh auth login",
            "http 401",
            "error: 401",
        ]) {
            Self::Auth
        } else if has(&[
            "http 403",
            "error: 403",
            "http 407",
            "error: 407",
            "forbidden",
        ]) {
            Self::Access
        } else if has(&[
            "could not resolve",
            "no such host",
            "curl: (5)",
            "curl: (6)",
        ]) {
            Self::Dns
        } else if has(&[
            "timed out",
            "timeout",
            "curl: (28)",
            "exceeded its",
            "deadline exceeded",
        ]) {
            Self::Timeout
        } else if has(&[
            "failed to connect",
            "could not connect",
            "connection refused",
            "connection reset",
            "connectex",
            "proxyconnect",
            "dial tcp",
            "curl: (7)",
            "curl: (52)",
            "curl: (56)",
            "connection failed",
        ]) {
            Self::Network
        } else {
            Self::Incomplete
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LookupFailure {
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_stage: Option<Stage>,
}

impl From<String> for LookupFailure {
    fn from(reason: String) -> Self {
        Self {
            reason,
            stage: None,
            timeout_secs: None,
            timeout_stage: None,
        }
    }
}

impl From<&str> for LookupFailure {
    fn from(reason: &str) -> Self {
        reason.to_owned().into()
    }
}

impl LookupFailure {
    pub fn issue(&self) -> Issue {
        Issue::classify(&self.reason)
    }

    pub fn summary(&self) -> String {
        let issue = self.issue();
        let mut parts = vec![issue.label().to_owned()];
        if let Some(stage) = self.stage {
            parts.push(stage.label().to_owned());
        }
        let limit = self.timeout_secs.or_else(|| {
            self.reason
                .strip_prefix("Search timed out after ")?
                .split_once(" seconds")
                .and_then(|(s, _)| s.parse::<u64>().ok())
        });
        if let Some(seconds) = limit {
            let mut timeout = format!("{seconds}s limit");
            if let Some(stage) = self.timeout_stage.filter(|s| Some(*s) != self.stage) {
                timeout.push_str(&format!(" ({})", stage.label()));
            }
            parts.push(timeout);
        }
        if issue == Issue::Incomplete {
            parts.push(self.reason.lines().next().unwrap_or_default().to_owned());
        }
        parts.join(" · ")
    }

    pub fn detail(&self) -> String {
        let mut parts = Vec::new();
        if let Some(seconds) = self.timeout_secs {
            let mut timed_out =
                format!("Search timed out after {seconds} seconds of active lookup");
            if let Some(stage) = self.timeout_stage {
                timed_out.push_str(&format!(" ({})", stage.label()));
            }
            parts.push(timed_out);
        }
        if self.timeout_secs.is_none() || !self.reason.starts_with("Search timed out after ") {
            if let Some(stage) = self.stage {
                parts.push(stage.label().to_owned());
            }
            parts.push(self.reason.clone());
        }
        parts.join(" · ")
    }

    // A later cancellation or short internal deadline should not hide a concrete server error.
    fn specificity(&self) -> u8 {
        match self.issue() {
            Issue::Incomplete if self.reason.ends_with("Origin lookup stopped") => 0,
            Issue::Incomplete | Issue::Timeout => 1,
            _ => 2,
        }
    }
}

#[derive(Default)]
struct Activity {
    running: Vec<Stage>,
    last_stage: Option<Stage>,
    // Only unresolved operations contribute a cause to the final result.
    failures: Vec<(String, LookupFailure)>,
}

#[derive(Default)]
pub struct LookupStatus {
    activity: Mutex<Activity>,
    changed: AtomicBool,
}

impl LookupStatus {
    pub fn observe<T>(
        &self,
        stage: Stage,
        resource: &str,
        work: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        {
            let mut activity = self.activity.lock().unwrap();
            activity.running.push(stage);
            self.changed.store(true, Ordering::Relaxed);
        }
        let result = work();
        let mut activity = self.activity.lock().unwrap();
        let finished = activity.running.iter().rposition(|s| *s == stage).unwrap();
        activity.running.remove(finished);
        activity.last_stage = Some(stage);
        // Install records and candidate verification can read the same repository tree.
        let same_resource = |(key, old): &(String, LookupFailure)| {
            key == resource
                && (old.stage == Some(stage)
                    || (matches!(old.stage, Some(Stage::InstallRecord | Stage::Repository))
                        && matches!(stage, Stage::InstallRecord | Stage::Repository)))
        };
        if let Err(error) = &result {
            let failure = LookupFailure {
                stage: Some(stage),
                ..format!("{error:#}").into()
            };
            if failure.specificity() > 0
                && activity
                    .failures
                    .iter()
                    .find(|entry| same_resource(entry))
                    .is_none_or(|(_, old)| old.specificity() <= failure.specificity())
            {
                activity.failures.retain(|entry| !same_resource(entry));
                activity.failures.push((resource.to_owned(), failure));
            }
        } else {
            activity.failures.retain(|entry| !same_resource(entry));
        }
        self.changed.store(true, Ordering::Relaxed);
        result
    }

    pub fn stage(&self) -> Option<Stage> {
        let activity = self.activity.lock().unwrap();
        activity.running.last().copied().or(activity.last_stage)
    }

    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }

    pub fn failure(
        &self,
        error: Option<anyhow::Error>,
        timeout_secs: Option<u64>,
    ) -> Option<LookupFailure> {
        let activity = self.activity.lock().unwrap();
        let mut failure = activity
            .failures
            .iter()
            .map(|(_, failure)| failure)
            .max_by_key(|f| f.specificity())
            .cloned();
        if let Some(error) = error {
            let mut reported = LookupFailure::from(format!("{error:#}"));
            if reported.reason.starts_with("GitHub candidate search")
                || reported.reason.starts_with("GitHub search returned")
            {
                reported.stage = Some(Stage::GitHubSearch);
            } else if reported
                .reason
                .starts_with("Speculative repository history")
            {
                reported.stage = Some(Stage::History);
            }
            if failure
                .as_ref()
                .is_none_or(|old| old.specificity() < reported.specificity())
            {
                failure = Some(reported);
            }
        }
        if let Some(seconds) = timeout_secs {
            let stage = activity.running.last().copied().or(activity.last_stage);
            if failure.as_ref().is_none_or(|f| f.specificity() == 0) {
                failure = Some(LookupFailure {
                    stage,
                    ..format!("Search timed out after {seconds} seconds of active lookup").into()
                });
            }
            let f = failure.as_mut().unwrap();
            f.timeout_secs = Some(seconds);
            f.timeout_stage = stage;
        }
        failure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deadline_retains_the_previous_error_and_the_active_stage() {
        let status = LookupStatus::default();
        let _ = status.observe(Stage::GitHubSearch, "alpha", || {
            anyhow::bail!("GitHub API rate limit (HTTP 403), retry in 41s")
        }) as Result<()>;
        status
            .observe(Stage::Repository, "org/example#main", || {
                let failure = status.failure(None, Some(60)).unwrap();
                assert_eq!(failure.issue(), Issue::RateLimit);
                assert_eq!(failure.stage, Some(Stage::GitHubSearch));
                assert_eq!(failure.timeout_stage, Some(Stage::Repository));
                assert!(
                    failure
                        .detail()
                        .contains("60 seconds of active lookup (Repository tree)")
                );
                assert!(
                    failure
                        .detail()
                        .contains("GitHub search · GitHub API rate limit")
                );
                Ok(())
            })
            .unwrap();
        status
            .observe(Stage::GitHubSearch, "alpha", || Ok(()))
            .unwrap();
        assert!(status.failure(None, None).is_none());
        let raw = serde_json::json!({"key":"existing", "reason":"Search timed out after 30 seconds of active lookup"});
        let attempt: crate::store::SearchAttempt = serde_json::from_value(raw).unwrap();
        assert_eq!(attempt.summary(), "Timed out · 30s limit");
        for stage in ["github_search", "git_hub_search", "future_stage"] {
            let raw = serde_json::json!({"key":"existing","reason":"HTTP 403","stage":stage});
            let attempt: crate::store::SearchAttempt = serde_json::from_value(raw).unwrap();
            assert_eq!(attempt.issue(), Issue::Access);
        }
        assert_eq!(
            Issue::classify("api.github.com returned error: 403"),
            Issue::Access
        );
        assert_eq!(
            Issue::classify("curl: (6) Could not resolve host"),
            Issue::Dns
        );
    }
}
