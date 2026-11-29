use std::{
    collections::HashMap,
    env,
    process::Command,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use url::Url;

const ROUTE_LIFETIME: Duration = Duration::from_secs(5 * 60);
const HTTPS_PROXY_KEYS: [&str; 4] = ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"];
const PROXY_KEYS: [&str; 6] = [
    "http_proxy",
    "HTTP_PROXY",
    "https_proxy",
    "HTTPS_PROXY",
    "all_proxy",
    "ALL_PROXY",
];

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Route(RouteKind);

#[derive(Clone, PartialEq, Eq)]
enum RouteKind {
    Direct(Option<Proxy>),
    Proxied(Proxy),
}

#[derive(Clone, PartialEq, Eq)]
struct Proxy {
    url: String,
    source: ProxySource,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProxySource {
    Environment,
    Windows,
}

impl Route {
    pub(crate) fn apply(&self, child: &mut Command) {
        for key in PROXY_KEYS {
            child.env_remove(key);
        }
        if let RouteKind::Proxied(proxy) = &self.0 {
            for key in HTTPS_PROXY_KEYS {
                child.env(key, &proxy.url);
            }
        }
        // Retain NO_PROXY in the child, including for any HTTPS redirects.
    }

    #[cfg(test)]
    pub(crate) fn is_direct(&self) -> bool {
        matches!(self.0, RouteKind::Direct(_))
    }

    pub(crate) fn label(&self) -> &'static str {
        match &self.0 {
            RouteKind::Direct(_) => "direct",
            RouteKind::Proxied(proxy) => match proxy.source {
                ProxySource::Environment => "environment proxy",
                ProxySource::Windows => "Windows system proxy",
            },
        }
    }
}

struct Remembered {
    route: Route,
    until: Instant,
}

#[derive(Default)]
struct RecentRoutes(HashMap<String, Remembered>);

impl RecentRoutes {
    fn routes(&mut self, host: &str, configured: Option<Proxy>, now: Instant) -> Vec<Route> {
        self.0.retain(|_, entry| entry.until > now);
        let Some(proxy) = configured else {
            // A removed proxy or new bypass must take effect immediately.
            self.0.remove(host);
            return vec![Route(RouteKind::Direct(None))];
        };
        // A recent direct fallback belongs to the proxy it was tried after.
        // A new proxy configuration gets its own first attempt.
        let direct = Route(RouteKind::Direct(Some(proxy.clone())));
        let proxy = Route(RouteKind::Proxied(proxy));
        if let Some(entry) = self.0.get(host) {
            if entry.route == direct {
                return vec![direct, proxy];
            }
            if entry.route != proxy {
                self.0.remove(host);
            }
        }
        vec![proxy, direct]
    }

    fn succeeded(&mut self, host: String, route: &Route, now: Instant) {
        self.0.insert(
            host,
            Remembered {
                route: route.clone(),
                until: now + ROUTE_LIFETIME,
            },
        );
    }

    fn failed(&mut self, host: &str, route: &Route) {
        if self.0.get(host).is_some_and(|entry| entry.route == *route) {
            self.0.remove(host);
        }
    }
}

fn recent_routes() -> &'static Mutex<RecentRoutes> {
    static ROUTES: OnceLock<Mutex<RecentRoutes>> = OnceLock::new();
    ROUTES.get_or_init(Mutex::default)
}

pub(crate) fn routes_for(host: &str) -> Vec<Route> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let no_proxy = ["no_proxy", "NO_PROXY"]
        .iter()
        .filter_map(|name| env::var(name).ok())
        .find(|value| !value.is_empty());
    let configured = configured_proxy(
        &host,
        no_proxy.as_deref(),
        || {
            HTTPS_PROXY_KEYS.iter().find_map(|name| {
                let raw = env::var(name).ok()?;
                proxy_url(&raw, "http")
            })
        },
        system_proxy,
    );
    recent_routes()
        .lock()
        .unwrap()
        .routes(&host, configured, Instant::now())
}

pub(crate) fn record_success(host: &str, route: &Route) {
    recent_routes().lock().unwrap().succeeded(
        host.trim_end_matches('.').to_ascii_lowercase(),
        route,
        Instant::now(),
    );
}

pub(crate) fn record_failure(host: &str, route: &Route) {
    recent_routes()
        .lock()
        .unwrap()
        .failed(&host.trim_end_matches('.').to_ascii_lowercase(), route);
}

