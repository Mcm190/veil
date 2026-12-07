//! Hosting a call: the group, the lobby, the invite, and a plan for every key epoch.
//!
//! Purpose: starts the network node and, unless a `veil-node` rendezvous is configured, a
//! rendezvous of the host's own on a second port, so guests can find each other and fall
//! back to a relay. With a fixed call port P, that port is P+1 and the host's own forwarder's
//! P+2 (`next_port`), so a firewall can allow one range. Then runs the host's loop: knocks become the lobby, the interface's
//! decisions go to `HostHandle::decide` and `remove`, chat goes to the session, and after
//! every `HostEvent::Keys` the host plans the epoch and publishes it with `publish_plan`.
//! If the person allowed it, the router is asked to open the call's port (`router.rs`);
//! once it does, its public address goes first in a fresh invite, and it is removed when
//! the call ends. The host's own rendezvous gets its port opened the same way, and the invite
//! then names it at both its public and LAN addresses (`veil_call::RelayAddrs`). With a public
//! node, that address (or the first public address set by hand) is then checked from outside
//! (`reach.rs`).
//!
//! The call's socket is dual-stack where the system allows it. A public IPv6 address goes in
//! every invite and to the rendezvous, guests dial it first, and, with port opening on, the
//! router is asked for an IPv6 pinhole (`pinhole.rs`). If the public node has an IPv6 address
//! too, the IPv6 address is checked from outside as well. The host's own rendezvous listens on
//! IPv6 too, at the same address, with a pinhole of its own: guests link to each other through
//! it, so a guest who reached the host over IPv6 must reach it the same way.
//!
//! The forwarder for calls above 4 people is `VEIL_FORWARDER` if set. Otherwise, when the
//! host also runs its own rendezvous, it runs its own forwarder on a third port, reachable
//! at the same LAN address. With a `veil-node` rendezvous and no `VEIL_FORWARDER`, guests may
//! be anywhere, so the host offers no forwarder and the call stays a mesh.
//!
//! Invariants:
//! - Each invite has a one-time token, so a fresh one is made after every knock, and after
//!   every entry while the host has the lobby off (`HostEvent::Entered`).
//! - The link shown is short when the rendezvous can hold it and reaches as far as the call
//!   (`invites::can_shorten`): its IPv6 address counts only once its pinhole opened. The full
//!   link is always kept beside it.
//! - The host's Way in (`way_in.rs`) is shown under the invite and in the connection report.
//! - The rendezvous sees addresses and a room hash only, never keys or media
//!   (`docs/ARCHITECTURE.md` section 2), and lives exactly as long as the call. The forwarder
//!   sees sealed frames only, and admits only devices on the host's signed roster ticket.
//!
//! A forwarder is proposed only after a mesh plan is in place. Every current member checks
//! its pinned endpoint and signed roster ticket without joining. Only unanimous, timely
//! replies for the current request permit publishing the forwarded plan. A remote guest
//! unable to reach the host's LAN forwarder therefore keeps the call in its mesh.
//!
//! shortcut: applying routes waits for dials (a few seconds for a hole punch) and holds this
//! loop meanwhile, so media pauses briefly when someone joins. Every wait on a peer is bounded
//! (`CONNECT_TIMEOUT` to dial, then `veil_call::SEND_DEADLINE`), so a member that withholds
//! stream credit delays Remove by seconds at most (GHSA-37f5-22p2-q6hr). Move
//! `MediaSession::apply` to its own task when calls grow.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use veil_call::{CallNode, HostHandle, RelayAddrs};
use veil_forward::{ForwarderServer, Limits};
use veil_net::{Node, NodeAddr};
use veil_rendezvous::{Refusal, RendezvousServer, room_tag};
use veil_security::Identity;

mod apart;
mod forwarder_check;
mod hosting;
mod moderated;
pub(super) mod successor;

use super::helper_evidence::HelperWatch;
use super::pinhole::V6Port;
use super::plan::{NetConfig, advertised, lan_ip, resolve};
use super::reach::Reachability;
use super::router::{Event, PortStatus, Router};
use super::session::{Pipes, Session};
use super::view::Shared;
use super::{Command, invites};
use crate::diagnostics::{Problem, State, Step};
use crate::model::CallStatus;
use hosting::Hosting;

