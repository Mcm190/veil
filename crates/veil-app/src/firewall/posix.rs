//! Whether a Linux or macOS firewall may drop guests' first packets, and what to do about it.
//!
//! Purpose: the Windows check in `firewall.rs` has twins here (#186). A host behind a firewall
//! that drops unasked inbound UDP looks, to a guest, exactly like a host that is not there.
//! - Linux, ufw: `/etc/ufw/ufw.conf` and `/etc/default/ufw` say whether ufw drops by default.
//!   Its rules, `/etc/ufw/user.rules`, are read where the system lets anyone read them (Arch
//!   does; Debian and Ubuntu need root). Unread rules give a softer "may block" warning that
//!   allows for ports already opened.
//! - Linux, firewalld: `firewall-cmd --state` and `--list-all` answer without root. A zone
//!   whose target is ACCEPT, or whose ports together cover the call's, lets guests in.
//! - macOS: `socketfilterfw` reports the Application Firewall, Block all incoming, and whether
//!   this app is blocked. An answer it does not recognise gives no warning.
//!
//! Invariants:
//! - Nothing here changes a firewall. Each needs root, and Veil never runs `sudo`: the person
//!   gets the exact command or setting instead ([`guide`]), with the command apart so it can
//!   be copied.
//! - The ports checked match `engine/host.rs` `next_port`: P, P+1 and P+2 when the call port P
//!   is fixed and P+2 fits; otherwise the system's own range, and the advice is to fix a port.
//! - The parsers are pure and tested on sample output; only `check` touches the system, and
//!   it runs tools by full path.
//! - No answer (a tool missing or failing) means no warning, as before this check existed.
//!
//! shortcut: plain nftables or iptables rules need root to read, so they are not checked;
//! firewalld services and rich rules are not read, and its default zone stands in for the zone
//! of the interface calls use; ufw's IPv6 rules (`user6.rules`) are not read. The warnings say
//! "may" and allow for this. Read them if hosts report false warnings.

use std::ops::RangeInclusive;

/// Linux's default range for a port the system picks (`ip_local_port_range`), used when the
/// call port is not fixed.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code, reason = "Linux only"))]
const ANY_PORT: RangeInclusive<u16> = 32768..=60999;

/// What may stop guests, by firewall.
#[allow(dead_code, reason = "each system builds only its own firewall's variants")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocker {
    /// ufw is on and drops unasked inbound traffic. `rules_read`: its rules were read and do
    /// not allow the call's ports; otherwise they could not be read.
    Ufw { rules_read: bool },
    /// firewalld's zone does not let the call's ports in.
    Firewalld { zone: String },
    /// macOS: Block all incoming connections is on.
    MacBlockAll,
    /// macOS: Veil is set to block incoming connections.
    MacBlocked,
}

/// What the pre-join screen shows for a [`Blocker`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guide {
    /// The short note under the controls.
    pub note: &'static str,
    /// What is wrong and what to do, for its tooltip.
    pub text: String,
    /// A command to copy and run, when there is one.
    pub command: Option<String>,
}

/// The call port and its two helpers (`engine/host.rs` `next_port`), when the call port is
/// fixed and the helpers fit below 65536. `None` means any free port.
pub fn fixed(port: u16) -> Option<RangeInclusive<u16>> {
    (port != 0).then_some(())?;
    port.checked_add(2).map(|top| port..=top)
}

/// The UDP ports a host uses: [`fixed`], or the system's own range.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code, reason = "Linux only"))]
pub fn needed(port: u16) -> RangeInclusive<u16> {
    fixed(port).unwrap_or(ANY_PORT)
}

/// Whether `entries` together allow every port in `needed`.
fn covers(entries: impl IntoIterator<Item = RangeInclusive<u16>>, needed: &RangeInclusive<u16>) -> bool {
    let mut entries: Vec<_> = entries.into_iter().filter(|r| !r.is_empty()).collect();
    entries.sort_by_key(|r| *r.start());
    // The first port not yet known to be allowed.
    let mut next = u32::from(*needed.start());
    for r in entries {
        if u32::from(*r.start()) > next {
            break;
        }
        next = next.max(u32::from(*r.end()) + 1);
    }
    next > u32::from(*needed.end())
}

