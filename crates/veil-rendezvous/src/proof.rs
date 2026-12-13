//! Proof of the address a member is dialled at.
//!
//! The server tells peers to dial a member at an address the member has proven, never one it
//! claims. Registration proves the first: the member could not finish that handshake without
//! receiving the server's replies there.
//!
//! The address can change while the link stays up, when the member moves network or its router
//! gives it a new mapping. The link's present address is not proof of the new one: QUIC adopts
//! it as soon as one authenticated packet arrives from it, before it checks the return path,
//! so a member could forge it and point its peers at a third party. quinn does not report when
//! that check passes.
//!
//! So the member proves the new address the way it proved the first, with a handshake. It
//! opens a second link from the same socket, which the network maps to the same address as its
//! registered link, and sends [`ClientMsg::ProveEndpoint`]. The server takes the address that
//! handshake came from. A link of its own also keeps old peers working: a server too old to
//! know the message stops serving only that link, and no client ever receives a message it
//! does not know.
//!
//! Invariants: only the key that is a member can change its own address, and only to an
//! address a handshake with that key came from.
//!
//! [`ProofClock`] decides when a client proves again. A proof that fails is not repeated at
//! once, so a server that is slow or out of reach costs an introduction one wait, not one
//! wait each time. Proofs stop for good only when the server shows that it does not know the
//! message: it stops reading the proof's stream while the link itself stays up. A link that
//! is lost says nothing about the server, so that proof is tried again.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use veil_net::{NetError, Node};
use veil_security::PublicId;

use crate::protocol::{ClientMsg, Refusal, ServerMsg};
use crate::room::RoomKey;
use crate::server::State;
use crate::RendezvousError;

/// How long the server may take to answer a proof once its link is up.
const ANSWER_WAIT: Duration = Duration::from_secs(5);

/// How long a proof of this node's address is taken to hold before an introduction asks for a
/// new one. Members joining together then share one proof.
const PROOF_FRESH: Duration = Duration::from_secs(60);
/// How long a client waits after a proof that failed before it tries again. Shorter than
/// [`PROOF_FRESH`], because a proof often fails just as the network changes, which is when
/// the next one matters most.
const PROOF_RETRY: Duration = Duration::from_secs(10);

/// When a client next proves its address to its server.
#[derive(Default)]
pub(crate) struct ProofClock {
    /// No proof before this. `None` until the first proof or registration.
    next: Option<Instant>,
    /// The server does not know [`ClientMsg::ProveEndpoint`].
    unsupported: bool,
}

impl ProofClock {
    /// Whether an introduction at `now` should prove the address first.
    pub(crate) fn due(&self, now: Instant) -> bool {
        !self.unsupported && self.next.is_none_or(|at| now >= at)
    }

    /// The server saw a handshake from this node at `now`: a registration or a proof.
    pub(crate) fn proved(&mut self, now: Instant) {
        self.next = Some(now + PROOF_FRESH);
    }

    /// Takes the result of a proof that ended at `now`.
    pub(crate) fn record<T>(&mut self, now: Instant, outcome: &Result<T, RendezvousError>) {
        match outcome {
            Ok(_) => self.proved(now),
            Err(RendezvousError::Closed) => self.unsupported = true,
            Err(_) => self.next = Some(now + PROOF_RETRY),
        }
    }
}

/// Server side: `me` proved `proven` with a handshake. Introductions in `room` use it from now.
pub(crate) fn record(s: &mut State, room: RoomKey, me: PublicId, proven: SocketAddr) -> ServerMsg {
    match s.rooms.get_mut(&room).and_then(|r| r.members.get_mut(&me)) {
        Some(member) => {
            member.proven = proven;
            ServerMsg::Registered { observed: proven }
        }
        // Says only that the asker itself is not in that room.
        None => ServerMsg::Refused(Refusal::NotRegistered),
    }
}

/// Client side: proves to the server at `addrs` where this node is now, over a link of its own
/// that is closed afterwards. `node` must be the node registered in `host`'s room, so both
/// links leave from one socket. Returns the address the server will introduce this node at.
///
/// [`RendezvousError::Closed`] means the server is too old to know the message: it stopped
/// reading the proof while the link stayed up. Any other error may pass, so try again later.
pub async fn prove_endpoint(
    node: &Node,
    addrs: &[SocketAddr],
    server: PublicId,
    room_tag: [u8; 32],
    host: PublicId,
) -> Result<SocketAddr, RendezvousError> {
    let link = node.connect(addrs, server).await?;
    let answer = tokio::time::timeout(ANSWER_WAIT, async {
        let (mut out, mut input) = link.open_control().await?.split();
        out.send(&ClientMsg::ProveEndpoint { room_tag, host }).await?;
        input.recv::<ServerMsg>().await
    })
    .await;
    // An old server cannot read the message and drops the stream, but keeps the link. A link
    // that is gone was lost or closed, which a server of any age can do.
    let link_is_up = link.quic().close_reason().is_none();
    link.close("done");
    match answer {
        Ok(Ok(ServerMsg::Registered { observed })) => Ok(observed),
        Ok(Ok(ServerMsg::Refused(reason))) => Err(RendezvousError::Refused(reason)),
        Ok(Ok(_)) => Err(NetError::Protocol("not an answer to a proof").into()),
        Ok(Err(_)) if link_is_up => Err(RendezvousError::Closed),
        Ok(Err(e)) => Err(e.into()),
        Err(_) => Err(RendezvousError::Timeout),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_proof_is_tried_again_sooner_than_a_good_one_but_not_at_once() {
        let start = Instant::now();
        let mut good = ProofClock::default();
        let mut failed = ProofClock::default();
        assert!(good.due(start), "nothing proven yet");
        good.record(start, &Ok(()));
        failed.record::<()>(start, &Err(RendezvousError::Timeout));
        assert!(!good.due(start) && !failed.due(start));

        let retry = start + PROOF_RETRY;
        assert!(failed.due(retry) && !good.due(retry));
        assert!(good.due(start + PROOF_FRESH));
    }

    #[test]
    fn a_server_without_proofs_is_not_asked_again() {
        let start = Instant::now();
        let mut clock = ProofClock::default();
        clock.record::<()>(start, &Err(RendezvousError::Closed));
        assert!(!clock.due(start + PROOF_FRESH * 10));
    }
}