pub async fn run(
    identity: Identity,
    config: NetConfig,
    your_name: &str,
    shared: Arc<Shared>,
    pipes: Pipes,
    mut commands: UnboundedReceiver<Command>,
) -> Result<(), String> {
    let config = config.enforce_policy();
    if let Some(problem) = config.conflict() {
        shared.diagnose(|d| d.set(Step::Socket, State::Failed(Problem::Settings)));
        return Err(problem.into());
    }
    let me = identity.public();
    // A fresh key's public half is 32 random-looking bytes; its first 16 make a room id.
    let room_id: [u8; 16] = Identity::generate().public().0[..16]
        .try_into()
        .map_err(|_| "room id")?;
    let node = if config.local_only {
        Node::bind_local(&identity, config.port)
    } else {
        Node::bind_any(&identity, config.port)
    }
    .map_err(|e| {
        shared.diagnose(|d| d.set(Step::Socket, State::Failed(Problem::net(&e))));
        format!("Cannot open the network: {e}")
    })?;
    shared.diagnose(|d| {
        d.set(Step::Socket, State::Passed);
        d.set(Step::HostConnection, State::Skipped);
    });
    node.set_local_only(config.local_only);
    let port = node.local_addr().map_err(|e| e.to_string())?.port();
    let lan = lan_ip();
    let v6 = if !config.local_only && node.ipv6() {
        veil_net::family::global_ipv6()
    } else {
        None
    };
    crate::note!(
        "network: port {port}, IPv6 {}",
        v6.map_or_else(|| "none".into(), |ip| ip.to_string())
    );
    // A server set in Settings that cannot be found stops the call, as before, rather than
    // quietly hosting on this network only. Local only clears these first, so a local call
    // never waits on them.
    let configured = resolve(config.rendezvous.as_ref(), "rendezvous")
        .await
        .inspect_err(|_| {
            shared.diagnose(|d| d.set(Step::Helper, State::Failed(Problem::HelperUnavailable)));
        })?;
    // The public node's IPv6 address, for checking ours from outside.
    let configured6 = match (&config.rendezvous, v6) {
        (Some(node), Some(_)) => node.resolve_ipv6().await,
        _ => None,
    };
    let (rendezvous, rendezvous6, own_room) = match configured {
        Some(addr) => (addr, None, None),
        None => own_server(
            lan,
            Own::Rendezvous,
            &identity,
            room_id,
            config.local_only,
            v6,
            next_port(config.port, 1),
        )?,
    };
    let forwarder = match (
        resolve(config.forwarder.as_ref(), "forwarder")
            .await
            .inspect_err(|_| {
                shared.diagnose(|d| {
                    d.set(Step::Forwarder, State::Failed(Problem::HelperUnavailable))
                });
            })?,
        configured,
    ) {
        (Some(addr), _) => Some(addr),
        (None, None) => Some(
            own_server(
                lan,
                Own::Forwarder,
                &identity,
                room_id,
                config.local_only,
                None,
                next_port(config.port, 2),
            )?
            .0,
        ),
        (None, Some(_)) => None,
    };
    let started = if config.persistent {
        HostHandle::start_persistent(&identity, room_id)
    } else {
        HostHandle::start(&identity, room_id)
    };
    let (host, events) = started.map_err(|e| e.to_string())?;
    let mut call = CallNode::start(&identity, node, room_id, Some(rendezvous), host.clone()).await;
    let helper_watch = HelperWatch::start(&call, true, true);
    shared.diagnose(|d| {
        d.endpoint(true, rendezvous);
        helper_watch.write(d);
    });
    if configured.is_some() && call.rendezvous_refusal() == Some(Refusal::NotAllowed) {
        shared.diagnose(|d| d.set(Step::Hosting, State::Failed(Problem::HostNotAllowed)));
        // A node that lets only chosen device keys host. Without it nobody could find the
        // call, so stop here and say what to do rather than run a call nobody can join.
        return Err(String::from(
            "The rendezvous server in Settings > Connection does not let this device host. \
             Send its owner your device key (Copy device key on Home).",
        ));
    }
    // The presence keeps retrying a rendezvous that is down (`veil-call/src/presence.rs`).
    // The host sees it in People and the log notes each change, so it is never silent.
    let server_down = !call.has_rendezvous();
    if server_down {
        crate::note!("rendezvous {rendezvous} did not answer; direct links only, still trying");
    }
    let addrs = advertised(&config, v6, lan, port);
    publish_addresses(&host, &addrs).await;
    let until_end = false;
    let mut relay = RelayAddrs::from(rendezvous);
    if configured.is_none() {
        relay.addrs = hosted_addresses(rendezvous, None, rendezvous6, config.local_only);
    }
    let expires = new_invite(
        &host,
        &call,
        &addrs,
        &relay,
        configured.is_some(),
        until_end,
        config.local_only,
        &shared,
    )
    .await;
    if expires == 0 {
        return Err("Cannot make an invite.".into());
    }
    // `enforce_policy` already clears discovery outside Local only; this is the second lock.
    let _nearby = if config.nearby_discovery && config.local_only {
        match crate::nearby::advertise(shared.clone()) {
            Ok(advertiser) => {
                if let Ok(mut view) = shared.view.lock() {
                    view.nearby_code = advertiser.code().to_string();
                }
                Some(advertiser)
            }
            Err(e) => {
                crate::note!("nearby discovery could not start: {e}");
                None
            }
        }
    } else {
        None
    };
    let router = Router::start(config.open_port, lan, port);
    // Guests reach each other by punching or relaying through the rendezvous, so the host's
    // own one needs its port open too, or guests on the internet see the host but not each
    // other. A rendezvous set in Settings is already public.
    let relay_router = match configured {
        None => Router::start(config.open_port, lan, rendezvous.addr.port()),
        Some(_) => None,
    };
    let ports = PortStatus::new(router.as_ref(), relay_router.as_ref());
    let v6_port = V6Port::start(config.open_port, v6, port);
    let relay_v6_port = V6Port::start(config.open_port, rendezvous6, rendezvous.addr.port());
    // Only a public node can dial in from outside; the host's own rendezvous cannot.
    let mut reach = Reachability::default();
    let mut checking = config
        .advertise
        .first()
        .is_some_and(|at| check(&mut reach, &call, configured, *at));
    // Without a pinhole to wait for, the IPv6 address is checked at once.
    let at6 = v6.map(|ip| SocketAddr::new(ip.into(), port));
    if v6_port.is_none() {
        checking |= at6.is_some_and(|at| check(&mut reach, &call, configured6, at));
    }
    shared.update(|view| {
        view.status = CallStatus::Live;
        view.server_down = server_down;
        view.router = ports.view();
        if checking {
            view.reach = reach.shown();
        }
    });
    let media = call.media().map_err(|e| e.to_string())?;
    let session = Session::new(media, &identity, me, your_name, shared.clone(), pipes);
    let persistent = config.persistent;
    let hosting = Hosting {
        config,
        me,
        shared,
        host,
        events,
        call,
        session,
        rendezvous,
        configured,
        configured6,
        forwarder,
        helper_watch,
        server_down,
        port,
        addrs,
        relay,
        until_end,
        expires,
        router,
        relay_router,
        ports,
        v6_opened: v6_port.is_none().then_some(false),
        v6_port,
        rendezvous6,
        relay_v6_open: configured.is_some(),
        relay_v6_port,
        own_room,
        apart: apart::Unregistered::default(),
        at6,
        reach,
        persistent,
    };
    hosting.run(&mut commands).await
}

