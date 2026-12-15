//! Linux DNS management via `resolvectl` (systemd-resolved) with
//! NetworkManager (`nmcli`) fallback.
//!
//! Strategy: enumerate links via `resolvectl status --no-pager`, capture
//! current DNS per link, apply `resolvectl dns <link> 127.0.0.1`, restore
//! captured values or `resolvectl revert <link>`.

use crate::state::{DnsState, InterfaceDns};
use spire_core::error::{SpireError, SpireResult};
use std::process::Command;

fn run(cmd: &str, args: &[&str]) -> SpireResult<String> {
    let out = Command::new(cmd)
        .args(args)
        .output()
        .map_err(|e| SpireError::Platform(format!("{cmd}: {e}")))?;
    if !out.status.success() {
        return Err(SpireError::Platform(format!(
            "{cmd} {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn have(cmd: &str) -> bool {
    Command::new("which")
        .arg(cmd)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Enumerate link names and their DNS via `resolvectl status`.
fn links() -> SpireResult<Vec<(String, Vec<String>, bool)>> {
    if !have("resolvectl") {
        return Err(SpireError::Platform(
            "resolvectl not found; systemd-resolved required (or NetworkManager)".into(),
        ));
    }
    let out = run("resolvectl", &["status", "--no-pager"])?;
    let mut links = Vec::new();
    let mut current: Option<String> = None;
    let mut servers: Vec<String> = Vec::new();
    let mut dns_line_seen = false;

    let flush = |name: &mut Option<String>,
                 servers: &mut Vec<String>,
                 dns_line_seen: &mut bool,
                 links: &mut Vec<(String, Vec<String>, bool)>| {
        if let Some(n) = name.take() {
            links.push((n, std::mem::take(servers), *dns_line_seen));
        }
        *dns_line_seen = false;
    };

    for line in out.lines() {
        // Link sections start with non-indented lines like "Link 2 (eth0)".
        if !line.starts_with(' ') && !line.starts_with('\t') {
            if line.starts_with("Link") {
                flush(&mut current, &mut servers, &mut dns_line_seen, &mut links);
                // Extract name in parens.
                if let (Some(a), Some(b)) = (line.find('('), line.rfind(')')) {
                    if a < b {
                        current = Some(line[a + 1..b].to_string());
                    }
                }
            } else {
                flush(&mut current, &mut servers, &mut dns_line_seen, &mut links);
            }
            continue;
        }
        let t = line.trim();
        if t.starts_with("DNS Servers:") {
            dns_line_seen = true;
            if let Some((_, rhs)) = t.split_once(':') {
                for tok in rhs.split_whitespace() {
                    if tok.parse::<std::net::IpAddr>().is_ok() {
                        servers.push(tok.to_string());
                    }
                }
            }
        }
    }
    flush(&mut current, &mut servers, &mut dns_line_seen, &mut links);
    Ok(links)
}

pub fn capture() -> SpireResult<Vec<InterfaceDns>> {
    let mut out = Vec::new();
    for (name, servers, has_dns_line) in links()? {
        let dhcp = servers.is_empty() || !has_dns_line;
        if servers.iter().any(|s| s.starts_with("127.")) {
            continue;
        }
        out.push(InterfaceDns {
            interface: name,
            servers,
            dhcp,
        });
    }
    Ok(out)
}

pub fn apply(dns_server: &str) -> SpireResult<()> {
    for (name, servers, _) in links()? {
        if servers.iter().any(|s| s.starts_with("127.")) {
            continue;
        }
        run("resolvectl", &["dns", &name, dns_server])?;
    }
    Ok(())
}

pub fn restore(state: &DnsState) -> SpireResult<()> {
    for iface in &state.interfaces {
        if iface.dhcp || iface.servers.is_empty() {
            // Revert to DHCP/whatever was there before.
            let _ = run("resolvectl", &["revert", &iface.interface]);
        } else {
            let args: Vec<&str> = std::iter::once("dns")
                .chain(std::iter::once(iface.interface.as_str()))
                .chain(iface.servers.iter().map(|s| s.as_str()))
                .collect();
            run("resolvectl", &args)?;
        }
    }
    Ok(())
}

pub fn reset_to_dhcp() -> SpireResult<()> {
    if let Ok(list) = links() {
        for (name, _, _) in list {
            let _ = run("resolvectl", &["revert", &name]);
        }
    }
    Ok(())
}
