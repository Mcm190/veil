//! Asking someone in the call to verify: the steps of [`AppMessage::Verify`](super::AppMessage).
//!
//! Purpose: one button asks the other person to compare safety numbers, instead of each
//! opening the Security panel and swapping codes. The ask carries the 60 digits the sender's
//! Veil shows, so the receiver's Veil can say at once whether the two devices agree.
//!
//! Invariants:
//! - A message here never marks anyone verified. Both people still read the whole number
//!   aloud, and each marks the other only on their own device, after their own tap.
//! - The digits inside the message prove nothing on their own: someone in the middle could
//!   rewrite them. They only catch two devices that already disagree, early and loudly.
//! - `number` is exactly 60 ASCII digits, or the message is refused as `Malformed`.

use serde::{Deserialize, Serialize};

use super::AppError;

/// Digits in a safety number (`veil_security::safety`).
const DIGITS: usize = 60;

/// Where an ask to verify stands.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyStep {
    /// The sender would like to compare numbers with the receiver.
    Ask,
    /// The sender agreed to an ask from the receiver; both now compare.
    Accept,
    /// The sender said not now.
    Decline,
}

/// Only 60 ASCII digits, nothing else.
pub(super) fn check_number(number: &str) -> Result<(), AppError> {
    if number.len() == DIGITS && number.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err(AppError::Malformed)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use veil_security::Identity;
    use veil_security::frame::{FrameReceiver, FrameSender};

    use super::super::AppMessage;
    use super::*;

    const SECRET: [u8; 32] = [7; 32];

    fn ask(number: &str) -> AppMessage {
        AppMessage::Verify {
            to: [3; 32],
            step: VerifyStep::Ask,
            number: number.to_string(),
        }
    }

    #[test]
    fn an_ask_round_trips_with_its_number() {
        let jo = Identity::generate();
        let mut sender = FrameSender::new(&SECRET, 4, 1).unwrap();
        let mut receiver = FrameReceiver::new(&SECRET, 4).unwrap();
        let message = ask(&"0123456789".repeat(6));
        let sealed = message.seal(&mut sender, &jo).unwrap();
        let (_, plain) = receiver.decrypt(&sealed).unwrap();
        let opened = AppMessage::open(&sealed, &plain, &jo.public(), receiver.binding());
        assert_eq!(opened.unwrap(), message);
    }

    #[test]
    fn only_a_whole_number_is_carried() {
        assert!(ask(&"1".repeat(60)).check().is_ok());
        for bad in ["", "123", &"1".repeat(59), &"1".repeat(61), &format!("{} ", "1".repeat(59))] {
            assert_eq!(ask(bad).check(), Err(AppError::Malformed), "{bad:?}");
        }
        let spaced = "12345 ".repeat(10);
        assert_eq!(ask(spaced.trim()).check(), Err(AppError::Malformed), "digits only");
    }
}
