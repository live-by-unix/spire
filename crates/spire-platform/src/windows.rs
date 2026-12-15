//! Windows DNS management via `netsh` and DNS client API enumeration.
//!
//! Requires the service to run elevated (LocalSystem). We enumerate
//! interfaces via `netsh interface ipv4 show interfaces`, capture DNS via
//! `netsh interface ip show dns`, apply via `netsh interface ip set dns
//! servers=static`, and restore via `set dnsservers=dhcp` or static.

use crate::state::{DnsState, InterfaceDns};
use spire_core::error::{SpireError, SpireResult};
use std::process::Command;

fn run(args: &[&str]) -> SpireResult<String> {
    let out = Command::new("netsh")
        .args(args)
        .output()
        .map_err(|e| SpireError::Platform(format!("netsh: {e}")))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    // netsh returns 0 even on some errors; check output for "The following command was not found" etc.
    if !out.status.success() || stdout.contains("The following command was not found") {
        return Err(SpireError::Platform(format!(
            "netsh {} failed: {}",
            args.join(" "),
            stderr.trim()
        )));
    }
    Ok(stdout)
}

/// Enumerate IPv4 interface names via `netsh interface ipv4 show interfaces`.
fn interfaces() -> SpireResult<Vec<String>> {
    let out = run(&["interface", "ipv4", "show", "interfaces"])?;
    let mut names = Vec::new();
    for line in out.lines().skip(3) {
        // Columns: Idx Met MTU State Name
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 5 {
            // Name may contain spaces — take everything after the 4th field.
            let name = line
                .splitn(5, char::is_whitespace)
                .nth(4)
                .unwrap_or("")
                .trim();
            if !name.is_empty() {
                names.push(name.to_string());
            }
        }
    }
    Ok(names)
}

/// Get DNS servers for an interface via `netsh interface ip show dns`.
fn dns_for(iface: &str) -> SpireResult<(Vec<String>, bool)> {
    let out = run(&["interface", "ip", "show", "dns", iface])?;
    let mut servers = Vec::new();
    let mut dhcp = false;
    for line in out.lines() {
        let l = line.trim();
        if l.starts_with("DNS Servers") || l.starts_with("DNS servers") {
            // "DNS Servers . . . . . . . . . . : 192.168.1.1"
            if let Some((_, rhs)) = l.split_once(':') {
                for tok in rhs.split_whitespace() {
                    if tok.parse::<std::net::IpAddr>().is_ok() {
                        servers.push(tok.to_string());
                    }
                }
            }
        } else if l.contains("DHCP") && l.contains("Enabled") {
            dhcp = true;
        }
    }
    // If no static DNS listed, it's DHCP.
    if servers.is_empty() {
        dhcp = true;
    }
    Ok((servers, dhcp))
}

pub fn capture() -> SpireResult<Vec<InterfaceDns>> {
    let mut out = Vec::new();
    for name in interfaces()? {
        let (servers, dhcp) = dns_for(&name)?;
        if servers.iter().any(|s| s.starts_with("127.")) {
            continue; // already a local resolver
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
    for name in interfaces()? {
        if let Ok((servers, _)) = dns_for(&name) {
            if servers.iter().any(|s| s.starts_with("127.")) {
                continue;
            }
        }
        // Set static DNS; also set on the interface's "ip" context.
        run(&["interface", "ip", "set", "dns", &name, "static", dns_server])?;
    }
    Ok(())
}

pub fn restore(state: &DnsState) -> SpireResult<()> {
    for iface in &state.interfaces {
        if iface.dhcp || iface.servers.is_empty() {
            run(&["interface", "ip", "set", "dns", &iface.interface, "dhcp"])?;
        } else {
            // Set primary, then add secondaries.
            run(&[
                "interface",
                "ip",
                "set",
                "dns",
                &iface.interface,
                "static",
                &iface.servers[0],
            ])?;
            for extra in iface.servers.iter().skip(1) {
                run(&["interface", "ip", "add", "dns", &iface.interface, extra])?;
            }
        }
    }
    Ok(())
}

pub fn reset_to_dhcp() -> SpireResult<()> {
    for name in interfaces()? {
        let _ = run(&["interface", "ip", "set", "dns", &name, "dhcp"]);
    }
    Ok(())
}
