//! Whether a Linux or macOS firewall may drop guests' first packets, and what to do about it.
//!
//! Purpose: the Windows check in `firewall.rs` has twins here (#186). A host behind a firewall
//! that drops unasked inbound UDP looks, to a guest, exactly like a host that is not there.
//! - Linux, ufw: `/etc/ufw/ufw.conf` and `/etc/default/ufw` say whether ufw drops by default.
//!   Its rules, `/etc/ufw/user.rules`, are read where the system lets anyone read them (Arch
//!   does; Debian and Ubuntu need root). Unread rules, or rules Veil sets aside (one address
//!   or interface), give a softer "may block" warning
//!   that allows for ports already opened.
//! - Linux, firewalld: `firewall-cmd --state` and `--list-all` answer without root. A zone
//!   whose target is ACCEPT, or whose ports together cover the call's, lets guests in.
//! - macOS: `socketfilterfw` reports the Application Firewall, Block all incoming, and whether
//!   this app is blocked. An answer it does not recognise gives no warning.
//!
//! Invariants:
//! - Nothing here changes a firewall. Each needs root, and Veil never runs `sudo`: the person
//!   gets the exact command or setting instead ([`guide`]), with the command apart so it can
//!   be copied.
//! - The ports checked match `engine/host.rs` `next_port`: the call port P, then P+1 for the
//!   host's own rendezvous and P+2 for its own forwarder when it runs them ([`Ports`]). With
//!   no fixed port, the system's own range, and the advice is to fix a port.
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
    /// ufw is on and drops unasked inbound traffic. `sure`: its rules were read and no allow
    /// rule names the call's ports; otherwise they could not be read, or a rule Veil set aside
    /// may let guests in.
    Ufw { sure: bool },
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

/// The ports a host's call uses: the call port (0: any free one) and how many of the host's
/// own helpers follow it (`engine/host.rs`): 2 with its own rendezvous and forwarder, 1 with
/// its own rendezvous and a forwarder from Settings, 0 with a rendezvous from Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ports {
    pub call: u16,
    pub helpers: u16,
}

impl Ports {
    /// The ports for a host whose Settings name a rendezvous and a forwarder, or not.
    pub fn for_host(call: u16, rendezvous_set: bool, forwarder_set: bool) -> Self {
        let helpers = match (rendezvous_set, forwarder_set) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => 2,
        };
        Self { call, helpers }
    }
}

/// The call port and its helpers, when the call port is fixed. `None` means any free port.
///
/// shortcut: a helper past 65535 takes any free port (`next_port` gives 0), which no range
/// can name, so the range stops at 65535; upgrade if `next_port` ever wraps instead.
pub fn fixed(ports: Ports) -> Option<RangeInclusive<u16>> {
    (ports.call != 0).then(|| ports.call..=ports.call.saturating_add(ports.helpers))
}

/// The UDP ports a host uses: [`fixed`], or the system's own range.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code, reason = "Linux only"))]
pub fn needed(ports: Ports) -> RangeInclusive<u16> {
    fixed(ports).unwrap_or(ANY_PORT)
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

/// What ufw's rules say about the call's ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UfwRules {
    /// Rules that apply everywhere let every needed port in.
    Allow,
    /// Not enough, but a rule Veil set aside (one address, one interface, some sources)
    /// names a needed port, so it may still let guests in.
    Maybe,
    /// No allow rule names a needed port.
    Block,
}

