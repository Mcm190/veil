//! An invite that names the rendezvous at several addresses, over real QUIC on localhost: a
//! joiner still registers when one of them never answers, as a LAN address does from outside.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use veil_call::{CallNode, HostHandle, RelayAddrs};
use veil_net::{Node, NodeAddr};
use veil_rendezvous::RendezvousServer;
use veil_security::Identity;
use veil_security::invite::Invite;

const ROOM: [u8; 16] = [9; 16];

fn localhost() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_joiner_registers_when_one_rendezvous_address_is_silent() {
    let server = RendezvousServer::new(Node::bind(&Identity::generate(), localhost()).unwrap());
    let live = NodeAddr {
        key: server.id(),
        addr: server.local_addr().unwrap(),
    };
    tokio::spawn(server.run());
    // Bound and never read, so packets to it get no answer and no error.
    let silent = UdpSocket::bind(localhost()).unwrap();

    let identity = Identity::generate();
    let node = Node::bind(&identity, localhost()).unwrap();
    let host_addr = node.local_addr().unwrap();
    let (host, _events) = HostHandle::start(&identity, ROOM).unwrap();
    let call = CallNode::start(&identity, node, ROOM, Some(live), host.clone()).await;
    assert!(call.has_rendezvous());

    let relay = RelayAddrs {
        key: live.key,
        addrs: vec![silent.local_addr().unwrap(), live.addr],
    };
    let link = host
        .invite(
            vec![host_addr.to_string()],
            Some(relay.to_string()),
            now() + 600,
        )
        .await
        .unwrap();
    let invite = Invite::from_link(&link, now()).unwrap();

    let guest = Identity::generate();
    let node = Node::bind(&guest, localhost()).unwrap();
    let joining = CallNode::for_invite(&guest, node, &invite);
    let joined = tokio::time::timeout(Duration::from_secs(10), joining)
        .await
        .expect("the silent address held up the dial");
    assert!(joined.has_rendezvous());
}

/// A joiner who chose its own rendezvous, joining a host whose room is on another node: the
/// chosen node answers "unknown room", so the joiner registers on the invite's instead, where
/// the other members can reach it. Before, it stayed on no rendezvous for the whole call.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_joiner_whose_own_rendezvous_has_no_room_uses_the_invites() {
    let start = || {
        let server = RendezvousServer::new(Node::bind(&Identity::generate(), localhost()).unwrap());
        let at = NodeAddr {
            key: server.id(),
            addr: server.local_addr().unwrap(),
        };
        tokio::spawn(server.run());
        at
    };
    let (hosts, chosen) = (start(), start());

    let identity = Identity::generate();
    let node = Node::bind(&identity, localhost()).unwrap();
    let host_addr = node.local_addr().unwrap();
    let (host, _events) = HostHandle::start(&identity, ROOM).unwrap();
    let call = CallNode::start(&identity, node, ROOM, Some(hosts), host.clone()).await;
    assert!(call.has_rendezvous());
    let link = host
        .invite(
            vec![host_addr.to_string()],
            Some(RelayAddrs::from(hosts).to_string()),
            now() + 600,
        )
        .await
        .unwrap();
    let invite = Invite::from_link(&link, now()).unwrap();

    let guest = Identity::generate();
    let node = Node::bind(&guest, localhost()).unwrap();
    let joined = CallNode::for_invite_preferring(&guest, node, &invite, chosen).await;
    assert!(
        joined.has_rendezvous(),
        "registered on the invite's rendezvous"
    );
    assert!(joined.fell_back_to_invite_rendezvous());

    // With the fallback left out (Hide my address), the chosen node is kept, unregistered.
    let node = Node::bind(&Identity::generate(), localhost()).unwrap();
    let kept = CallNode::for_invite_via(&Identity::generate(), node, &invite, Some(chosen)).await;
    assert!(!kept.has_rendezvous());
    assert_eq!(
        kept.rendezvous_refusal(),
        Some(veil_rendezvous::Refusal::UnknownRoom)
    );
}

/// As above, but the invite's rendezvous never answers: the joiner keeps retrying it in the
/// background, and does not report a fallback it has not registered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fallback_that_never_registers_is_not_reported_as_used() {
    let server = RendezvousServer::new(Node::bind(&Identity::generate(), localhost()).unwrap());
    let chosen = NodeAddr {
        key: server.id(),
        addr: server.local_addr().unwrap(),
    };
    tokio::spawn(server.run());
    // Bound and never read, so the invite's rendezvous gets no answer and no error.
    let silent = UdpSocket::bind(localhost()).unwrap();

    let identity = Identity::generate();
    let node = Node::bind(&identity, localhost()).unwrap();
    let host_addr = node.local_addr().unwrap();
    let (host, _events) = HostHandle::start(&identity, ROOM).unwrap();
    let _call = CallNode::start(&identity, node, ROOM, None, host.clone()).await;
    let relay = RelayAddrs {
        key: Identity::generate().public(),
        addrs: vec![silent.local_addr().unwrap()],
    };
    let link = host
        .invite(
            vec![host_addr.to_string()],
            Some(relay.to_string()),
            now() + 600,
        )
        .await
        .unwrap();
    let invite = Invite::from_link(&link, now()).unwrap();

    let guest = Identity::generate();
    let node = Node::bind(&guest, localhost()).unwrap();
    let joining = CallNode::for_invite_preferring(&guest, node, &invite, chosen);
    let joined = tokio::time::timeout(Duration::from_secs(60), joining)
        .await
        .expect("the silent rendezvous held up the join");
    assert!(joined.tried_invite_rendezvous());
    assert!(!joined.has_rendezvous());
    assert!(!joined.fell_back_to_invite_rendezvous());
}