fn configured_proxy(
    host: &str,
    no_proxy: Option<&str>,
    environment: impl FnOnce() -> Option<String>,
    system: impl FnOnce() -> Option<SystemProxy>,
) -> Option<Proxy> {
    if no_proxy.is_some_and(|rules| env_bypasses(host, rules)) {
        return None;
    }
    if let Some(url) = environment() {
        return Some(Proxy {
            url,
            source: ProxySource::Environment,
        });
    }
    let SystemProxy { server, bypass } = system()?;
    if bypass.is_some_and(|rules| system_bypasses(host, &rules)) {
        return None;
    }
    Some(Proxy {
        url: system_proxy_url(&server)?,
        source: ProxySource::Windows,
    })
}

fn env_bypasses(host: &str, rules: &str) -> bool {
    rules.split(',').any(|rule| {
        let rule = rule.trim();
        if rule == "*" {
            return true;
        }
        let rule = rule.trim_start_matches('.').trim_end_matches('.');
        !rule.is_empty()
            && (host == rule.to_ascii_lowercase()
                || host.ends_with(&format!(".{}", rule.to_ascii_lowercase())))
    })
}

fn system_bypasses(host: &str, rules: &str) -> bool {
    rules.split([';', ',']).any(|rule| {
        let rule = rule.trim().to_ascii_lowercase();
        (rule == "<local>" && !host.contains(['.', ':'])) || wildcard_matches(host, &rule)
    })
}

fn wildcard_matches(host: &str, pattern: &str) -> bool {
    let mut parts = pattern.split('*').peekable();
    let Some(mut rest) = host.strip_prefix(parts.next().unwrap_or_default()) else {
        return false;
    };
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        let Some((_, after)) = rest.split_once(part) else {
            return false;
        };
        rest = after;
    }
    rest.is_empty()
}

fn proxy_url(raw: &str, default_scheme: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.eq_ignore_ascii_case("direct")
        || raw.eq_ignore_ascii_case("none")
        || raw.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return None;
    }
    let url = if raw.contains("://") {
        Url::parse(raw).ok()?
    } else {
        Url::parse(&format!("{default_scheme}://{raw}")).ok()?
    };
    if !matches!(
        url.scheme(),
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h"
    ) || url.host_str().is_none_or(str::is_empty)
        || !matches!(url.path(), "" | "/")
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    Some(url.as_str().trim_end_matches('/').to_owned())
}

struct SystemProxy {
    server: String,
    bypass: Option<String>,
}

fn system_proxy_url(server: &str) -> Option<String> {
    let parts = server
        .split(|ch: char| ch == ';' || ch.is_ascii_whitespace())
        .filter(|part| !part.is_empty());
    let first_for = |scheme: &str, default: &str| {
        parts.clone().find_map(|part| {
            let (kind, endpoint) = part.split_once('=')?;
            if !kind.eq_ignore_ascii_case(scheme) {
                return None;
            }
            proxy_url(endpoint, default)
        })
    };
    first_for("https", "http")
        .or_else(|| {
            parts
                .clone()
                .filter(|part| !part.contains('='))
                .find_map(|part| proxy_url(part, "http"))
        })
        .or_else(|| first_for("socks", "socks5h"))
}

#[cfg(not(windows))]
fn system_proxy() -> Option<SystemProxy> {
    None
}