async fn publish_addresses(host: &HostHandle, addrs: &[SocketAddr]) {
    if let Err(e) = host.set_addresses(addrs.to_vec()).await {
        crate::note!("cannot update host connection addresses: {e}");
    }
}

/// Where guests reach the host's own helper. In a Local only call it listens on every
/// interface, so its local scope addresses are listed too (IPv6-only LANs need them).
/// Otherwise the router's public mapping, the public IPv6 address `v6` when the helper
/// listens there (at its own port), and the LAN address.
fn hosted_addresses(
    node: NodeAddr,
    public: Option<SocketAddr>,
    v6: Option<Ipv6Addr>,
    local_only: bool,
) -> Vec<SocketAddr> {
    let extra = if local_only {
        veil_net::local::local_candidates(node.addr.port())
    } else {
        Vec::new()
    };
    let v6 = v6.map(|ip| SocketAddr::new(ip.into(), node.addr.port()));
    let mut addrs: Vec<_> = public
        .into_iter()
        .chain(v6)
        .chain([node.addr])
        .chain(extra)
        .collect();
    let mut seen = HashSet::new();
    addrs.retain(|at| seen.insert(*at));
    addrs.truncate(veil_call::relay_field::MAX_RELAY_ADDRS);
    addrs
}

async fn close_router(router: Option<Router>) {
    if let Some(router) = router {
        router.close().await;
    }
}

