//! Endpoint proofs on localhost: a member is introduced at an address it proved with a
//! handshake, and only it can change that address (`proof.rs`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;

use veil_net::endpoint::ControlStream;
use veil_net::{Link, Node};
use veil_rendezvous::protocol::ServerMsg;
use veil_rendezvous::{
    Ask, Refusal, RendezvousClient, RendezvousError, RendezvousServer, prove_endpoint,
};
use veil_security::{Identity, PublicId};

const ROOM: [u8; 32] = [7; 32];

fn node(identity: &Identity) -> Node {
    Node::bind(identity, "127.0.0.1:0".parse().unwrap()).unwrap()
}

struct Call {
    server: (SocketAddr, PublicId),
    host: RendezvousClient,
    host_key: PublicId,
    member_id: Identity,
    member_node: Node,
}

impl Call {
    /// Where the host is told to dial the member.
    async fn introduced_at(&mut self) -> Vec<SocketAddr> {
        self.host.introduce(self.member_id.public()).await.unwrap().addrs
    }

    async fn prove(&self, from: &Node, room: [u8; 32]) -> Result<SocketAddr, RendezvousError> {
        prove_endpoint(from, &[self.server.0], self.server.1, room, self.host_key).await
    }
}

/// A host and one member, registered. The member accepts every introduction.
async fn call() -> Call {
    let server = RendezvousServer::new(node(&Identity::generate()));
    let server_at = (server.local_addr().unwrap(), server.id());
    tokio::spawn(server.run());

    let host_id = Identity::generate();
    let member_id = Identity::generate();
    let host_key = host_id.public();
    let mut host = RendezvousClient::connect(&node(&host_id), &[server_at.0], server_at.1)
        .await
        .unwrap();
    host.register(ROOM, host_key, None, Vec::new()).await.unwrap();
    host.allow(vec![member_id.public()], Vec::new()).await.unwrap();

    let member_node = node(&member_id);
    let mut member = RendezvousClient::connect(&member_node, &[server_at.0], server_at.1)
        .await
        .unwrap();
    member.register(ROOM, host_key, None, Vec::new()).await.unwrap();
    tokio::spawn(async move {
        while let Some(notice) = member.next_event().await {
            if let ServerMsg::Request { from, kind: Ask::Introduce } = notice {
                member.accept(from, Ask::Introduce).await.unwrap();
            }
        }
    });
    Call {
        server: server_at,
        host,
        host_key,
        member_id,
        member_node,
    }
}

#[tokio::test]
async fn a_member_is_introduced_at_the_address_it_proved_last() {
    let mut call = call().await;
    let registered = call.member_node.local_addr().unwrap();
    assert_eq!(call.introduced_at().await, [registered]);

    // The same key from another socket, as after a change of network.
    let moved = node(&call.member_id);
    let now = moved.local_addr().unwrap();
    assert_eq!(call.prove(&moved, ROOM).await.unwrap(), now);
    assert_eq!(call.introduced_at().await, [now]);
}

#[tokio::test]
async fn only_the_member_itself_can_change_its_address() {
    let mut call = call().await;
    let registered = call.member_node.local_addr().unwrap();
    let refused = |result| {
        assert!(
            matches!(result, Err(RendezvousError::Refused(Refusal::NotRegistered))),
            "{result:?}"
        );
    };

    // Another key, which is not in the room.
    refused(call.prove(&node(&Identity::generate()), ROOM).await);
    // The member's key, for a room it is not in.
    refused(call.prove(&node(&call.member_id), [8; 32]).await);
    assert_eq!(call.introduced_at().await, [registered]);
}

/// A server that takes one link and its control stream, and keeps open whichever of them
/// `then` gives back.
fn stub_server<F, K>(then: F) -> (SocketAddr, PublicId)
where
    F: FnOnce(Link, ControlStream) -> K + Send + 'static,
    K: Send,
{
    let identity = Identity::generate();
    let server = node(&identity);
    server.admit_strangers();
    let at = (server.local_addr().unwrap(), identity.public());
    tokio::spawn(async move {
        let link = server.accept().await.unwrap().unwrap();
        let control = link.accept_control().await.unwrap();
        let _kept = then(link, control);
        std::future::pending::<()>().await;
    });
    at
}

/// A server from before proofs cannot read the message: it drops the stream and keeps the
/// link. Only that is reported as `Closed`, which stops a client proving. A link the server
/// closed is another error, so the client tries again.
#[tokio::test]
async fn only_a_server_that_stops_reading_counts_as_too_old() {
    let me = Identity::generate();
    let from = node(&me);
    let prove = |(addr, key): (SocketAddr, PublicId)| {
        let from = &from;
        async move { prove_endpoint(from, &[addr], key, ROOM, key).await }
    };

    let old = stub_server(|link, _control| link);
    let result = prove(old).await;
    assert!(matches!(result, Err(RendezvousError::Closed)), "{result:?}");

    let closing = stub_server(|link, control| {
        link.close("going away");
        control
    });
    let result = prove(closing).await;
    assert!(matches!(result, Err(RendezvousError::Net(_))), "{result:?}");
}
