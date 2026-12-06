//! Who is registered on a rendezvous server, for the participant that runs it.
//!
//! A host runs its own rendezvous for its call. Members reach each other only through it, so
//! a member that is in the call but not registered here cannot be introduced or relayed to.
//! The host reads this to warn about that, instead of guessing from router answers.
//!
//! Invariants:
//! - Keys only. No addresses, rooms of other hosts or relay details leave the server.
//! - Holds the server's state weakly, so it never keeps a stopped server's rooms alive. Once
//!   the server is gone every room reads as empty.

use std::sync::{Arc, Mutex, Weak};

use veil_security::PublicId;

use crate::server::State;

/// A read-only view of the keys registered on one server. Cheap to clone.
#[derive(Clone)]
pub struct Roster(Weak<Mutex<State>>);

impl Roster {
    pub(crate) fn new(state: &Arc<Mutex<State>>) -> Self {
        Self(Arc::downgrade(state))
    }

    /// The keys registered in the room `room_tag` hosted by `host`, the host included. Empty
    /// when the room is not open or the server has stopped.
    pub fn registered(&self, room_tag: [u8; 32], host: PublicId) -> Vec<PublicId> {
        let Some(state) = self.0.upgrade() else {
            return Vec::new();
        };
        let Ok(state) = state.lock() else {
            return Vec::new();
        };
        state
            .rooms
            .get(&(room_tag, host))
            .map(|room| room.members.keys().copied().collect())
            .unwrap_or_default()
    }
}