#[cfg(windows)]
fn system_proxy() -> Option<SystemProxy> {
    use std::{ffi::c_void, ptr, slice};

    #[repr(C)]
    struct IeProxyConfig {
        auto_detect: i32,
        auto_config_url: *mut u16,
        proxy: *mut u16,
        proxy_bypass: *mut u16,
    }

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpGetIEProxyConfigForCurrentUser(config: *mut IeProxyConfig) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalFree(memory: *mut c_void) -> *mut c_void;
    }

    impl Drop for IeProxyConfig {
        fn drop(&mut self) {
            for pointer in [self.auto_config_url, self.proxy, self.proxy_bypass] {
                if !pointer.is_null() {
                    // WinHTTP transfers ownership of these GlobalAlloc strings.
                    unsafe { GlobalFree(pointer.cast()) };
                }
            }
        }
    }

    fn read_wide(pointer: *const u16) -> Option<String> {
        if pointer.is_null() {
            return None;
        }
        // WinHTTP returns a NUL-terminated wide string, valid until GlobalFree.
        unsafe {
            let len = (0..).find(|&i| *pointer.add(i) == 0)?;
            String::from_utf16(slice::from_raw_parts(pointer, len)).ok()
        }
    }

    let mut config = IeProxyConfig {
        auto_detect: 0,
        auto_config_url: ptr::null_mut(),
        proxy: ptr::null_mut(),
        proxy_bypass: ptr::null_mut(),
    };
    if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config) } == 0 {
        return None;
    }
    // Read the configured static proxy only. This call does not fetch PAC or WPAD.
    Some(SystemProxy {
        server: read_wide(config.proxy)?,
        bypass: read_wide(config.proxy_bypass),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proxy(source: ProxySource) -> Proxy {
        Proxy {
            url: "http://localhost:7890".into(),
            source,
        }
    }

    #[test]
    fn environment_bypass_forces_direct_and_takes_precedence() {
        assert!(env_bypasses("api.github.com", "localhost,.GitHub.com"));
        assert!(env_bypasses("api.github.com", "*"));
        assert!(!env_bypasses("notgithub.com", "github.com"));
        assert!(
            configured_proxy(
                "api.github.com",
                Some("github.com"),
                || panic!("do not read environment proxy for bypassed host"),
                || panic!("do not read system proxy for bypassed host"),
            )
            .is_none()
        );
    }

    #[test]
    fn proxy_environment_overrides_windows_and_system_bypass_takes_effect() {
        let selected = configured_proxy(
            "api.github.com",
            None,
            || Some("socks5h://localhost:8080".into()),
            || panic!("a configured environment proxy takes precedence"),
        )
        .unwrap();
        assert_eq!(
            Route(RouteKind::Proxied(selected)).label(),
            "environment proxy"
        );
        let make_system = || {
            Some(SystemProxy {
                server: "http=localhost:7777;https=localhost:7890".into(),
                bypass: Some("*.example.com;<local>".into()),
            })
        };
        assert!(configured_proxy("api.example.com", None, || None, make_system).is_none());
        assert!(configured_proxy("localhost", None, || None, make_system).is_none());
        let system = configured_proxy("github.com", None, || None, make_system).unwrap();
        assert_eq!(system.url, "http://localhost:7890");
        assert_eq!(
            Route(RouteKind::Proxied(system)).label(),
            "Windows system proxy"
        );
    }

    #[test]
    fn rejects_invalid_proxy_urls_and_preserves_explicit_proxy_protocol() {
        assert_eq!(
            proxy_url("localhost:7890", "http").as_deref(),
            Some("http://localhost:7890")
        );
        assert_eq!(
            system_proxy_url("https=socks5h://127.0.0.1:7890").as_deref(),
            Some("socks5h://127.0.0.1:7890")
        );
        assert!(system_proxy_url("http=localhost:7890").is_none());
        assert!(proxy_url("file:///tmp/proxy", "http").is_none());
        assert!(proxy_url("http://localhost:7890/pac.js", "http").is_none());
    }

    #[test]
    fn recent_success_is_per_host_and_expires_or_is_invalidated() {
        let mut recent = RecentRoutes::default();
        let now = Instant::now();
        let host = "api.github.com";
        let configured = proxy(ProxySource::Environment);
        let routes = recent.routes(host, Some(configured.clone()), now);
        assert_eq!(routes.len(), 2);
        assert!(!routes[0].is_direct());
        recent.succeeded(host.into(), &routes[1], now);
        assert!(recent.routes(host, Some(configured.clone()), now)[0].is_direct());
        assert!(!recent.routes("github.com", Some(configured.clone()), now)[0].is_direct());
        recent.failed(host, &routes[1]);
        assert!(!recent.routes(host, Some(configured.clone()), now)[0].is_direct());
        recent.succeeded(host.into(), &routes[1], now);
        assert!(!recent.routes(host, Some(proxy(ProxySource::Windows)), now)[0].is_direct());
        recent.succeeded(host.into(), &routes[1], now);
        assert!(!recent.routes(host, Some(configured), now + ROUTE_LIFETIME)[0].is_direct());
        assert!(recent.routes(host, None, now)[0].is_direct());
    }

    #[test]
    fn route_only_changes_child_proxy_variables() {
        let mut child = Command::new("unused");
        child.env("NO_PROXY", "github.com");
        let route = Route(RouteKind::Proxied(proxy(ProxySource::Environment)));
        let child_env = |command: &Command| {
            command
                .get_envs()
                .map(|(key, value)| {
                    (
                        key.to_string_lossy().to_ascii_uppercase(),
                        value.map(|value| value.to_string_lossy().into_owned()),
                    )
                })
                .collect::<HashMap<_, _>>()
        };
        route.apply(&mut child);
        let vars = child_env(&child);
        assert_eq!(vars["NO_PROXY"].as_deref(), Some("github.com"));
        assert_eq!(vars["ALL_PROXY"].as_deref(), Some("http://localhost:7890"));
        Route(RouteKind::Direct(None)).apply(&mut child);
        assert_eq!(child_env(&child)["ALL_PROXY"], None);
    }
}
