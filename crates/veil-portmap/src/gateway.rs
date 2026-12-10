//! This machine's default IPv4 gateway: the router PCP and NAT-PMP talk to.
//!
//! Purpose: PCP and NAT-PMP requests go to the default gateway on UDP 5351, and UPnP answers
//! are trusted only from it when it is known. The standard library cannot read the routing
//! table, and native calls are kept out of this crate (`unsafe` is forbidden outside
//! `veil-media`), so each OS's own tool is read instead:
//! - Linux: `/proc/net/route`, a file, no process.
//! - Windows: `route print -4 0.0.0.0`, no console window.
//! - macOS and other BSDs: `/sbin/route -n get default`, by full path.
//!
//! It also tells when the default route does not leave through the interface Veil's calls use
//! ([`Found::OffRoute`], #186). Then something else, almost always a full-tunnel VPN, carries
//! this machine's traffic: replies to guests would leave through it, so a port opened on the
//! home router can never work.
//! - Windows: no default route names `local` as its interface. A VPN's own default route is
//!   "On-link" (WireGuard) or split in two halves (OpenVPN), and neither is listed as a gateway.
//! - Linux: `local` lies in none of the subnets on the default route's interface (wg-quick and
//!   Tailscale exit nodes route by policy, so the main table still names the physical router).
//! - macOS: the default route's interface is a tunnel (`utun`, `ipsec`, `ppp`, `tun`, `tap`).
//!
//! Invariants:
//! - The parsers are pure and tested on sample output; only `find` touches the system.
//! - A gateway is returned only if it is a local address (`addr::is_local`).
//! - When several default routes exist, the one on `local` (the interface Veil's calls use)
//!   wins, then the lowest metric.
//! - Off-route is reported only on positive evidence; anything unclear gives the gateway as
//!   before, so a normal network never gets the VPN warning.

use std::net::Ipv4Addr;

use crate::addr;

/// What the routing table says about leaving through the router.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// The default gateway on the call's interface.
    Gateway(Ipv4Addr),
    /// The default route does not leave through the call's interface (a VPN).
    OffRoute,
}

/// The default gateway for traffic from `local`, if the system reports one.
pub async fn find(local: Ipv4Addr) -> Option<Found> {
    let found = tokio::task::spawn_blocking(move || sys(local))
        .await
        .ok()??;
    match found {
        Found::Gateway(ip) => addr::is_local(ip).then_some(found),
        Found::OffRoute => Some(found),
    }
}

#[cfg(target_os = "linux")]
fn sys(local: Ipv4Addr) -> Option<Found> {
    let text = std::fs::read_to_string("/proc/net/route").ok()?;
    parse_proc_route(&text, local)
}

#[cfg(windows)]
fn sys(local: Ipv4Addr) -> Option<Found> {
    use std::os::windows::process::CommandExt;
    /// No console window flashes up while the call starts.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("route")
        .args(["print", "-4", "0.0.0.0"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    parse_route_print(&String::from_utf8_lossy(&output.stdout), local)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn sys(_local: Ipv4Addr) -> Option<Found> {
    let output = std::process::Command::new("/sbin/route")
        .args(["-n", "get", "default"])
        .output()
        .ok()?;
    parse_route_get(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(not(any(unix, windows)))]
fn sys(_local: Ipv4Addr) -> Option<Found> {
    None
}

/// Linux `/proc/net/route`: the default route (destination and mask 0) with the gateway flag,
/// lowest metric first. Addresses are hexadecimal in the kernel's (little-endian) order. The
/// route is off-route when the default route's interface has subnet routes and `local` is in
/// none of them.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "Linux only"))]
fn parse_proc_route(text: &str, local: Ipv4Addr) -> Option<Found> {
    const RTF_GATEWAY: u32 = 0x2;
    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
    let ip = |n: u32| Ipv4Addr::from(n.to_le_bytes());
    let rows: Vec<(&str, u32, u32, u32, u32, u32)> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            let (dest, gateway, flags) =
                (hex(cols.get(1)?)?, hex(cols.get(2)?)?, hex(cols.get(3)?)?);
            let (metric, mask) = (cols.get(6)?.parse::<u32>().ok()?, hex(cols.get(7)?)?);
            Some((*cols.first()?, dest, gateway, flags, metric, mask))
        })
        .collect();
    let (iface, gateway) = rows
        .iter()
        .filter(|r| r.1 == 0 && r.5 == 0 && r.3 & RTF_GATEWAY != 0 && r.2 != 0)
        .min_by_key(|r| r.4)
        .map(|r| (r.0, ip(r.2)))?;
    let local = u32::from(local);
    let mut subnets = rows
        .iter()
        .filter(|r| r.0 == iface && r.5 != 0)
        .map(|r| (u32::from(ip(r.1)), u32::from(ip(r.5))))
        .peekable();
    let has_subnets = subnets.peek().is_some();
    let on_it = subnets.any(|(dest, mask)| local & mask == dest);
    Some(if has_subnets && !on_it {
        Found::OffRoute
    } else {
        Found::Gateway(gateway)
    })
}

/// Windows `route print -4 0.0.0.0`: rows `0.0.0.0 0.0.0.0 GATEWAY INTERFACE METRIC`. Headers
/// are translated on other languages, so only the rows' shape is read. "On-link" rows have
/// no gateway and are skipped. Off-route when there are rows and none is on `local`.
#[cfg_attr(not(windows), allow(dead_code, reason = "Windows only"))]
fn parse_route_print(text: &str, local: Ipv4Addr) -> Option<Found> {
    text.lines()
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            let [dest, mask, gateway, interface, metric] = cols.as_slice() else {
                return None;
            };
            if *dest != "0.0.0.0" || *mask != "0.0.0.0" {
                return None;
            }
            let gateway: Ipv4Addr = gateway.parse().ok()?;
            let interface: Ipv4Addr = interface.parse().ok()?;
            let metric: u32 = metric.parse().ok()?;
            Some((interface != local, metric, gateway))
        })
        .min_by_key(|(other, metric, _)| (*other, *metric))
        .map(|(other, _, ip)| if other { Found::OffRoute } else { Found::Gateway(ip) })
}