/// Asks the public node `server`, if there is one, to dial `at` from outside. Returns whether
/// a check started.
fn check(
    reach: &mut Reachability,
    call: &CallNode,
    server: Option<NodeAddr>,
    at: SocketAddr,
) -> bool {
    let Some(server) = server else {
        return false;
    };
    reach.start(at, call.check_reach(server, at.port()));
    true
}

/// Whether the IPv6 pinhole opened, once; never when none was asked for.
async fn next_v6(v6_port: &mut Option<V6Port>) -> bool {
    match v6_port {
        Some(v6_port) => v6_port.next().await,
        None => std::future::pending().await,
    }
}

/// The router's next change, or never when no port was asked for.
async fn next_router(router: &mut Option<Router>) -> Event {
    match router {
        Some(router) => router.next().await,
        None => std::future::pending().await,
    }
}

/// The port `by` above a fixed call port, for the host's own rendezvous (+1) and forwarder
/// (+2), so a firewall can allow one small range. 0 (any free port) when the call port is not
/// fixed or the range would pass 65535.
fn next_port(call: u16, by: u16) -> u16 {
    if call == 0 { 0 } else { call.checked_add(by).unwrap_or(0) }
}

#[derive(Clone, Copy)]
enum Own {
    /// Rendezvous and relay.
    Rendezvous,
    Forwarder,
}

/// Runs a rendezvous (with relay) or a forwarder on a port of its own, with a key of its own,
/// reachable at this machine's LAN address (or this machine only, without one). It lives as
/// long as the call's runtime.
/// Starts a rendezvous or forwarder for this call only: it serves `host`'s room `room_id` and
/// refuses everyone else's, so strangers who find its port cannot use this upload.
/// It binds `port` (0: any free port); if that port is taken it takes any free one and notes it.
/// Returns its node and, for a rendezvous given the host's public IPv6 address `v6`, that
/// address when it listens there too, and its room to read who registered.
fn own_server(
    lan: Option<IpAddr>,
    kind: Own,
    host: &Identity,
    room_id: [u8; 16],
    local_only: bool,
    v6: Option<Ipv6Addr>,
    port: u16,
) -> Result<(NodeAddr, Option<Ipv6Addr>, Option<apart::OwnRoom>), String> {
    let what = match kind {
        Own::Rendezvous => "rendezvous",
        Own::Forwarder => "forwarder",
    };
    let identity = Identity::generate();
    // A rendezvous goes on the host's public IPv6 address too, where the call already is:
    // guests who reached the host over IPv6 link to each other through it. It serves this
    // room only, so being on the internet lends nothing to strangers. The forwarder stays
    // IPv4: members reach it on the LAN, or not at all (`forwarder_check.rs`).
    let dual = matches!(kind, Own::Rendezvous) && v6.is_some();
    let bind = |port| {
        if local_only {
            Node::bind_local(&identity, port)
        } else if dual {
            Node::bind_any(&identity, port)
        } else {
            Node::bind(&identity, SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), port))
        }
    };
    let node = match bind(port) {
        Err(e) if port != 0 => {
            crate::note!("{what}: port {port} is in use ({e}); using a free port instead");
            bind(0)
        }
        bound => bound,
    }
    .map_err(|e| format!("Cannot open the {what}: {e}"))?;
    node.set_local_only(local_only);
    let port = node.local_addr().map_err(|e| e.to_string())?.port();
    let candidates = veil_net::local::local_candidates(port);
    let local_addr = candidates
        .iter()
        .find(|at| Some(at.ip()) == lan)
        .or_else(|| if local_only { candidates.first() } else { None })
        .copied()
        .unwrap_or_else(|| SocketAddr::new(lan.unwrap_or(Ipv4Addr::LOCALHOST.into()), port));
    let addr = NodeAddr {
        key: node.id(),
        addr: local_addr,
    };
    // `bind_any` falls back to IPv4 where the system has no dual-stack socket.
    let v6 = v6.filter(|_| dual && !local_only && node.ipv6());
    let mut own_room = None;
    match kind {
        Own::Rendezvous => {
            let tag = room_tag(&room_id);
            let server = RendezvousServer::new(node).only_room(tag, host.public());
            own_room = Some(apart::OwnRoom {
                roster: server.roster(),
                tag,
                host: host.public(),
            });
            drop(tokio::spawn(server.run()));
        }
        Own::Forwarder => drop(tokio::spawn(
            ForwarderServer::new(node, Limits::default())
                .only_host(host.public())
                .run(),
        )),
    }
    Ok((addr, v6, own_room))
}