/// A port list as ufw and firewalld write it: `7710`, `7710:7712` or `7710-7712`, and for ufw
/// several joined by commas. `any` is every port.
fn ports(spec: &str) -> Vec<RangeInclusive<u16>> {
    if spec == "any" {
        return Vec::from([0..=u16::MAX; 1]);
    }
    spec.split(',')
        .filter_map(|part| {
            let (from, to) = part
                .split_once(':')
                .or_else(|| part.split_once('-'))
                .unwrap_or((part, part));
            Some(from.parse().ok()?..=to.parse().ok()?)
        })
        .collect()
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

/// Reads ufw's `user.rules`: whether its rules let UDP `needed` in from anywhere. ufw writes
/// each rule as a comment line, `### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in`:
/// action, protocol, destination port, destination, source port, source, then (for an app
/// profile) two names, then the direction (`in`, or `in_<interface>`).
///
/// Veil cannot tell which address or interface guests arrive on, so only a rule for any
/// destination on every interface counts: one for `127.0.0.1` or `in_lo` lets no guest in.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux only"))]
pub fn ufw_rules_allow(rules: &str, needed: &RangeInclusive<u16>) -> bool {
    let any = |addr: &str| matches!(addr, "0.0.0.0/0" | "::/0");
    let allowed = rules.lines().filter_map(|line| {
        let f: Vec<&str> = line.strip_prefix("### tuple ###")?.split_whitespace().collect();
        let (action, proto, dport, dst) = (*f.first()?, *f.get(1)?, *f.get(2)?, *f.get(3)?);
        let (sport, src, dir) = (*f.get(4)?, *f.get(5)?, *f.last()?);
        let unrestricted = any(src) && sport == "any" && any(dst) && dir == "in";
        (matches!(action, "allow" | "limit") && matches!(proto, "udp" | "any") && unrestricted)
            .then(|| ports(dport))
    });
    covers(allowed.flatten(), needed)
}

/// Reads `firewall-cmd --list-all`: the zone's name, and whether it lets UDP `needed` in.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux only"))]
pub fn firewalld_allows(list_all: &str, needed: &RangeInclusive<u16>) -> (String, bool) {
    let zone = list_all
        .lines()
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
    let udp = field("ports")
        .split_whitespace()
        .filter_map(|entry| entry.strip_suffix("/udp"))
        .flat_map(ports);
    (zone, covers(udp, needed))
}

/// Reads the three `socketfilterfw` answers. A warning only for an answer it recognises:
/// Block all incoming, or this app blocked. Wording differs between macOS versions, so only
/// stable words are matched, and anything else (permitted, not listed yet, a signed app the
/// Mac lets in by itself) gives none.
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
    (app.contains("blocked") && !app.contains("not blocked")).then_some(Blocker::MacBlocked)
}

