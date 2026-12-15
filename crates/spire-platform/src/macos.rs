//! macOS DNS management via `networksetup`.
//!
//! Spire runs as root (LaunchDaemon), so `networksetup -setdnsservers`
//! works without per-command authorization. We enumerate hardware ports
//! to find active network services, capture their DNS, and set/restore
//! them individually. Services that already point at 127.0.0.1 (e.g. a
//! local resolver like dnsmasq or another Spire instance) are skipped.

use crate::state::{DnsState, InterfaceDns};
use spire_core::error::{SpireError, SpireResult};
use std::process::Command;

fn run(args: &[&str]) -> SpireResult<String> {
    let out = Command::new("networksetup")
        .args(args)
        .output()
        .map_err(|e| SpireError::Platform(format!("networksetup: {e}")))?;
    if !out.status.success() {
        return Err(SpireError::Platform(format!(
            "networksetup {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// List active network service names (e.g. "Wi-Fi", "USB 10/100/1000 LAN").
fn services() -> SpireResult<Vec<String>> {
    let out = run(&["-listallnetworkservices"])?;
    let mut svcs = Vec::new();
    for line in out.lines().skip(1) {
        // First line is a header; disabled services are prefixed with '*'.
        let line = line.trim();
        if line.is_empty() || line.starts_with('*') {
            continue;
        }
        svcs.push(line.to_string());
    }
    Ok(svcs)
}

fn dns_servers(service: &str) -> SpireResult<Vec<String>> {
    let out = run(&["-getdnsservers", service])?;
    let mut servers = Vec::new();
    for line in out.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with("There aren't any DNS") || l.starts_with("Error") {
            continue;
        }
        servers.push(l.to_string());
    }
    Ok(servers)
}

pub fn capture() -> SpireResult<Vec<InterfaceDns>> {
    let mut out = Vec::new();
    for svc in services()? {
        // Skip services that already use a local resolver (127.x) — we must
        // not capture Spire's own setting as "original".
        let servers = dns_servers(&svc)?;
        let dhcp = servers.is_empty();
        if servers.iter().any(|s| s.starts_with("127.")) {
            continue;
        }
        out.push(InterfaceDns {
            interface: svc,
            servers,
            dhcp,
        });
    }
    Ok(out)
}

pub fn apply(dns_server: &str) -> SpireResult<()> {
    for svc in services()? {
        // Only apply to services not already pointing at a local resolver.
        if let Ok(servers) = dns_servers(&svc) {
            if servers.iter().any(|s| s.starts_with("127.")) {
                continue;
            }
        }
        run(&["-setdnsservers", &svc, dns_server])?;
    }
    Ok(())
}

pub fn restore(state: &DnsState) -> SpireResult<()> {
    for iface in &state.interfaces {
        if iface.dhcp || iface.servers.is_empty() {
            // Empty = revert to DHCP.
            run(&["-setdnsservers", &iface.interface, "empty"])?;
        } else {
            let mut args = vec!["-setdnsservers", iface.interface.as_str()];
            for s in &iface.servers {
                args.push(s.as_str());
            }
            run(&args)?;
        }
    }
    Ok(())
}

pub fn reset_to_dhcp() -> SpireResult<()> {
    for svc in services()? {
        let _ = run(&["-setdnsservers", &svc, "empty"]);
    }
    Ok(())
}