/// The link to show for `full`: a short one when that works as well, otherwise `full` itself.
/// `v6_open` as for `invites::can_shorten`.
async fn shortened(
    call: &CallNode,
    addrs: &[SocketAddr],
    relay: &RelayAddrs,
    v6_open: bool,
    full: &str,
) -> String {
    if !invites::can_shorten(addrs, &relay.addrs, v6_open) {
        return full.to_string();
    }
    call.shorten_invite(relay, full).await.unwrap_or_else(|e| {
        crate::note!("no short invite link, using the full one: {e}");
        full.to_string()
    })
}

/// Makes a fresh invite link that works for an hour or `until_end`, and shows it. Returns
/// when to look again: the link's expiry, or a minute from now if no link could be made
/// (logged), so a failure is retried without spinning. `relay_v6_open` as for
/// `invites::can_shorten`.
#[allow(clippy::too_many_arguments)]
async fn new_invite(
    host: &HostHandle,
    call: &CallNode,
    addrs: &[SocketAddr],
    relay: &RelayAddrs,
    relay_v6_open: bool,
    until_end: bool,
    local_only: bool,
    shared: &Shared,
) -> u64 {
    let now = invites::now_unix();
    let expires = invites::expiry(until_end, now);
    let listed = addrs.iter().map(ToString::to_string).collect();
    match host.invite(listed, Some(relay.to_string()), expires).await {
        Ok(full) => {
            let link = if local_only {
                full.clone()
            } else {
                shortened(call, addrs, relay, relay_v6_open, &full).await
            };
            shared.update(|view| {
                view.invite = link;
                view.invite_full = full;
                view.invite_expires = expires;
                view.invite_until_end = until_end;
            });
            expires
        }
        Err(e) => {
            crate::note!("cannot make an invite: {e}");
            now + 60
        }
    }
}

/// Waits until the Unix time `at`.
async fn until(at: u64) {
    let now = invites::now_unix();
    if !invites::expired(at, now) {
        tokio::time::sleep(Duration::from_secs(at - now)).await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn helpers_sit_just_above_a_fixed_call_port() {
        assert_eq!(next_port(47800, 1), 47801);
        assert_eq!(next_port(47800, 2), 47802);
        assert_eq!(next_port(0, 1), 0, "no fixed port: any free one");
        assert_eq!(next_port(65534, 2), 0, "past 65535: any free one");
    }

    #[tokio::test]
    async fn a_helper_port_in_use_falls_back_to_a_free_one() {
        let taken = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let host = Identity::generate();
        let (addr, ..) = own_server(None, Own::Forwarder, &host, [0; 16], false, None, port).unwrap();
        assert_ne!(addr.addr.port(), port);
        drop(taken);
        let (addr, ..) = own_server(None, Own::Forwarder, &host, [0; 16], false, None, port).unwrap();
        assert_eq!(addr.addr.port(), port, "free again: the fixed port is used");
    }

    #[test]
    fn the_rendezvous_is_listed_at_its_ipv6_address_too() {
        let node = NodeAddr {
            key: Identity::generate().public(),
            addr: "192.168.1.20:7001".parse().unwrap(),
        };
        let public: SocketAddr = "81.2.69.160:7001".parse().unwrap();
        let v6: Ipv6Addr = "2001:db8::20".parse().unwrap();
        let addrs = hosted_addresses(node, Some(public), Some(v6), false);
        let at6: SocketAddr = "[2001:db8::20]:7001".parse().unwrap();
        assert_eq!(addrs, vec![public, at6, node.addr]);
        // Without IPv6, as before.
        assert_eq!(hosted_addresses(node, None, None, false), vec![node.addr]);
    }
}
