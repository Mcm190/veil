//! The roster a host reads from its own rendezvous: who is registered in its room.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::SocketAddr;

use veil_net::Node;
use veil_rendezvous::{RendezvousClient, RendezvousServer, room_tag};
use veil_security::Identity;

fn localhost() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

#[tokio::test]
async fn the_roster_lists_registered_keys_and_empties_when_the_server_stops() {
    let server = RendezvousServer::new(Node::bind(&Identity::generate(), localhost()).unwrap());
    let (at, key, roster) = (server.local_addr().unwrap(), server.id(), server.roster());
    let running = tokio::spawn(server.run());
    let room = room_tag(&[7; 16]);

    let host = Identity::generate();
    let host_node = Node::bind(&host, localhost()).unwrap();
    let mut host_client = RendezvousClient::connect(&host_node, &[at], key)
        .await
        .unwrap();
    let local = host_node.local_addr().unwrap();
    host_client
        .register(room, host.public(), None, vec![local])
        .await
        .unwrap();

    let guest = Identity::generate();
    let absent = Identity::generate();
    host_client
        .allow(vec![guest.public(), absent.public()], Vec::new())
        .await
        .unwrap();
    let guest_node = Node::bind(&guest, localhost()).unwrap();
    let mut guest_client = RendezvousClient::connect(&guest_node, &[at], key)
        .await
        .unwrap();
    let local = guest_node.local_addr().unwrap();
    guest_client
        .register(room, host.public(), None, vec![local])
        .await
        .unwrap();

    let mut seen = roster.registered(room, host.public());
    seen.sort();
    let mut want = vec![host.public(), guest.public()];
    want.sort();
    assert_eq!(seen, want, "allowed but never registered is not listed");
    assert!(
        roster
            .registered(room_tag(&[8; 16]), host.public())
            .is_empty()
    );

    running.abort();
    let _ = running.await;
    assert!(
        roster.registered(room, host.public()).is_empty(),
        "a stopped server lists nobody"
    );
}
