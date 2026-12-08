//! Whether a Linux or macOS firewall may drop guests' first packets, and what to do about it.
//!
//! Purpose: the Windows check in `firewall.rs` has twins here (#186). A host behind a firewall
//! that drops unasked inbound UDP looks, to a guest, exactly like a host that is not there.
//! - Linux, ufw: `/etc/ufw/ufw.conf` and `/etc/default/ufw` are readable without root; the
//!   rules file is not, so an enabled ufw that drops by default is reported as "may block".
//! - Linux, firewalld: `firewall-cmd --state` and `--list-all` answer without root. A zone
//!   whose target is ACCEPT, or whose ports cover the call's, lets guests in.
//! - macOS: `socketfilterfw` reports the Application Firewall, Block all incoming, and
//!   whether this app is blocked, permitted or not yet asked about.
//!
//! Invariants:
//! - Nothing here changes a firewall. Each needs root, and Veil never runs `sudo`: the person
//!   gets the exact command or setting instead ([`guide`]).
//! - The parsers are pure and tested on sample output; only `check` touches the system.
//! - No answer (a tool missing or failing) means no warning, as before this check existed.
//!
//! shortcut: plain nftables or iptables rules need root to read, so they are not checked, and
//! firewalld's default zone stands in for the zone of the interface calls use. Read the active
//! zone per interface if hosts with several zones report false warnings.

use std::ops::RangeInclusive;

/// Linux's default range for a port the system picks (`ip_local_port_range`), used when the
/// call port is not fixed.
const ANY_PORT: RangeInclusive<u16> = 32768..=60999;

/// What may stop guests, by firewall.
#[allow(dead_code, reason = "each system builds only its own firewall's variants")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocker {
    /// ufw is on and drops unasked inbound traffic; its rules cannot be read without root.
    Ufw,
    /// firewalld's zone does not let the call's ports in.
    Firewalld { zone: String },
    /// macOS: Block all incoming connections is on.
    MacBlockAll,
    /// macOS: Veil is set to block incoming connections.
    MacBlocked,
    /// macOS: the firewall is on and has not been asked about Veil yet; it will ask.
    MacWillAsk,
}

/// The UDP ports a host uses: the call port and its two helpers above it (`engine/host.rs`
/// `next_port`), or the system's own range when the call port is not fixed.
pub fn needed(port: u16) -> RangeInclusive<u16> {
    match port {
        0 => ANY_PORT,
        p => p..=p.saturating_add(2),
    }
}

/// ufw drops guests' first packets: it is enabled and its default inbound policy is not
/// ACCEPT (ufw's own default is DROP).
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux only"))]
pub fn ufw_blocks(conf: &str, defaults: &str) -> bool {
    let value = |text: &str, key: &str| {
        // The last setting wins, as in a shell file.
        text.lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim().trim_matches('"').to_ascii_uppercase())
    };
    let enabled = value(conf, "ENABLED").as_deref() == Some("YES");
    enabled && value(defaults, "DEFAULT_INPUT_POLICY").as_deref() != Some("ACCEPT")
}

/// Reads `firewall-cmd --list-all`: the zone's name, and whether it lets UDP `needed` in.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux only"))]
pub fn firewalld_allows(list_all: &str, needed: &RangeInclusive<u16>) -> (String, bool) {
    let mut lines = list_all.lines();
    let zone = lines
        .next()
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or("public")
        .to_string();
    let field = |name: &str| {
        list_all
            .lines()
            .find_map(|l| l.trim().strip_prefix(name)?.strip_prefix(':').map(str::trim))
            .unwrap_or("")
    };
    if field("target").eq_ignore_ascii_case("ACCEPT") {
        return (zone, true);
    }
    let covers = field("ports").split_whitespace().any(|entry| {
        let Some(range) = entry.strip_suffix("/udp") else {
            return false;
        };
        let (from, to) = range.split_once('-').unwrap_or((range, range));
        match (from.parse::<u16>(), to.parse::<u16>()) {
            (Ok(from), Ok(to)) => from <= *needed.start() && *needed.end() <= to,
            _ => false,
        }
    });
    (zone, covers)
}