/// What to show for `blocker` when the call port setting is `port` (0: not fixed).
pub fn guide(blocker: &Blocker, port: u16) -> Guide {
    const FIX_A_PORT: &str = "Set a fixed port in Settings > Connection, so there is one small \
                              range to allow, and Veil will give you the command.";
    let range = fixed(port);
    match blocker {
        Blocker::Ufw { rules_read } => {
            let why = if *rules_read {
                "ufw is on, and its rules do not let calls in."
            } else {
                "ufw is on and drops calls Veil did not start, unless you have already allowed \
                 Veil's ports."
            };
            Guide {
                note: if *rules_read {
                    "Your firewall blocks guests"
                } else {
                    "Your firewall may block guests"
                },
                text: match &range {
                    Some(r) => format!(
                        "{why} To let guests in, allow UDP ports {} to {} with the command below.",
                        r.start(),
                        r.end()
                    ),
                    None => format!("{why} {FIX_A_PORT}"),
                },
                command: range.map(|r| format!("sudo ufw allow {}:{}/udp", r.start(), r.end())),
            }
        }
        Blocker::Firewalld { zone } => Guide {
            note: "Your firewall may block guests",
            text: match &range {
                Some(r) => format!(
                    "firewalld's {zone} zone does not list UDP ports {} to {}, unless a service \
                     or rule already allows them. To let guests in, run the command below.",
                    r.start(),
                    r.end()
                ),
                None => format!("firewalld's {zone} zone does not let calls in. {FIX_A_PORT}"),
            },
            command: range.map(|r| {
                format!(
                    "sudo firewall-cmd --zone={zone} --add-port={}-{}/udp --permanent && sudo firewall-cmd --reload",
                    r.start(),
                    r.end()
                )
            }),
        },
        Blocker::MacBlockAll => Guide {
            note: "Your Mac blocks all incoming calls",
            text: String::from(
                "Turn off Block all incoming connections in System Settings > Network > \
                 Firewall > Options (on macOS 12 and earlier: System Preferences > Security & \
                 Privacy > Firewall > Firewall Options), or guests cannot reach you.",
            ),
            command: None,
        },
        Blocker::MacBlocked => Guide {
            note: "Your Mac's firewall blocks Veil",
            text: String::from(
                "In System Settings > Network > Firewall > Options (on macOS 12 and earlier: \
                 System Preferences > Security & Privacy > Firewall > Firewall Options), set \
                 Veil to Allow incoming connections.",
            ),
            command: None,
        },
    }
}

/// Asks this system's firewall. `None`: nothing found that blocks, or no way to tell.
#[cfg(target_os = "linux")]
pub fn check(port: u16) -> Option<Blocker> {
    let read = |path: &str| std::fs::read_to_string(path).ok();
    let needed = needed(port);
    if ufw_blocks(
        &read("/etc/ufw/ufw.conf").unwrap_or_default(),
        &read("/etc/default/ufw").unwrap_or_default(),
    ) {
        return match read("/etc/ufw/user.rules") {
            Some(rules) if ufw_rules_allow(&rules, &needed) => None,
            Some(_) => Some(Blocker::Ufw { rules_read: true }),
            None => Some(Blocker::Ufw { rules_read: false }),
        };
    }
    let tool = ["/usr/bin/firewall-cmd", "/bin/firewall-cmd"]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())?;
    if run(tool, &["--state"])?.trim() != "running" {
        return None;
    }
    let (zone, allows) = firewalld_allows(&run(tool, &["--list-all"])?, &needed);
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

