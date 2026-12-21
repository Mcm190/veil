//! Unit tests for `endpoint.rs` that need the node's own QUIC endpoint.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

/// A peer that sends from a new address after the handshake: the link reports the new
/// address at once, and the handshake address does not move.
#[tokio::test]
async fn a_moved_peer_keeps_its_handshake_address() {
    let local: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let (host_id, guest_id) = (Identity::generate(), Identity::generate());
    let host = Node::bind(&host_id, local).unwrap();
    let guest = Node::bind(&guest_id, local).unwrap();
    let first = guest.local_addr().unwrap();
    let host_addr = host.local_addr().unwrap();
    let dialled = guest.connect(&[host_addr], host_id.public()).await.unwrap();
    let accepted = host.accept().await.unwrap().unwrap();
    assert_eq!(accepted.handshake_addr(), first);
    assert_eq!(accepted.remote_addr(), first);

    let moved = std::net::UdpSocket::bind(local).unwrap();
    let second = moved.local_addr().unwrap();
    guest.endpoint.rebind(moved).unwrap();
    let follows = async {
        while accepted.remote_addr() != second {
            dialled.send_datagram(b"moved").unwrap();
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), follows)
        .await
        .expect("the link follows the peer");
    assert_eq!(accepted.handshake_addr(), first);
}