/// Reads ufw's `user.rules`. ufw writes each rule as a comment line,
/// `### tuple ### allow udp 7710:7712 0.0.0.0/0 any 0.0.0.0/0 in`: action (with `_log` or
/// `_log-all` when logged), protocol, destination port, destination, source port, source,
/// then (for an app profile) two names, then the direction (`in`, or `in_<interface>`), then
/// ` comment=<hex>` when the rule has a comment (ufw's `backend_iptables.py`).
///
/// Veil cannot tell which address or interface guests arrive on, so only a rule for any
/// destination on every interface counts as allowing: one for `127.0.0.1` or `in_lo` lets
/// no guest in, and one for `in_wlan0` may or may not.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux only"))]
pub fn ufw_rules(rules: &str, needed: &RangeInclusive<u16>) -> UfwRules {
    let any = |addr: &str| matches!(addr, "0.0.0.0/0" | "::/0");
    let (mut everywhere, mut scoped) = (Vec::new(), Vec::new());
    for line in rules.lines() {
        let Some(tuple) = line.strip_prefix("### tuple ###") else {
            continue;
        };
        let tuple = tuple.split_once(" comment=").map_or(tuple, |(rule, _)| rule);
        let f: Vec<&str> = tuple.split_whitespace().collect();
        let (Some(action), Some(proto), Some(dport), Some(dst), Some(sport), Some(src), Some(dir)) = (
            f.first(),
            f.get(1),
            f.get(2),
            f.get(3),
            f.get(4),
            f.get(5),
            f.last(),
        ) else {
            continue;
        };
        let action = action.split_once("_log").map_or(*action, |(a, _)| a);
        if !matches!(action, "allow" | "limit") || !matches!(*proto, "udp" | "any") {
            continue;
        }
        let unrestricted = any(*src) && *sport == "any" && any(*dst) && *dir == "in";
        let list = if unrestricted { &mut everywhere } else { &mut scoped };
        list.extend(ports(dport));
    }
    let mentions = |r: &RangeInclusive<u16>| r.start() <= needed.end() && needed.start() <= r.end();
    if covers(everywhere.iter().cloned(), needed) {
        UfwRules::Allow
    } else if everywhere.iter().chain(&scoped).any(mentions) {
        UfwRules::Maybe
    } else {
        UfwRules::Block
    }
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
///
/// `--getappblocked` repeats the app's `path`, so only the words after it are read: a path
/// such as `~/blocked/Veil.app` must not read as blocked.
pub fn mac_blocker(global: &str, block_all: &str, answer: &str, path: &str) -> Option<Blocker> {
    let answer = answer.rsplit_once(path).map_or(answer, |(_, after)| after);
    let (global, block_all, app) = (
        global.to_ascii_lowercase(),
        block_all.to_ascii_lowercase(),
        answer.to_ascii_lowercase(),
    );
    if !global.contains("enabled") || global.contains("disabled") {
        return None;
    }
    if block_all.contains("block all") && !block_all.contains("disabled") {
        return Some(Blocker::MacBlockAll);
    }
    (app.contains("blocked") && !app.contains("not blocked")).then_some(Blocker::MacBlocked)
}

/// What to show for `blocker` when the host uses `ports`.
pub fn guide(blocker: &Blocker, ports: Ports) -> Guide {
    const FIX_A_PORT: &str = "Set a fixed port in Settings > Connection, so there is one small \
                              range to allow, and Veil will give you the command.";
    let range = fixed(ports);
    match blocker {
        Blocker::Ufw { sure } => {
            let why = if *sure {
                "ufw is on, and its rules do not let calls in."
            } else {
                "ufw is on and drops calls Veil did not start, unless you have already allowed \
                 Veil's ports."
            };
            Guide {
                note: if *sure {
                    "Your firewall blocks guests"
                } else {
                    "Your firewall may block guests"
                },
                text: match &range {
                    Some(r) => format!("{why} To let guests in, allow {} with the command below.", udp(r)),
                    None => format!("{why} {FIX_A_PORT}"),
                },
                command: range.map(|r| match r.start() == r.end() {
                    true => format!("sudo ufw allow {}/udp", r.start()),
                    false => format!("sudo ufw allow {}:{}/udp", r.start(), r.end()),
                }),
            }
        }
        Blocker::Firewalld { zone } => Guide {
            note: "Your firewall may block guests",
            text: match &range {
                Some(r) => format!(
                    "firewalld's {zone} zone does not list {}, unless a service or rule \
                     already allows it. To let guests in, run the command below.",
                    udp(r)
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

/// "UDP port P" or "UDP ports P to Q", for the guide.
fn udp(r: &RangeInclusive<u16>) -> String {
    if r.start() == r.end() {
        format!("UDP port {}", r.start())
    } else {
        format!("UDP ports {} to {}", r.start(), r.end())
    }
}

/// Asks this system's firewall. `None`: nothing found that blocks, or no way to tell.
#[cfg(target_os = "linux")]
pub fn check(ports: Ports) -> Option<Blocker> {
    let read = |path: &str| std::fs::read_to_string(path).ok();
    let needed = needed(ports);
    if ufw_blocks(
        &read("/etc/ufw/ufw.conf").unwrap_or_default(),
        &read("/etc/default/ufw").unwrap_or_default(),
    ) {
        return match read("/etc/ufw/user.rules").map(|rules| ufw_rules(&rules, &needed)) {
            Some(UfwRules::Allow) => None,
            Some(UfwRules::Block) => Some(Blocker::Ufw { sure: true }),
            Some(UfwRules::Maybe) | None => Some(Blocker::Ufw { sure: false }),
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
pub fn check(_ports: Ports) -> Option<Blocker> {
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
    mac_blocker(&global, &block_all, &listed, &app)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn check(_ports: Ports) -> Option<Blocker> {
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
mod tests;