/// macOS `route -n get default`: the `gateway:` line, or off-route when the `interface:` line
/// names a tunnel.
#[cfg_attr(
    not(all(unix, not(target_os = "linux"))),
    allow(dead_code, reason = "macOS and BSD only")
)]
fn parse_route_get(text: &str) -> Option<Found> {
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(name)?.strip_prefix(':').map(str::trim))
    };
    let tunnel = field("interface").is_some_and(|i| {
        ["utun", "ipsec", "ppp", "tun", "tap"]
            .iter()
            .any(|t| i.starts_with(t))
    });
    if tunnel {
        return Some(Found::OffRoute);
    }
    field("gateway")?.parse().ok().map(Found::Gateway)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 20);

    #[test]
    fn linux_proc_route() {
        let text = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                    wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                    eth0\t00000000\t0100000A\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
                    wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n\
                    eth0\t0000000A\t00000000\t0001\t0\t0\t100\t000000FF\t0\t0\t0\n";
        let on_eth = Ipv4Addr::new(10, 0, 0, 7);
        assert_eq!(
            parse_proc_route(text, on_eth),
            Some(Found::Gateway(Ipv4Addr::new(10, 0, 0, 1)))
        );
        assert_eq!(parse_proc_route("Iface\n", LOCAL), None);
    }

    #[test]
    fn linux_vpn_by_policy_is_off_route() {
        // wg-quick: the main table keeps the router on wlan0; calls leave from wg0's address.
        let text = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                    wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                    wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n\
                    wg0\t0000080A\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(parse_proc_route(text, Ipv4Addr::new(10, 8, 0, 2)), Some(Found::OffRoute));
        assert_eq!(
            parse_proc_route(text, LOCAL),
            Some(Found::Gateway(Ipv4Addr::new(192, 168, 1, 1)))
        );
        // No subnet route on the default interface (point to point): no evidence, no warning.
        let ppp = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                   ppp0\t00000000\t0100000A\t0003\t0\t0\t0\t00000000\t0\t0\t0\n";
        assert!(matches!(parse_proc_route(ppp, LOCAL), Some(Found::Gateway(_))));
    }

    #[test]
    fn windows_route_print() {
        let text = "===========================================================================\n\
                    Active Routes:\n\
                    Network Destination        Netmask          Gateway       Interface  Metric\n\
                    \x20         0.0.0.0          0.0.0.0     10.8.0.1      10.8.0.5      5\n\
                    \x20         0.0.0.0          0.0.0.0      192.168.1.1   192.168.1.20     35\n\
                    \x20         0.0.0.0          0.0.0.0         On-link     172.20.0.1    500\n\
                    ===========================================================================\n\
                    Persistent Routes:\n  None\n";
        assert_eq!(
            parse_route_print(text, LOCAL),
            Some(Found::Gateway(Ipv4Addr::new(192, 168, 1, 1))),
            "the call interface's route wins over a lower metric"
        );
        assert_eq!(
            parse_route_print(text, Ipv4Addr::new(172, 16, 0, 9)),
            Some(Found::OffRoute),
            "calls leave from an address no default route uses: a VPN"
        );
        assert_eq!(parse_route_print("Active Routes:\n  None\n", LOCAL), None);
    }

    #[test]
    fn macos_route_get() {
        let text = "   route to: default\ndestination: default\n       mask: default\n    \
                    gateway: 192.168.0.1\n  interface: en0\n";
        assert_eq!(
            parse_route_get(text),
            Some(Found::Gateway(Ipv4Addr::new(192, 168, 0, 1)))
        );
        let vpn = "   route to: default\ndestination: default\n  interface: utun4\n";
        assert_eq!(parse_route_get(vpn), Some(Found::OffRoute));
        assert_eq!(
            parse_route_get("route: writing to routing socket: not in table\n"),
            None
        );
    }
}