/// Reads the three `socketfilterfw` answers. `None` when the firewall is off or Veil is
/// permitted. Wording differs between macOS versions, so only stable words are matched.
#[cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "macOS only"))]
pub fn mac_blocker(global: &str, block_all: &str, app: &str) -> Option<Blocker> {
    let (global, block_all, app) = (
        global.to_ascii_lowercase(),
        block_all.to_ascii_lowercase(),
        app.to_ascii_lowercase(),
    );
    if !global.contains("enabled") || global.contains("disabled") {
        return None;
    }
    if block_all.contains("block all") && !block_all.contains("disabled") {
        return Some(Blocker::MacBlockAll);
    }
    if app.contains("blocked") && !app.contains("not blocked") {
        Some(Blocker::MacBlocked)
    } else if app.contains("permitted") || app.contains("allowed") || app.contains("not blocked") {
        None
    } else {
        Some(Blocker::MacWillAsk)
    }
}

/// The short note for the pre-join screen and the tooltip that says what to do.
pub fn guide(blocker: &Blocker, port: u16) -> (&'static str, String) {
    let range = needed(port);
    let (from, to) = (range.start(), range.end());
    let fixed_first = "Set a fixed port in Settings > Connection first, so there is one small range to allow.";
    match blocker {
        Blocker::Ufw => (
            "Your firewall may block guests",
            if port == 0 {
                format!("ufw is on and drops calls Veil did not start. {fixed_first} Then run: sudo ufw allow PORT:PORT+2/udp")
            } else {
                format!("ufw is on and drops calls Veil did not start. To let guests in, run: sudo ufw allow {from}:{to}/udp")
            },
        ),
        Blocker::Firewalld { zone } => (
            "Your firewall may block guests",
            if port == 0 {
                format!("firewalld's {zone} zone does not let calls in. {fixed_first} Then run: sudo firewall-cmd --zone={zone} --add-port=PORT-PORT+2/udp --permanent && sudo firewall-cmd --reload")
            } else {
                format!("firewalld's {zone} zone does not let calls in. To let guests in, run: sudo firewall-cmd --zone={zone} --add-port={from}-{to}/udp --permanent && sudo firewall-cmd --reload")
            },
        ),
        Blocker::MacBlockAll => (
            "Your Mac blocks all incoming calls",
            String::from("Turn off Block all incoming connections in System Settings > Network > Firewall > Options, or guests cannot reach you."),
        ),
        Blocker::MacBlocked => (
            "Your Mac's firewall blocks Veil",
            String::from("In System Settings > Network > Firewall > Options, set Veil to Allow incoming connections."),
        ),
        Blocker::MacWillAsk => (
            "Allow Veil when your Mac asks",
            String::from("Your Mac's firewall is on. When it asks whether Veil may accept incoming connections, choose Allow, or guests cannot reach you."),
        ),
    }
}

/// Asks this system's firewall. `None`: nothing found that blocks, or no way to tell.
#[cfg(target_os = "linux")]
pub fn check(port: u16) -> Option<Blocker> {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    if ufw_blocks(&read("/etc/ufw/ufw.conf"), &read("/etc/default/ufw")) {
        return Some(Blocker::Ufw);
    }
    let running = run("firewall-cmd", &["--state"])?;
    if running.trim() != "running" {
        return None;
    }
    let (zone, allows) = firewalld_allows(&run("firewall-cmd", &["--list-all"])?, &needed(port));
    (!allows).then_some(Blocker::Firewalld { zone })
}

