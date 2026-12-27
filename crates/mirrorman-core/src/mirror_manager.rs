use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SortMode {
    #[default]
    Speed,
    Health,
    Country,
    Age,
    Reliability,
}

impl SortMode {
    pub fn from_index(idx: u32) -> Self {
        match idx {
            0 => Self::Speed,
            1 => Self::Health,
            2 => Self::Country,
            3 => Self::Age,
            4 => Self::Reliability,
            _ => Self::Speed,
        }
    }

    pub fn to_index(self) -> u32 {
        match self {
            Self::Speed => 0,
            Self::Health => 1,
            Self::Country => 2,
            Self::Age => 3,
            Self::Reliability => 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mirror {
    pub url: String,
    pub country: String,
    pub country_code: String,
    pub protocol: String,
    pub speed: Option<f64>,
    #[serde(default)]
    pub availability_latency: Option<f64>,
    pub last_sync: Option<String>,
    pub enabled: bool,
    pub ipv4: bool,
    pub ipv6: bool,
    pub completion_pct: Option<f64>,
    pub score: Option<f64>,
    pub duration_avg: Option<f64>,
    pub duration_stddev: Option<f64>,
}

type SpeedTestResults = Arc<Mutex<Vec<(usize, Option<f64>)>>>;

pub fn country_flag(code: &str) -> String {
    if code.len() != 2 {
        return String::new();
    }
    let code = code.to_uppercase();
    let bytes = code.as_bytes();
    let a = bytes[0] as u32;
    let b = bytes[1] as u32;
    if !(65..=90).contains(&a) || !(65..=90).contains(&b) {
        return String::new();
    }
    let ra = char::from_u32(0x1F1E6 + (a - 65)).unwrap_or(' ');
    let rb = char::from_u32(0x1F1E6 + (b - 65)).unwrap_or(' ');
    format!("{}{}", ra, rb)
}

/// Builds the URL used to time a mirror (downloads a small repo database).
pub fn speed_test_url(url: &str) -> String {
    let arch = std::env::consts::ARCH;
    let arch_str = match arch {
        "x86_64" => "x86_64",
        "aarch64" => "aarch64",
        "armv7h" | "armv7hl" => "armv7h",
        "i686" => "i686",
        _ => "x86_64",
    };
    format!("{}/core/os/{arch_str}/core.db", url.trim_end_matches('/'))
}

/// Builds the URL used for a cheap HEAD availability probe.
pub fn availability_url(url: &str) -> String {
    format!("{}/lastsync", url.trim_end_matches('/'))
}

#[derive(Debug, Deserialize)]
struct ApiResponse {
    urls: Vec<ApiMirror>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct ApiMirror {
    url: Option<String>,
    protocol: Option<String>,
    country: Option<String>,
    country_code: Option<String>,
    last_sync: Option<String>,
    ipv4: Option<bool>,
    ipv6: Option<bool>,
    completion_pct: Option<f64>,
    score: Option<f64>,
    duration_avg: Option<f64>,
    duration_stddev: Option<f64>,
}

const API_URL: &str = "https://archlinux.org/mirrors/status/json/";
const USER_AGENT: &str = concat!("mirrorman/", env!("CARGO_PKG_VERSION"));
const MIRRORLIST_FILE: &str = "/etc/pacman.d/mirrorlist";
pub const MIRRORLIST_BACKUP: &str = "/etc/pacman.d/mirrorlist.backup";

const IRANIAN_MIRRORS: &[&str] = &[
    "https://mirror.mobinhost.com/archlinux/$repo/os/$arch",
    "http://repo.iut.ac.ir/repo/archlinux/$repo/os/$arch",
    "https://mirror.arvancloud.ir/archlinux/$repo/os/$arch",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusCache {
    pub cached_at: DateTime<Utc>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub raw_json: String,
}

pub fn status_cache_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("MIRRORMAN_STATUS_CACHE") {
        return std::path::PathBuf::from(p);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home".to_string());
    let cache_base = std::env::var("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(format!("{home}/.cache")));
    let mut dir = cache_base;
    dir.push("mirrorman");
    let _ = std::fs::create_dir_all(&dir);
    dir.push("arch_status.json");
    dir
}

pub fn load_status_cache() -> Option<StatusCache> {
    let path = status_cache_path();
    let content = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn save_status_cache(cache: &StatusCache) {
    let path = status_cache_path();
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = std::fs::write(path, json);
    }
}

pub fn fetch_raw_api_status(force_network: bool) -> Result<String, String> {
    let cached = load_status_cache();

    // If cache is fresh (< 2 hours old) and network is not forced, return cached data directly.
    if !force_network {
        if let Some(ref c) = cached {
            let age = Utc::now() - c.cached_at;
            if age < Duration::hours(2) && !c.raw_json.is_empty() {
                return Ok(c.raw_json.clone());
            }
        }
    }

    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let mut req = client.get(API_URL);

    // Conditional HTTP request headers
    if let Some(ref c) = cached {
        if let Some(ref etag) = c.etag {
            req = req.header("If-None-Match", etag);
        }
        if let Some(ref lm) = c.last_modified {
            req = req.header("If-Modified-Since", lm);
        }
    }

    match req.send() {
        Ok(resp) => {
            if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
                if let Some(mut c) = cached {
                    c.cached_at = Utc::now();
                    save_status_cache(&c);
                    return Ok(c.raw_json);
                }
            }

            if resp.status().is_success() {
                let etag = resp
                    .headers()
                    .get("ETag")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                let last_modified = resp
                    .headers()
                    .get("Last-Modified")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string());
                let body = resp
                    .text()
                    .map_err(|e| format!("Failed to read response body: {e}"))?;

                let new_cache = StatusCache {
                    cached_at: Utc::now(),
                    etag,
                    last_modified,
                    raw_json: body.clone(),
                };
                save_status_cache(&new_cache);
                Ok(body)
            } else if let Some(c) = cached {
                Ok(c.raw_json)
            } else {
                Err(format!("HTTP Error: {}", resp.status()))
            }
        }
        Err(e) => {
            if let Some(c) = cached {
                if !c.raw_json.is_empty() {
                    return Ok(c.raw_json);
                }
            }
            Err(format!("Network error: {e}"))
        }
    }
}

/// True when a mirror's country should be kept for the given selection.
/// An empty selection means "all countries".
pub fn country_selected(countries: &[String], mirror_country: &str) -> bool {
    countries.is_empty() || countries.iter().any(|c| c == mirror_country)
}

pub struct MirrorManager {
    pub mirrors: Vec<Mirror>,
    pub countries: Vec<String>,
}

impl Default for MirrorManager {
    fn default() -> Self {
        Self::new()
    }
}

impl MirrorManager {
    pub fn new() -> Self {
        Self {
            mirrors: Vec::new(),
            countries: Vec::new(),
        }
    }

    pub fn load_cached_mirrors(
        &mut self,
        countries: &[String],
        protocols: &[String],
        ip_versions: &[String],
        use_status: bool,
    ) -> Result<(), String> {
        let cached = load_status_cache().ok_or_else(|| "No cached mirror status".to_string())?;
        if cached.raw_json.is_empty() {
            return Err("Cached mirror status is empty".to_string());
        }
        self.parse_and_filter(&cached.raw_json, countries, protocols, ip_versions, use_status)
    }

    pub fn fetch_mirrors(
        &mut self,
        countries: &[String],
        protocols: &[String],
        ip_versions: &[String],
        use_status: bool,
    ) -> Result<(), String> {
        let body = fetch_raw_api_status(false)?;
        self.parse_and_filter(&body, countries, protocols, ip_versions, use_status)
    }

    fn parse_and_filter(
        &mut self,
        body: &str,
        countries: &[String],
        protocols: &[String],
        ip_versions: &[String],
        use_status: bool,
    ) -> Result<(), String> {
        let api: ApiResponse = serde_json::from_str(body)
            .map_err(|e| format!("Failed to parse API response: {e}"))?;

        let mut countries_set = std::collections::BTreeSet::new();
        let mut mirrors = Vec::new();

        let want_ipv4 = ip_versions.contains(&"4".to_string());
        let want_ipv6 = ip_versions.contains(&"6".to_string());
        if !want_ipv4 && !want_ipv6 {
            return Err("Select at least one IP version".to_string());
        }

        for m in api.urls {
            let mirror_country = m.country.unwrap_or_default();
            countries_set.insert(mirror_country.clone());

            if !country_selected(countries, &mirror_country) {
                continue;
            }

            let protocol = m.protocol.unwrap_or_default();
            if !protocols.is_empty() && !protocols.contains(&protocol.to_lowercase()) {
                continue;
            }

            let url = match m.url {
                Some(u) => u,
                None => continue,
            };

            let mirror_ipv4 = m.ipv4.unwrap_or(false);
            let mirror_ipv6 = m.ipv6.unwrap_or(false);
            let has_wanted_ip = (want_ipv4 && mirror_ipv4) || (want_ipv6 && mirror_ipv6);
            if !has_wanted_ip {
                continue;
            }

            let last_sync = m.last_sync.clone();
            let country_code = m.country_code.unwrap_or_default();

            if use_status && !Self::is_mirror_up_to_date(last_sync.as_deref()) {
                continue;
            }

            mirrors.push(Mirror {
                url,
                country: mirror_country,
                country_code,
                protocol,
                speed: None,
                availability_latency: None,
                last_sync,
                enabled: true,
                ipv4: mirror_ipv4,
                ipv6: mirror_ipv6,
                completion_pct: m.completion_pct,
                score: m.score,
                duration_avg: m.duration_avg,
                duration_stddev: m.duration_stddev,
            });
        }

        countries_set.insert("Worldwide".to_string());
        self.countries = countries_set.into_iter().collect();
        self.countries.sort();
        self.mirrors = mirrors;

        Ok(())
    }

    fn is_mirror_up_to_date(last_sync: Option<&str>) -> bool {
        let last_sync = match last_sync {
            Some(s) => s,
            None => return false,
        };

        let sync_time = match last_sync.replace("Z", "+00:00").parse::<DateTime<Utc>>() {
            Ok(t) => t,
            Err(_) => return false,
        };

        (Utc::now() - sync_time) < Duration::hours(24)
    }

    pub fn fetch_countries_only(&self) -> Result<Vec<String>, String> {
        let body = fetch_raw_api_status(false)?;

        let api: ApiResponse = serde_json::from_str(&body)
            .map_err(|e| format!("Failed to parse API response: {e}"))?;

        let mut countries: std::collections::BTreeSet<String> = api
            .urls
            .iter()
            .filter_map(|m| {
                let c = m.country.as_deref().unwrap_or("");
                if c.is_empty() || c == "Unknown" {
                    None
                } else {
                    Some(c.to_string())
                }
            })
            .collect();

        countries.insert("Worldwide".to_string());
        let mut list: Vec<_> = countries.into_iter().collect();
        list.sort();
        Ok(list)
    }

    pub fn test_all_speeds_concurrent(mirrors: &mut [Mirror], max_workers: usize) {
        let cancel = AtomicBool::new(false);
        Self::test_speeds_with_progress(mirrors, max_workers, &cancel, |_, _| {});
    }

    /// Concurrent mirror speed test tuned for fast real-world response:
    /// - short connect timeout (1.8s) so dead hosts fail quickly
    /// - TCP_NODELAY and pooled keep-alive client
    /// - reads up to 64 KiB of `core.db` to measure real throughput without
    ///   downloading full databases from hundreds of mirrors
    /// - supports cooperative cancellation and live progress callbacks
    pub fn test_speeds_with_progress<F>(
        mirrors: &mut [Mirror],
        max_workers: usize,
        cancel: &AtomicBool,
        on_progress: F,
    ) where
        F: Fn(usize, usize) + Send + Sync,
    {
        if mirrors.is_empty() {
            return;
        }

        let work: Vec<(usize, String)> = mirrors
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !m.url.is_empty()
                    && (m.url.starts_with("http://") || m.url.starts_with("https://"))
            })
            .map(|(idx, m)| (idx, speed_test_url(&m.url)))
            .collect();

        let total = work.len();
        if total == 0 {
            return;
        }

        let num_workers = max_workers.max(1).min(total);
        let results: SpeedTestResults = Arc::new(Mutex::new(Vec::with_capacity(total)));
        let queue = Arc::new(Mutex::new(work));
        let done = Arc::new(AtomicUsize::new(0));

        let client = match reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(std::time::Duration::from_millis(1800))
            .timeout(std::time::Duration::from_secs(4))
            .tcp_nodelay(true)
            .pool_max_idle_per_host(0)
            .build()
        {
            Ok(c) => Arc::new(c),
            Err(_) => return,
        };

        std::thread::scope(|s| {
            for _ in 0..num_workers {
                let queue = Arc::clone(&queue);
                let results = Arc::clone(&results);
                let client = Arc::clone(&client);
                let done = Arc::clone(&done);
                let on_progress = &on_progress;

                s.spawn(move || {
                    let mut buf = [0u8; 8192];
                    loop {
                        if cancel.load(Ordering::Relaxed) {
                            break;
                        }
                        let item = {
                            let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
                            q.pop()
                        };
                        let Some((idx, test_url)) = item else {
                            break;
                        };

                        let start = Instant::now();
                        let sample = match client.get(&test_url).send() {
                            Ok(resp) if resp.status().is_success() => {
                                let mut reader = resp.take(65_536);
                                while let Ok(n) = reader.read(&mut buf) {
                                    if n == 0 || cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                }
                                Some(start.elapsed().as_secs_f64() * 1000.0)
                            }
                            Ok(_) | Err(_) => None,
                        };

                        results
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push((idx, sample));

                        let completed = done.fetch_add(1, Ordering::Relaxed) + 1;
                        on_progress(completed, total);
                    }
                });
            }
        });

        let final_results = results.lock().unwrap_or_else(|e| e.into_inner());
        for &(idx, speed) in final_results.iter() {
            if idx < mirrors.len() {
                mirrors[idx].speed = speed;
            }
        }
    }

    pub fn check_mirror_availability(mirrors: &mut [Mirror], max_workers: usize) {
        if mirrors.is_empty() {
            return;
        }

        let num_workers = max_workers.max(1).min(mirrors.len());
        let results: SpeedTestResults = Arc::new(Mutex::new(Vec::new()));
        let queue: Arc<Mutex<Vec<(usize, String)>>> = Arc::new(Mutex::new(
            mirrors
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    !m.url.is_empty()
                        && (m.url.starts_with("http://") || m.url.starts_with("https://"))
                })
                .map(|(idx, m)| (idx, availability_url(&m.url)))
                .collect(),
        ));

        let client = match reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(std::time::Duration::from_millis(1500))
            .timeout(std::time::Duration::from_secs(3))
            .tcp_nodelay(true)
            .pool_max_idle_per_host(0)
            .build()
        {
            Ok(c) => Arc::new(c),
            Err(_) => return,
        };

        let mut handles = Vec::with_capacity(num_workers);
        for _ in 0..num_workers {
            let queue = Arc::clone(&queue);
            let results = Arc::clone(&results);
            let client = Arc::clone(&client);

            let handle = std::thread::spawn(move || loop {
                let item = {
                    let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
                    q.pop()
                };
                let (idx, check_url) = match item {
                    Some(val) => val,
                    None => break,
                };

                let start = Instant::now();
                match client.head(&check_url).send() {
                    Ok(resp) => {
                        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                        if resp.status().is_success() || resp.status().as_u16() < 400 {
                            results
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push((idx, Some(elapsed)));
                        } else {
                            results
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push((idx, None));
                        }
                    }
                    Err(_) => {
                        results
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push((idx, None));
                    }
                }
            });
            handles.push(handle);
        }

        for h in handles {
            let _ = h.join();
        }

        let final_results = results.lock().unwrap_or_else(|e| e.into_inner());
        for &(idx, latency) in final_results.iter() {
            if idx < mirrors.len() {
                mirrors[idx].availability_latency = latency;
                if latency.is_none() {
                    mirrors[idx].enabled = false;
                }
            }
        }
    }