/// A tool's standard output, or `None` if it cannot run, fails, or takes longer than
/// [`TOOL_LIMIT`]. `firewall-cmd` waits on D-Bus and polkit, and a wedged one must not leave
/// the check stuck on "Checking" for the rest of the session.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn run(program: &str, args: &[&str]) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    const TOOL_LIMIT: Duration = Duration::from_secs(5);
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    // The answers are a few lines, far below a pipe's buffer, so the tool never waits on us.
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < TOOL_LIMIT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ports_match_the_hosts_own_choice() {
        assert_eq!(needed(7710), 7710..=7712);
        assert_eq!(needed(65533), 65533..=65535);
        // `next_port(65534, 2)` is 0: the forwarder takes any free port, so no range is fixed.
        assert_eq!(fixed(65534), None);
        assert_eq!(needed(65534), ANY_PORT);
        assert_eq!(needed(0), ANY_PORT);
    }

    #[test]
    fn ranges_together_cover_the_needed_ports() {
        let n = 7710..=7712;
        assert!(covers([7710..=7710, 7711..=7711, 7712..=7712], &n));
        assert!(covers([7712..=7720, 7700..=7711], &n));
        assert!(!covers([7710..=7710, 7712..=7712], &n), "7711 missing");
        assert!(!covers([], &n));
        assert!(covers(std::iter::once(0..=u16::MAX), &ANY_PORT));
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

    #[test]
    fn ufw_rules_that_let_the_call_in() {
        let n = needed(7710);
        let ranged = "*filter\n### RULES ###\n\n\
            ### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in\n\
            -A ufw-user-input -p udp --dport 7710:7712 -j ACCEPT\n";
        assert!(ufw_rules_allow(ranged, &n));
        let listed = "### tuple ### allow udp 7710,7711 0.0.0.0/0 any 0.0.0.0/0 in\n\
            ### tuple ### allow any 7712 ::/0 any ::/0 in\n";
        assert!(ufw_rules_allow(listed, &n));
        let one_card = "### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in_wlan0\n";
        assert!(!ufw_rules_allow(one_card, &n), "guests may arrive on another interface");
        let loopback = "### tuple ### allow udp 7710:7712 127.0.0.1 any 0.0.0.0/0 in\n";
        assert!(!ufw_rules_allow(loopback, &n), "no guest reaches 127.0.0.1");
        let lo = "### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in_lo\n";
        assert!(!ufw_rules_allow(lo, &n));
        let ssh = "### tuple ### allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 OpenSSH - in\n";
        assert!(!ufw_rules_allow(ssh, &n));
        let tcp = "### tuple ### allow tcp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in\n";
        assert!(!ufw_rules_allow(tcp, &n));
        let lan_only = "### tuple ### allow udp 7710:7712 0.0.0.0/0 any 192.168.1.0/24 in\n";
        assert!(!ufw_rules_allow(lan_only, &n), "guests come from anywhere");
        let denied = "### tuple ### deny udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in\n";
        assert!(!ufw_rules_allow(denied, &n));
        assert!(!ufw_rules_allow("", &n));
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
        let one_by_one = "public\n  ports: 7710/udp 7711/udp 7712/udp\n";
        assert!(firewalld_allows(one_by_one, &needed(7710)).1);
    }

    #[test]
    fn the_mac_firewall_warns_only_on_answers_it_knows() {
        let on = "Firewall is enabled. (State = 1)\n";
        let off = "Firewall is disabled. (State = 0)\n";
        let all_off = "Firewall has block all state set to disabled.\n";
        assert_eq!(mac_blocker(off, "Block all ENABLED!", "blocked"), None);
        assert_eq!(mac_blocker(on, "Block all ENABLED!", ""), Some(Blocker::MacBlockAll));
        assert_eq!(
            mac_blocker(on, "Firewall is set to block all non-essential incoming connections", ""),
            Some(Blocker::MacBlockAll)
        );
        let blocked = "The application /Applications/Veil.app is blocked from incoming connections.";
        assert_eq!(mac_blocker(on, all_off, blocked), Some(Blocker::MacBlocked));
        let fine = "The application /Applications/Veil.app is permitted to receive incoming connections.";
        assert_eq!(mac_blocker(on, all_off, fine), None);
        assert_eq!(mac_blocker(on, "Block all DISABLED!", ""), None, "not listed yet");
        assert_eq!(mac_blocker(on, all_off, "something new"), None, "unrecognised");
    }

    #[test]
    fn the_guide_names_the_exact_ports_and_no_placeholders() {
        let g = guide(&Blocker::Ufw { rules_read: false }, 7710);
        assert_eq!(g.command.as_deref(), Some("sudo ufw allow 7710:7712/udp"));
        assert!(g.text.contains("unless you have already allowed"), "{}", g.text);
        assert_eq!(guide(&Blocker::Ufw { rules_read: true }, 7710).note, "Your firewall blocks guests");
        let g = guide(&Blocker::Firewalld { zone: "public".into() }, 7710);
        assert!(g.command.unwrap_or_default().contains("--zone=public --add-port=7710-7712/udp"));
        for port in [0, 65534] {
            let g = guide(&Blocker::Ufw { rules_read: false }, port);
            assert_eq!(g.command, None);
            assert!(g.text.contains("fixed port") && !g.text.contains("PORT"), "{}", g.text);
        }
        assert_eq!(guide(&Blocker::MacBlocked, 7710).command, None);
    }
}
