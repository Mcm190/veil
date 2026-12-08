//! This machine's default IPv6 router: where a PCP pinhole request goes.
//!
//! Purpose: the IPv6 twin of `gateway.rs`. The default IPv6 router is usually named by its
//! link-local address (`fe80::...`), which can be dialled only with the interface it is on,
//! so each answer carries that interface's index as the scope. Read from each OS's own tool:
//! - Linux: `/proc/net/ipv6_route`, and `/sys/class/net/<name>/ifindex` for the index.
//! - Windows: `route print -6 ::/0`, whose first column is the interface index.
//! - macOS and other BSDs: `/sbin/route -n get -inet6 default` names the router and its interface,
//!   and `/sbin/ifconfig <interface>` gives that interface's index as `scopeid` (#186).
//!
//! Invariants:
//! - The parsers are pure and tested on sample output; only `find` touches the system.
//! - Only a unicast router address is returned: never loopback, multicast, unspecified or
//!   IPv4-mapped.
//! - When several default routes exist, the lowest metric wins.

use std::net::{Ipv6Addr, SocketAddrV6};

/// The default IPv6 router at `port`, if the system reports one.
pub async fn find(port: u16) -> Option<SocketAddrV6> {
    let (ip, scope) = tokio::task::spawn_blocking(sys).await.ok()??;
    usable(ip).then(|| SocketAddrV6::new(ip, port, 0, scope))
}

fn usable(ip: Ipv6Addr) -> bool {
    !(ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() || ip.to_ipv4_mapped().is_some())
}

#[cfg(target_os = "linux")]
fn sys() -> Option<(Ipv6Addr, u32)> {
    let text = std::fs::read_to_string("/proc/net/ipv6_route").ok()?;
    let (ip, device) = parse_proc_ipv6_route(&text)?;
    let index = std::fs::read_to_string(format!("/sys/class/net/{device}/ifindex")).ok()?;
    Some((ip, index.trim().parse().ok()?))
}

#[cfg(windows)]
fn sys() -> Option<(Ipv6Addr, u32)> {
    use std::os::windows::process::CommandExt;
    /// No console window flashes up while the call starts.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("route")
        .args(["print", "-6", "::/0"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    parse_route_print6(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
fn sys() -> Option<(Ipv6Addr, u32)> {
    let run = |program: &str, args: &[&str]| {
        let out = std::process::Command::new(program).args(args).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let (ip, interface) = parse_route_get6(&run("/sbin/route", &["-n", "get", "-inet6", "default"])?)?;
    // Only a link-local router needs the interface's index to be dialled.
    if !ip.is_unicast_link_local() {
        return Some((ip, 0));
    }
    let scope = parse_scopeid(&run("/sbin/ifconfig", &[interface.as_str()])?)?;
    Some((ip, scope))
}

#[cfg(any(target_os = "android", not(any(unix, windows))))]
fn sys() -> Option<(Ipv6Addr, u32)> {
    None
}

/// macOS `route -n get -inet6 default`: the `gateway:` line (`fe80::1%en0`, the scope after
/// `%`) and the `interface:` line. Returns the router and the interface it is on.
#[cfg_attr(
    not(all(unix, not(any(target_os = "linux", target_os = "android")))),
    allow(dead_code, reason = "macOS and BSD only")
)]
fn parse_route_get6(text: &str) -> Option<(Ipv6Addr, String)> {
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(name)?.strip_prefix(':').map(str::trim))
    };
    let gateway = field("gateway")?;
    let (ip, scope) = gateway.split_once('%').unwrap_or((gateway, ""));
    let interface = field("interface")
        .filter(|i| !i.is_empty())
        .unwrap_or(scope)
        .to_string();
    // No interface named anywhere: `ifconfig ""` would only fail.
    if interface.is_empty() {
        return None;
    }
    Some((ip.parse().ok()?, interface))
}

/// macOS `ifconfig <interface>`: the hexadecimal `scopeid` on its link-local `inet6` line.
#[cfg_attr(
    not(all(unix, not(any(target_os = "linux", target_os = "android")))),
    allow(dead_code, reason = "macOS and BSD only")
)]
fn parse_scopeid(text: &str) -> Option<u32> {
    text.lines()
        .filter(|l| l.trim_start().starts_with("inet6 fe80"))
        .find_map(|l| {
            let mut words = l.split_whitespace();
            words.find(|w| *w == "scopeid")?;
            u32::from_str_radix(words.next()?.trim_start_matches("0x"), 16).ok()
        })
}

/// Linux `/proc/net/ipv6_route`: rows of destination, its prefix length, source, its prefix
/// length, next hop, metric, use count, reference count, flags and device, all hexadecimal
/// but the device. The default route has an all-zero destination of length 0, a next hop,
/// and the gateway flag (`0x2`). Returns the next hop and the device name.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux only"))]
fn parse_proc_ipv6_route(text: &str) -> Option<(Ipv6Addr, String)> {
    const RTF_GATEWAY: u32 = 0x2;
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            let [dest, len, _, _, hop, metric, _, _, flags, device] = f.as_slice() else {
                return None;
            };
            let flags = u32::from_str_radix(flags, 16).ok()?;
            if u128::from_str_radix(dest, 16).ok()? != 0
                || *len != "00"
                || flags & RTF_GATEWAY == 0
            {
                return None;
            }
            let hop = Ipv6Addr::from(u128::from_str_radix(hop, 16).ok()?);
            let metric = u32::from_str_radix(metric, 16).ok()?;
            (!hop.is_unspecified()).then(|| (metric, hop, (*device).to_string()))
        })
        .min_by_key(|(metric, ..)| *metric)
        .map(|(_, hop, device)| (hop, device))
}