    pub fn add_custom_mirror(&mut self, raw_url: &str, country: &str) -> Result<Mirror, String> {
        let trimmed = raw_url.trim();
        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return Err("Mirror URL must start with http:// or https://".to_string());
        }
        if trimmed.chars().any(char::is_whitespace) {
            return Err("Mirror URL cannot contain whitespace".to_string());
        }
        let base = trimmed
            .trim_end_matches("/$repo/os/$arch")
            .trim_end_matches("$repo/os/$arch")
            .trim_end_matches('/')
            .to_string();
        if self
            .mirrors
            .iter()
            .any(|m| m.url.trim_end_matches('/') == base)
        {
            return Err("This mirror URL is already in the active list".to_string());
        }
        let protocol = if base.starts_with("https://") {
            "https"
        } else {
            "http"
        }
        .to_string();
        let country_name = if country.trim().is_empty() {
            "Custom".to_string()
        } else {
            country.trim().to_string()
        };
        let mirror = Mirror {
            url: format!("{base}/"),
            country: country_name,
            country_code: String::new(),
            protocol,
            speed: None,
            availability_latency: None,
            last_sync: None,
            enabled: true,
            ipv4: true,
            ipv6: false,
            completion_pct: None,
            score: None,
            duration_avg: None,
            duration_stddev: None,
        };
        self.mirrors.push(mirror.clone());
        Ok(mirror)
    }

    pub fn add_iran_mirrors(&mut self) -> usize {
        let mut added = 0;
        for mirror_url in IRANIAN_MIRRORS {
            let url = mirror_url.replace("$repo/os/$arch", "");
            let normalized = url.trim_end_matches('/');
            if self
                .mirrors
                .iter()
                .any(|m| m.url.trim_end_matches('/') == normalized)
            {
                continue;
            }
            let protocol = if mirror_url.starts_with("https") {
                "https"
            } else {
                "http"
            };
            self.mirrors.push(Mirror {
                url,
                country: "IRAN".to_string(),
                country_code: "IR".to_string(),
                protocol: protocol.to_string(),
                speed: None,
                availability_latency: None,
                last_sync: None,
                enabled: true,
                ipv4: true,
                ipv6: false,
                completion_pct: None,
                score: None,
                duration_avg: None,
                duration_stddev: None,
            });
            added += 1;
        }
        added
    }

    pub fn sort_by(&mut self, mode: SortMode) {
        match mode {
            SortMode::Speed => self.sort_by_speed(),
            SortMode::Health => self.sort_by_score(),
            SortMode::Country => self.sort_by_country(),
            SortMode::Age => self.sort_by_age(),
            SortMode::Reliability => self.sort_by_reliability(),
        }
    }

    pub fn sort_by_speed(&mut self) {
        self.mirrors.sort_by(|a, b| match (a.speed, b.speed) {
            (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
    }

    pub fn sort_by_score(&mut self) {
        self.mirrors.sort_by(|a, b| match (a.score, b.score) {
            (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
    }

    pub fn sort_by_reliability(&mut self) {
        self.mirrors.sort_by(|a, b| {
            let cp_a = a.completion_pct.unwrap_or(0.0);
            let cp_b = b.completion_pct.unwrap_or(0.0);
            let std_a = a.duration_stddev.unwrap_or(999.0);
            let std_b = b.duration_stddev.unwrap_or(999.0);

            cp_b.partial_cmp(&cp_a)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    std_a
                        .partial_cmp(&std_b)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
    }

    pub fn auto_optimize(&mut self) -> Vec<Mirror> {
        self.auto_optimize_with_count(5)
    }

    pub fn auto_optimize_with_count(&mut self, max_count: usize) -> Vec<Mirror> {
        let max_count = max_count.max(1);
        let mut indices: Vec<usize> = (0..self.mirrors.len()).collect();
        indices.sort_by(|&i, &j| {
            let a = &self.mirrors[i];
            let b = &self.mirrors[j];
            match (a.score, b.score) {
                (Some(sa), Some(sb)) => sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => match (a.duration_avg, b.duration_avg) {
                    (Some(da), Some(db)) => {
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    }
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                },
            }
        });

        let mut selected_indices = std::collections::HashSet::new();
        let mut seen_countries = std::collections::HashSet::new();

        for idx in indices {
            let m = &self.mirrors[idx];
            if !seen_countries.contains(&m.country) {
                seen_countries.insert(m.country.clone());
                selected_indices.insert(idx);
                if selected_indices.len() >= max_count {
                    break;
                }
            }
        }

        let mut selected_mirrors = Vec::new();
        for (idx, m) in self.mirrors.iter_mut().enumerate() {
            if selected_indices.contains(&idx) {
                m.enabled = true;
                selected_mirrors.push(m.clone());
            } else {
                m.enabled = false;
            }
        }

        selected_mirrors
    }

    pub fn sort_by_country(&mut self) {
        self.mirrors.sort_by(|a, b| a.country.cmp(&b.country));
    }

    pub fn sort_by_age(&mut self) {
        self.mirrors
            .sort_by(|a, b| match (&a.last_sync, &b.last_sync) {
                (Some(a), Some(b)) => b.cmp(a),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            });
    }

    pub fn read_current_mirrorlist() -> String {
        std::fs::read_to_string(MIRRORLIST_FILE).unwrap_or_default()
    }

    /// Parses enabled `Server = ...` lines from `/etc/pacman.d/mirrorlist`.
    /// Fast, offline, and gives users their real active mirrors immediately.
    pub fn load_active_mirrorlist_entries() -> Vec<Mirror> {
        let content = Self::read_current_mirrorlist();
        content
            .lines()
            .filter_map(|line| {
                let trimmed = line.trim();
                let url_raw = trimmed.strip_prefix("Server =")?.trim();
                let base = url_raw
                    .trim_end_matches("/$repo/os/$arch")
                    .trim_end_matches("$repo/os/$arch")
                    .to_string();
                if base.is_empty() {
                    return None;
                }
                let protocol = if base.starts_with("https://") {
                    "https"
                } else {
                    "http"
                }
                .to_string();
                Some(Mirror {
                    url: base,
                    country: "Active".to_string(),
                    country_code: String::new(),
                    protocol,
                    speed: None,
                    availability_latency: None,
                    last_sync: None,
                    enabled: true,
                    ipv4: true,
                    ipv6: false,
                    completion_pct: None,
                    score: None,
                    duration_avg: None,
                    duration_stddev: None,
                })
            })
            .collect()
    }

    /// Keeps only the top `max` mirrors ranked by Arch health score.
    pub fn limit_top_by_score(&mut self, max: usize) {
        if self.mirrors.len() <= max {
            return;
        }
        self.sort_by_score();
        self.mirrors.truncate(max);
    }

    pub fn save_mirrorlist(&self) -> Result<(), String> {
        if MIRRORLIST_FILE != "/etc/pacman.d/mirrorlist" {
            return Err("Refusing to write: unexpected mirrorlist path".to_string());
        }

        let enabled_count = self.mirrors.iter().filter(|m| m.enabled).count();
        if enabled_count == 0 {
            return Err(
                "Refusing to save an empty mirrorlist: no mirrors are enabled. Run 'refresh' and 'best-setup' first, or use --force."
                    .to_string(),
            );
        }

        let content = self.generate_mirrorlist_content();
        crate::helper_client::HelperClient::save_mirrorlist(&content)
    }

    pub fn generate_mirrorlist_content(&self) -> String {
        let mut s = String::new();
        s.push_str("##\n## Parch Linux repository mirrorlist\n");
        s.push_str("## Generated by mirrorman\n##\n\n");

        let enabled_count = self.mirrors.iter().filter(|m| m.enabled).count();
        s.push_str(&format!("## {enabled_count} enabled mirror(s)\n\n"));

        for mirror in &self.mirrors {
            if mirror.enabled {
                let url = format!("{}/$repo/os/$arch", mirror.url.trim_end_matches('/'));
                s.push_str(&format!("Server = {url}\n"));
            }
        }

        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mirror_sorting_by_score() {
        let mut mgr = MirrorManager::new();
        mgr.mirrors = vec![
            Mirror {
                url: "http://mirror1.org/".to_string(),
                country: "Germany".to_string(),
                country_code: "DE".to_string(),
                protocol: "https".to_string(),
                speed: Some(150.0),
                availability_latency: None,
                last_sync: None,
                enabled: true,
                ipv4: true,
                ipv6: false,
                completion_pct: Some(1.0),
                score: Some(2.5),
                duration_avg: None,
                duration_stddev: None,
            },
            Mirror {
                url: "http://mirror2.org/".to_string(),
                country: "France".to_string(),
                country_code: "FR".to_string(),
                protocol: "https".to_string(),
                speed: Some(100.0),
                availability_latency: None,
                last_sync: None,
                enabled: true,
                ipv4: true,
                ipv6: false,
                completion_pct: Some(1.0),
                score: Some(1.1),
                duration_avg: None,
                duration_stddev: None,
            },
        ];

        mgr.sort_by_score();
        assert_eq!(mgr.mirrors[0].score, Some(1.1));
        assert_eq!(mgr.mirrors[1].score, Some(2.5));
    }

    #[test]
    fn test_auto_optimize_country_diversity() {
        let mut mgr = MirrorManager::new();
        mgr.mirrors = vec![
            Mirror {
                url: "http://m1.de/".to_string(),
                country: "Germany".to_string(),
                country_code: "DE".to_string(),
                protocol: "https".to_string(),
                speed: Some(50.0),
                availability_latency: None,
                last_sync: None,
                enabled: false,
                ipv4: true,
                ipv6: false,
                completion_pct: Some(1.0),
                score: Some(1.0),
                duration_avg: None,
                duration_stddev: None,
            },
            Mirror {
                url: "http://m2.de/".to_string(),
                country: "Germany".to_string(),
                country_code: "DE".to_string(),
                protocol: "https".to_string(),
                speed: Some(60.0),
                availability_latency: None,
                last_sync: None,
                enabled: false,
                ipv4: true,
                ipv6: false,
                completion_pct: Some(1.0),
                score: Some(1.2),
                duration_avg: None,
                duration_stddev: None,
            },
            Mirror {
                url: "http://m1.fr/".to_string(),
                country: "France".to_string(),
                country_code: "FR".to_string(),
                protocol: "https".to_string(),
                speed: Some(70.0),
                availability_latency: None,
                last_sync: None,
                enabled: false,
                ipv4: true,
                ipv6: false,
                completion_pct: Some(1.0),
                score: Some(1.1),
                duration_avg: None,
                duration_stddev: None,
            },
        ];

        let selected = mgr.auto_optimize();
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].country, "Germany");
        assert_eq!(selected[1].country, "France");
    }

    #[test]
    fn test_generate_mirrorlist_content() {
        let mut mgr = MirrorManager::new();
        mgr.mirrors = vec![Mirror {
            url: "https://arch.mirror.org/".to_string(),
            country: "Germany".to_string(),
            country_code: "DE".to_string(),
            protocol: "https".to_string(),
            speed: Some(10.0),
            availability_latency: None,
            last_sync: None,
            enabled: true,
            ipv4: true,
            ipv6: false,
            completion_pct: Some(1.0),
            score: Some(1.0),
            duration_avg: None,
            duration_stddev: None,
        }];

        let content = mgr.generate_mirrorlist_content();
        assert!(content.contains("Server = https://arch.mirror.org/$repo/os/$arch"));
    }

    #[test]
    fn test_speed_test_url_has_slash() {
        assert_eq!(
            speed_test_url("https://mirror.aarnet.edu.au/pub/archlinux/"),
            "https://mirror.aarnet.edu.au/pub/archlinux/core/os/x86_64/core.db"
        );
        assert_eq!(
            speed_test_url("https://mirror.mobinhost.com/archlinux"),
            "https://mirror.mobinhost.com/archlinux/core/os/x86_64/core.db"
        );
    }

    #[test]
    fn test_availability_url_probes_lastsync() {
        assert_eq!(
            availability_url("https://mirror.aarnet.edu.au/pub/archlinux/"),
            "https://mirror.aarnet.edu.au/pub/archlinux/lastsync"
        );
    }

    #[test]
    fn test_country_selected_empty_means_all() {
        let none: Vec<String> = vec![];
        assert!(country_selected(&none, "Germany"));
        assert!(country_selected(&none, "AnyCountry"));
    }

    #[test]
    fn test_country_selected_multi() {
        let selected = vec!["Germany".to_string(), "France".to_string()];
        assert!(country_selected(&selected, "Germany"));
        assert!(country_selected(&selected, "France"));
        assert!(!country_selected(&selected, "Italy"));
        assert!(!country_selected(&selected, ""));
    }

    #[test]
    fn test_status_cache_roundtrip() {
        let tmp =
            std::env::temp_dir().join(format!("mirrorman-status-test-{}", std::process::id()));
        std::env::set_var("MIRRORMAN_STATUS_CACHE", &tmp);

        let cache = StatusCache {
            cached_at: Utc::now(),
            etag: Some("test-etag-123".to_string()),
            last_modified: Some("Wed, 21 Oct 2026 07:28:00 GMT".to_string()),
            raw_json: r#"{"urls":[]}"#.to_string(),
        };

        save_status_cache(&cache);
        let loaded = load_status_cache().expect("cache should load");
        assert_eq!(loaded.etag, Some("test-etag-123".to_string()));
        assert_eq!(loaded.raw_json, r#"{"urls":[]}"#);

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_add_iran_mirrors_deduplicates() {
        let mut mgr = MirrorManager::new();
        let first = mgr.add_iran_mirrors();
        let second = mgr.add_iran_mirrors();
        assert_eq!(first, 3);
        assert_eq!(second, 0);
        assert_eq!(mgr.mirrors.len(), 3);
    }

    #[test]
    fn test_sort_mode_roundtrip_and_dispatch() {
        for idx in 0..5 {
            let mode = SortMode::from_index(idx);
            assert_eq!(mode.to_index(), idx);
        }
        let mut mgr = MirrorManager::new();
        mgr.mirrors = vec![
            Mirror {
                url: "https://b.example/".to_string(),
                country: "Germany".to_string(),
                country_code: "DE".to_string(),
                protocol: "https".to_string(),
                speed: Some(200.0),
                availability_latency: None,
                last_sync: None,
                enabled: true,
                ipv4: true,
                ipv6: false,
                completion_pct: Some(0.9),
                score: Some(1.0),
                duration_avg: None,
                duration_stddev: None,
            },
            Mirror {
                url: "https://a.example/".to_string(),
                country: "Austria".to_string(),
                country_code: "AT".to_string(),
                protocol: "https".to_string(),
                speed: Some(50.0),
                availability_latency: None,
                last_sync: None,
                enabled: true,
                ipv4: true,
                ipv6: false,
                completion_pct: Some(1.0),
                score: Some(5.0),
                duration_avg: None,
                duration_stddev: None,
            },
        ];
        mgr.sort_by(SortMode::Health);
        assert_eq!(mgr.mirrors[0].url, "https://b.example/");
        mgr.sort_by(SortMode::Speed);
        assert_eq!(mgr.mirrors[0].url, "https://a.example/");
        mgr.sort_by(SortMode::Country);
        assert_eq!(mgr.mirrors[0].country, "Austria");
    }
}