#[cfg(target_os = "macos")]
pub fn check(_port: u16) -> Option<Blocker> {
    const TOOL: &str = "/usr/libexec/ApplicationFirewall/socketfilterfw";
    let global = run(TOOL, &["--getglobalstate"])?;
    let block_all = run(TOOL, &["--getblockall"]).unwrap_or_default();
    let exe = std::env::current_exe().ok()?;
    // The firewall lists an app by its bundle, `Veil.app`, when Veil runs from one.
    let app = exe
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .unwrap_or(exe.as_path())
        .to_string_lossy()
        .into_owned();
    let listed = run(TOOL, &["--getappblocked", &app]).unwrap_or_default();
    mac_blocker(&global, &block_all, &listed)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn check(_port: u16) -> Option<Blocker> {
    None
}

/// A tool's standard output, or `None` if it cannot run or fails.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn run(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_port_needs_it_and_its_two_helpers() {
        assert_eq!(needed(7710), 7710..=7712);
        assert_eq!(needed(65535), 65535..=65535);
        assert_eq!(needed(0), ANY_PORT);
    }

    #[test]
    fn ufw_blocks_only_when_enabled_and_dropping() {
        let on = "# comment\nENABLED=yes\nLOGLEVEL=low\n";
        let drop = "DEFAULT_INPUT_POLICY=\"DROP\"\nDEFAULT_OUTPUT_POLICY=\"ACCEPT\"\n";
        assert!(ufw_blocks(on, drop));
        assert!(ufw_blocks(on, ""), "ufw's own default drops");
        assert!(!ufw_blocks(on, "DEFAULT_INPUT_POLICY=\"ACCEPT\"\n"));
        assert!(!ufw_blocks("ENABLED=no\n", drop));
        assert!(!ufw_blocks("", drop), "not installed");
    }

    const WORKSTATION: &str = "FedoraWorkstation (default, active)\n  target: default\n  \
        interfaces: wlp2s0\n  services: dhcpv6-client mdns samba-client ssh\n  \
        ports: 1025-65535/udp 1025-65535/tcp\n  protocols: \n";
    const PUBLIC: &str = "public (active)\n  target: default\n  services: ssh dhcpv6-client\n  \
        ports: 7710/udp 7711/tcp\n";

    #[test]
    fn firewalld_lets_in_what_its_zone_ports_cover() {
        assert_eq!(
            firewalld_allows(WORKSTATION, &needed(0)),
            ("FedoraWorkstation".into(), true)
        );
        assert!(firewalld_allows(WORKSTATION, &needed(7710)).1);
        assert!(!firewalld_allows(PUBLIC, &needed(7710)).1, "7711-7712/udp are missing");
        assert!(!firewalld_allows(PUBLIC, &needed(0)).1);
        let open = "trusted (active)\n  target: ACCEPT\n  ports: \n";
        assert_eq!(firewalld_allows(open, &needed(0)), ("trusted".into(), true));
        assert!(firewalld_allows("work\n  ports: 7700-7800/udp\n", &needed(7710)).1);
    }

    #[test]
    fn the_mac_firewall_is_read_across_versions() {
        let on = "Firewall is enabled. (State = 1)\n";
        let off = "Firewall is disabled. (State = 0)\n";
        let all_off = "Firewall has block all state set to disabled.\n";
        assert_eq!(mac_blocker(off, "Block all ENABLED!", "blocked"), None);
        assert_eq!(mac_blocker(on, "Block all ENABLED!", ""), Some(Blocker::MacBlockAll));
        assert_eq!(
            mac_blocker(on, "Firewall is set to block all non-essential incoming connections", ""),
            Some(Blocker::MacBlockAll)
        );
        assert_eq!(mac_blocker(on, "Block all DISABLED!", ""), Some(Blocker::MacWillAsk));
        let blocked = "The application /Applications/Veil.app is blocked from incoming connections.";
        assert_eq!(mac_blocker(on, all_off, blocked), Some(Blocker::MacBlocked));
        let fine = "The application /Applications/Veil.app is permitted to receive incoming connections.";
        assert_eq!(mac_blocker(on, all_off, fine), None);
    }

    #[test]
    fn the_guide_names_the_exact_ports() {
        let (_, tip) = guide(&Blocker::Ufw, 7710);
        assert!(tip.contains("sudo ufw allow 7710:7712/udp"), "{tip}");
        let (_, tip) = guide(&Blocker::Firewalld { zone: "public".into() }, 7710);
        assert!(tip.contains("--zone=public --add-port=7710-7712/udp"), "{tip}");
        let (_, tip) = guide(&Blocker::Ufw, 0);
        assert!(tip.contains("fixed port"), "{tip}");
    }
}