/// Windows `route print -6 ::/0`: under "Active Routes", rows `IF METRIC ::/0 GATEWAY`. A long
/// gateway may wrap onto the next line on its own. "On-link" rows have no router.
#[cfg_attr(not(windows), allow(dead_code, reason = "Windows only"))]
fn parse_route_print6(text: &str) -> Option<(Ipv6Addr, u32)> {
    let mut best: Option<(u32, Ipv6Addr, u32)> = None;
    let mut active = false;
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with("Active Routes") {
            active = true;
            continue;
        }
        if line.starts_with("Persistent Routes") {
            break;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if !active || f.get(2) != Some(&"::/0") {
            continue;
        }
        let gateway = match f.get(3) {
            Some(g) => (*g).to_string(),
            None => match lines.peek() {
                Some(next) if next.split_whitespace().count() == 1 => {
                    lines.next().map(|n| n.trim().to_string()).unwrap_or_default()
                }
                _ => continue,
            },
        };
        let (Ok(index), Ok(metric), Ok(ip)) = (
            f[0].parse::<u32>(),
            f[1].parse::<u32>(),
            gateway.parse::<Ipv6Addr>(),
        ) else {
            continue;
        };
        if best.is_none_or(|(m, ..)| metric < m) {
            best = Some((metric, ip, index));
        }
    }
    best.map(|(_, ip, index)| (ip, index))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn linux_default_route_with_lowest_metric() {
        let text = "\
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe80000000000000dad8e5fffe3c2cbc 00000400 00000001 00000000 00000003 wlan0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000064 00000001 00000000 00000003 eth0
2a0023c5123456000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0
00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200 lo
";
        assert_eq!(
            parse_proc_ipv6_route(text),
            Some(("fe80::1".parse().unwrap(), "eth0".to_string()))
        );
        assert_eq!(parse_proc_ipv6_route(""), None);
    }

    #[test]
    fn windows_default_route_with_lowest_metric() {
        let text = "\
===========================================================================
IPv6 Route Table
===========================================================================
Active Routes:
 If Metric Network Destination      Gateway
 34    500 ::/0                     On-link
 20    286 ::/0                     fe80::dad8:e5ff:fe3c:2cbc
 12     25 ::/0
                                    fe80::1
  1    331 ::1/128                  On-link
===========================================================================
Persistent Routes:
 20    100 ::/0                     fe80::99
";
        assert_eq!(parse_route_print6(text), Some(("fe80::1".parse().unwrap(), 12)));
        let one = "Active Routes:\n 20    286 ::/0                     fe80::dad8:e5ff:fe3c:2cbc\n";
        assert_eq!(
            parse_route_print6(one),
            Some(("fe80::dad8:e5ff:fe3c:2cbc".parse().unwrap(), 20))
        );
        assert_eq!(parse_route_print6("Active Routes:\n 34 500 ::/0 On-link\n"), None);
    }

    #[test]
    fn macos_default_route_and_its_scope() {
        let route = "   route to: ::\ndestination: ::\n       mask: default\n    gateway: \
                     fe80::1c2a:b3ff:fe4d:5e6f%en0\n  interface: en0\n      flags: <UP,GATEWAY,DONE>\n";
        assert_eq!(
            parse_route_get6(route),
            Some(("fe80::1c2a:b3ff:fe4d:5e6f".parse().unwrap(), "en0".to_string()))
        );
        assert_eq!(parse_route_get6("    gateway: fe80::1%en1\n").unwrap().1, "en1");
        assert_eq!(parse_route_get6("route: writing to routing socket: not in table\n"), None);
        assert_eq!(parse_route_get6("    gateway: fe80::1\n"), None, "no interface named");
        let ifconfig = "en0: flags=8863<UP,BROADCAST,SMART,RUNNING> mtu 1500\n\
                        \tinet6 fe80::1c2a:b3ff:fe4d:5e6f%en0 prefixlen 64 secured scopeid 0xb \n\
                        \tinet6 2a00:23c5:1234:5600::7 prefixlen 64 autoconf secured \n\
                        \tinet 192.168.1.20 netmask 0xffffff00 broadcast 192.168.1.255\n";
        assert_eq!(parse_scopeid(ifconfig), Some(11));
        assert_eq!(parse_scopeid("en0: flags=8863<UP>\n"), None);
    }

    #[test]
    fn only_router_addresses_are_used() {
        assert!(usable("fe80::1".parse().unwrap()));
        assert!(usable("fd00::1".parse().unwrap()));
        assert!(usable("2a00:23c5::1".parse().unwrap()));
        assert!(!usable("::1".parse().unwrap()));
        assert!(!usable("ff02::1".parse().unwrap()));
        assert!(!usable("::ffff:192.168.1.1".parse().unwrap()));
    }
}
