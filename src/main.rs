use std::io::{Read, Write};
use std::process::ExitCode;
use topologifi::tree::Options;
use topologifi::{alias, collect, render, rpc, sources};

/// Arguments are a handful of node ids and option names, or the MACs of every
/// device the list of recognised ones can hold.
const ARGUMENT_LIMIT: u64 = 16 * 1024;

fn arguments() -> String {
    let mut input = Vec::new();
    let _ = std::io::stdin().take(ARGUMENT_LIMIT).read_to_end(&mut input);
    String::from_utf8_lossy(&input).into_owned()
}

fn failure(error: std::io::Error) -> String {
    format!("{{\"error\":{}}}", rpc::quote(&error.to_string()))
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let answer = match words.as_slice() {
        ["list"] => rpc::SIGNATURE.to_string(),
        // Started by `render` and left to run on its own.
        ["provider"] => {
            sources::refresh_provider();
            return ExitCode::SUCCESS;
        }
        // The background collectors, run by the init script.
        ["daemon"] => topologifi::collector::daemon(),
        // Every collector once, for trying a configuration by hand.
        ["collect"] => {
            let results = topologifi::collector::once();
            for (name, ok) in &results {
                println!("{name}: {}", if *ok { "ok" } else { "failed" });
            }
            if results.is_empty() {
                println!("no collectors configured in {}", topologifi::collector::CONFIG);
            }
            return if results.iter().all(|r| r.1) { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        ["call", "render"] => {
            let options = rpc::options(&arguments());
            match collect::snapshot(&options) {
                Ok(snapshot) => rpc::answer(&render(&snapshot, &options)),
                Err(error) => failure(error),
            }
        }
        ["call", "alias"] => {
            let members = rpc::string_members(&arguments());
            let value = |key: &str| members.get(key).map_or("", String::as_str);
            match alias::save(value("mac"), value("name"), value("icon"), members.get("parent").map(String::as_str)) {
                Ok(()) => "{\"saved\":true}".to_string(),
                Err(error) => failure(error),
            }
        }
        ["call", "known"] => {
            let members = rpc::string_members(&arguments());
            match alias::confirm(members.get("macs").map_or("", String::as_str)) {
                Ok(()) => "{\"saved\":true}".to_string(),
                Err(error) => failure(error),
            }
        }
        // For a bug report: what the router says about its sockets.
        ["links"] => match collect::snapshot(&Options::default()) {
            Ok(snapshot) => {
                let mut sockets: Vec<_> = snapshot.links.iter().filter(|l| l.physical).collect();
                sockets.sort_by(|a, b| a.name.cmp(&b.name));
                sockets
                    .iter()
                    .map(|l| format!("{} up={} speed={:?} peer={:?}", l.name, l.up, l.speed_mbps, l.peer_mbps))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            Err(error) => failure(error),
        },
        _ => {
            eprintln!("usage: topologifi list | call render|alias|known | links  (rpcd plugin)");
            return ExitCode::from(2);
        }
    };
    // rpcd may close the pipe early; that is not worth a panic.
    match writeln!(std::io::stdout(), "{answer}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
