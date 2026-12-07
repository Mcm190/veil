//! The session's side of asking someone to verify: sends your ask or answer with the safety
//! number your device shows, and passes on what arrives with whether the numbers agree.
//!
//! Invariants:
//! - Nothing here marks anyone verified; it only carries asks and answers
//!   (`model/verify_ask.rs` holds the rule).
//! - An ask is acted on only when it names this device. Its sender is the signed device the
//!   frame named (`AppMessage::open`), never the link it came on.
//! - `same` compares all 60 digits. A difference is shown, never hidden.

use veil_call::{AppMessage, VerifyStep};
use veil_security::PublicId;
use veil_security::safety::safety_number;

use super::Session;
use crate::engine::view::Said;
use crate::model::verify_ask::Received;

/// The digits of a safety number, without the spaces between groups.
fn digits(number: &str) -> String {
    number.chars().filter(char::is_ascii_digit).collect()
}

impl Session {
    /// Sends an ask (`None`) or your answer to person `id`'s ask.
    pub async fn verify_step(&mut self, id: u32, answer: Option<bool>) {
        let Some(device) = self.ids.device(id) else {
            return;
        };
        let step = match answer {
            None => VerifyStep::Ask,
            Some(true) => VerifyStep::Accept,
            Some(false) => VerifyStep::Decline,
        };
        let number = digits(&safety_number(&self.me, &device));
        self.send_app(&AppMessage::Verify {
            to: device.0,
            step,
            number,
        })
        .await;
    }

    /// An ask or answer from `device`, signed by it.
    pub(super) fn on_verify(&mut self, device: PublicId, to: [u8; 32], step: VerifyStep, number: &str) {
        if to != self.me.0 {
            return;
        }
        let same = digits(&safety_number(&self.me, &device)) == number;
        let step = match step {
            VerifyStep::Ask => Received::Ask,
            VerifyStep::Accept => Received::Accept,
            VerifyStep::Decline => Received::Decline,
        };
        self.shared.push_said(device, Said::Verify { step, same });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_drop_the_spaces_between_groups() {
        assert_eq!(digits("12345 67890"), "1234567890");
        assert_eq!(digits(""), "");
    }
}
