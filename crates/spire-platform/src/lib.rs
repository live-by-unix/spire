//! Platform integration: capture/apply/restore system DNS configuration
//! and manage the background service per OS.
//!
//! Design: before Spire touches DNS it snapshots the current per-interface
//! resolver configuration to `dns_state.json` in the Spire data directory.
//! Restoring writes those values back. Spire only ever sets DNS servers to
//! `127.0.0.1` (its own listener); it never deletes unrelated settings.

use spire_core::error::SpireResult;
use std::path::{Path, PathBuf};

pub mod state;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

pub use state::{DnsState, InterfaceDns};

/// DNS servers Spire installs: its own loopback listener.
pub const SPIRE_DNS: &str = "127.0.0.1";

/// Apply protection: capture current DNS (if not already captured) and point
/// resolvers at Spire.
pub fn enable(state_path: &Path) -> SpireResult<()> {
    let state = DnsState::load(state_path)?;
    if !state.captured {
        let captured = capture()?;
        state.save_captured(captured, state_path)?;
    }
    apply(SPIRE_DNS)
}

/// Disable protection: restore previously captured DNS.
pub fn disable(state_path: &Path) -> SpireResult<()> {
    let state = DnsState::load(state_path)?;
    if state.captured {
        restore(&state)?;
        state.clear(state_path)?;
    } else {
        // Nothing captured — best effort: reset to DHCP/empty where supported.
        reset_to_dhcp()?;
    }
    Ok(())
}

/// Emergency restore used by uninstallers.
pub fn restore_saved(state_path: &Path) -> SpireResult<()> {
    disable(state_path)
}

/// Capture the current DNS configuration of all managed interfaces.
#[cfg(target_os = "macos")]
pub fn capture() -> SpireResult<Vec<InterfaceDns>> {
    macos::capture()
}
#[cfg(target_os = "windows")]
pub fn capture() -> SpireResult<Vec<InterfaceDns>> {
    windows::capture()
}
#[cfg(target_os = "linux")]
pub fn capture() -> SpireResult<Vec<InterfaceDns>> {
    linux::capture()
}
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn capture() -> SpireResult<Vec<InterfaceDns>> {
    Err(spire_core::error::SpireError::Platform(
        "unsupported OS".into(),
    ))
}

/// Point all managed interfaces at `dns_server`.
#[cfg(target_os = "macos")]
pub fn apply(dns_server: &str) -> SpireResult<()> {
    macos::apply(dns_server)
}
#[cfg(target_os = "windows")]
pub fn apply(dns_server: &str) -> SpireResult<()> {
    windows::apply(dns_server)
}
#[cfg(target_os = "linux")]
pub fn apply(dns_server: &str) -> SpireResult<()> {
    linux::apply(dns_server)
}
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn apply(_dns_server: &str) -> SpireResult<()> {
    Err(spire_core::error::SpireError::Platform(
        "unsupported OS".into(),
    ))
}

/// Restore a previously captured configuration.
#[cfg(target_os = "macos")]
pub fn restore(state: &DnsState) -> SpireResult<()> {
    macos::restore(state)
}
#[cfg(target_os = "windows")]
pub fn restore(state: &DnsState) -> SpireResult<()> {
    windows::restore(state)
}
#[cfg(target_os = "linux")]
pub fn restore(state: &DnsState) -> SpireResult<()> {
    linux::restore(state)
}
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn restore(_state: &DnsState) -> SpireResult<()> {
    Err(spire_core::error::SpireError::Platform(
        "unsupported OS".into(),
    ))
}

/// Reset DNS to DHCP-provided values where the platform supports it.
#[cfg(target_os = "macos")]
pub fn reset_to_dhcp() -> SpireResult<()> {
    macos::reset_to_dhcp()
}
#[cfg(target_os = "windows")]
pub fn reset_to_dhcp() -> SpireResult<()> {
    windows::reset_to_dhcp()
}
#[cfg(target_os = "linux")]
pub fn reset_to_dhcp() -> SpireResult<()> {
    linux::reset_to_dhcp()
}
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn reset_to_dhcp() -> SpireResult<()> {
    Err(spire_core::error::SpireError::Platform(
        "unsupported OS".into(),
    ))
}

/// Service lifecycle helpers (install/uninstall/start/stop) are in the
/// service binary; the platform crates expose only DNS manipulation here.
pub fn spire_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/Library/Application Support/Spire")
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("C:/ProgramData"))
            .join("Spire")
    }
    #[cfg(target_os = "linux")]
    {
        PathBuf::from("/var/lib/spire")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        dirs_fallback()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn dirs_fallback() -> PathBuf {
    std::env::var("HOME")
        .map(|h| PathBuf::from(h).join(".spire"))
        .unwrap_or_else(|_| PathBuf::from(".spire"))
}
