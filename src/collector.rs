//! Background collectors: small programs that publish what the router cannot see by
//! itself (the ports of a switch, which machine runs a container). They are
//! configured in `/etc/config/topologifi_collect` and run by `topologifi daemon`:
//!
//! ```text
//! config collector 'switch'
//!         option command '/usr/libexec/topologifi/collectors/tplink-switch 192.168.1.3 ...'
//!         option feed 'remotes'      # or 'nests'
//!         option interval '60'       # seconds
//! ```
//!
//! A collector prints the JSON of its feed on standard output. The answer is
//! checked and stored in `/tmp/topologifi.d/<name>.<feed>`, where `remote` reads it.
//! A collector that fails or prints rubbish leaves the last good answer in place
//! until it is too old to be believed.

use crate::json;
use crate::sources;
use crate::uci;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

pub const CONFIG: &str = "/etc/config/topologifi_collect";
pub const DIR: &str = "/tmp/topologifi.d";
const MIN_INTERVAL: u64 = 5;
const DEFAULT_INTERVAL: u64 = 60;
const DEFAULT_TIMEOUT: u64 = 30;
/// An answer older than this many intervals is dropped: the device is not there any more.
pub const STALE_INTERVALS: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Remotes,
    Nests,
}

impl Feed {
    pub fn extension(self) -> &'static str {
        match self {
            Feed::Remotes => "remotes",
            Feed::Nests => "nests",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Feed::Remotes => "devices",
            Feed::Nests => "nests",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Job {
    pub name: String,
    pub command: String,
    pub feed: Feed,
    pub interval: Duration,
    pub timeout: Duration,
}

/// The enabled collectors of a config file.
pub fn jobs(text: &str) -> Vec<Job> {
    uci::parse(text)
        .iter()
        .filter(|s| s.kind == "collector")
        .filter(|s| !matches!(s.get("enabled"), Some("0" | "false" | "no" | "off")))
        .filter_map(|s| {
            let command = s.get("command")?.trim();
            // The name becomes a file name.
            let name: String = s.name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
            if command.is_empty() || name.is_empty() {
                return None;
            }
            let feed = match s.get("feed").unwrap_or("remotes") {
                "remotes" => Feed::Remotes,
                "nests" => Feed::Nests,
                _ => return None,
            };
            let seconds =
                |key: &str, default: u64| s.get(key).and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(default);
            Some(Job {
                name,
                command: command.to_string(),
                feed,
                interval: Duration::from_secs(seconds("interval", DEFAULT_INTERVAL).max(MIN_INTERVAL)),
                timeout: Duration::from_secs(seconds("timeout", DEFAULT_TIMEOUT).max(1)),
            })
        })
        .collect()
}

/// An answer is kept only if it parses and has the list the feed is about.
pub fn valid(feed: Feed, answer: &str) -> bool {
    json::parse(answer).is_some_and(|blob| blob.get(feed.key()).is_some())
}

fn path(job: &Job) -> String {
    format!("{DIR}/{}.{}", job.name, job.feed.extension())
}

/// Runs a job once and stores its answer. True if a good answer was stored.
pub fn run(job: &Job) -> bool {
    let answer = sources::run("/bin/sh", &["-c", &job.command], job.timeout);
    if !valid(job.feed, &answer) {
        return false;
    }
    let _ = fs::create_dir_all(DIR);
    let target = path(job);
    let temporary = format!("{target}.{}", std::process::id());
    if fs::write(&temporary, &answer).and_then(|()| fs::rename(&temporary, &target)).is_err() {
        let _ = fs::remove_file(&temporary);
        return false;
    }
    true
}

/// The stored answers of one kind of feed that are still fresh.
pub fn answers(feed: Feed) -> Vec<String> {
    let Ok(entries) = fs::read_dir(DIR) else { return Vec::new() };
    let mut found = Vec::new();
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some(feed.extension()))
        .collect();
    paths.sort();
    // Missing or unreadable configuration: take every answer there is, ageless.
    let limits: Vec<Job> = jobs(&fs::read_to_string(CONFIG).unwrap_or_default());
    for p in paths {
        let name = p.file_stem().and_then(|n| n.to_str()).unwrap_or_default();
        let limit = limits.iter().find(|j| j.name == name).map(|j| j.interval * STALE_INTERVALS as u32);
        if let Some(limit) = limit {
            if age(&p).is_some_and(|a| a > limit) {
                continue;
            }
        }
        if let Ok(text) = fs::read_to_string(&p) {
            found.push(text);
        }
    }
    found
}

fn age(p: &Path) -> Option<Duration> {
    fs::metadata(p).and_then(|m| m.modified()).ok()?.elapsed().ok()
}

/// Every enabled collector once, in order; for `topologifi collect` and for tests by hand.
pub fn once() -> Vec<(String, bool)> {
    jobs(&fs::read_to_string(CONFIG).unwrap_or_default()).iter().map(|j| (j.name.clone(), run(j))).collect()
}

/// The service: runs each collector when its interval is up, re-reading the
/// configuration all the time so that a change needs no restart.
pub fn daemon() -> ! {
    let mut last: Vec<(String, Instant)> = Vec::new();
    loop {
        let list = jobs(&fs::read_to_string(CONFIG).unwrap_or_default());
        last.retain(|(name, _)| list.iter().any(|j| &j.name == name));
        for job in &list {
            let due = last.iter().find(|(n, _)| n == &job.name).is_none_or(|(_, t)| t.elapsed() >= job.interval);
            if due {
                run(job);
                last.retain(|(n, _)| n != &job.name);
                last.push((job.name.clone(), Instant::now()));
            }
        }
        std::thread::sleep(Duration::from_secs(MIN_INTERVAL));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_are_read_with_defaults_and_limits() {
        let text = "config collector 'sw'\n\toption command 'echo hi'\n\toption interval '1'\n\n\
                    config collector 'pve'\n\toption command 'x'\n\toption feed 'nests'\n\toption timeout '9'\n\n\
                    config collector 'off'\n\toption command 'x'\n\toption enabled '0'\n\n\
                    config collector 'bad'\n\toption command 'x'\n\toption feed 'other'\n\n\
                    config collector 'nocmd'\n\n\
                    config device\n\toption mac 'aa:bb:cc:dd:ee:ff'\n";
        let list = jobs(text);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "sw");
        assert_eq!(list[0].feed, Feed::Remotes);
        assert_eq!(list[0].interval, Duration::from_secs(MIN_INTERVAL));
        assert_eq!(list[1].feed, Feed::Nests);
        assert_eq!(list[1].interval, Duration::from_secs(DEFAULT_INTERVAL));
        assert_eq!(list[1].timeout, Duration::from_secs(9));
    }

    #[test]
    fn names_cannot_climb_out_of_the_directory() {
        let list = jobs("config collector '../../etc/x'\n\toption command 'true'\n");
        assert_eq!(list[0].name, "etcx");
    }

    #[test]
    fn answers_are_checked_against_their_feed() {
        assert!(valid(Feed::Remotes, "{\"devices\":[]}"));
        assert!(!valid(Feed::Remotes, "{\"nests\":[]}"));
        assert!(valid(Feed::Nests, "{\"nests\":[]}"));
        assert!(!valid(Feed::Nests, "not json"));
        assert!(!valid(Feed::Nests, ""));
    }
}
