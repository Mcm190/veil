//! Asking someone to verify, as the interface sees it: one ask open at a time, and what each
//! side has said.
//!
//! Purpose: one button sends the ask; the other person sees "<name> wants to verify you" and
//! taps Accept. Both then see the same 60-digit safety number, read it aloud to each other,
//! and each taps Same number on their own device.
//!
//! Invariants:
//! - Nothing here marks anyone verified except [`Call::confirm_verify`] with `matches` true,
//!   which is your own tap, and only when your device and theirs showed the same number. A
//!   message from someone else can open a prompt, never set the label.
//! - When the two devices show different numbers, the comparison says so and offers no way
//!   to mark the person verified.
//! - One ask at a time. An ask from someone you said Not now to is ignored for the rest of
//!   the call, unless you ask them yourself, so nobody can keep prompting you.
//! - An ask is never left hanging: one that is ignored (Not now earlier, or another ask
//!   open) is answered with Decline, and the asker can cancel while waiting, which tells
//!   the other side to close its notice.
//! - In a demo the other side is simulated: an ask is accepted at once.

use super::{Action, Call};

/// Where the open ask stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// You asked; waiting for them.
    Asked,
    /// They asked you; Accept or Not now. `same`: their device shows your number.
    Incoming { same: bool },
    /// Both agreed: read the number aloud. `same` as above.
    Comparing { same: bool },
}

/// The one open ask, with whom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyAsk {
    pub id: u32,
    pub name: String,
    pub stage: Stage,
}

/// What arrived from the other person's device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Received {
    Ask,
    Accept,
    Decline,
}

impl Call {
    /// Asks person `id` to verify with you. Returns whether an ask was opened.
    pub fn ask_verify(&mut self, id: u32) -> bool {
        let Some(person) = self.participants.iter().find(|p| p.id == id && !p.is_you) else {
            return false;
        };
        if self.verify_ask.is_some() || person.safety.is_empty() {
            return false;
        }
        let name = person.name.clone();
        self.verify_declined.retain(|d| *d != id);
        let stage = if self.demo {
            Stage::Comparing { same: true }
        } else {
            self.outbox.push(Action::AskVerify(id));
            Stage::Asked
        };
        self.verify_ask = Some(VerifyAsk { id, name, stage });
        true
    }

    /// Your answer to an incoming ask: Accept opens the comparison, Not now closes it.
    pub fn answer_verify(&mut self, accept: bool) {
        let Some(ask) = self.verify_ask.take() else {
            return;
        };
        let Stage::Incoming { same } = ask.stage else {
            self.verify_ask = Some(ask);
            return;
        };
        self.outbox.push(Action::AnswerVerify(ask.id, accept));
        if accept {
            self.verify_ask = Some(VerifyAsk {
                stage: Stage::Comparing { same },
                ..ask
            });
        } else {
            self.verify_declined.push(ask.id);
        }
    }

    /// Your tap on the comparison: `matches` is Same number. Returns what to tell you.
    pub fn confirm_verify(&mut self, matches: bool) -> Option<String> {
        let ask = self.verify_ask.take()?;
        let Stage::Comparing { same } = ask.stage else {
            self.verify_ask = Some(ask);
            return None;
        };
        let first = ask.name.split_whitespace().next().unwrap_or("They").to_owned();
        if matches && same {
            self.set_verified(ask.id, true);
            Some(format!("{first} is verified"))
        } else {
            Some(format!("{first} is not verified. The numbers did not match."))
        }
    }

    /// Closes the open ask without verifying anyone. An ask still waiting is withdrawn, so
    /// the other person's notice closes too.
    pub fn cancel_verify(&mut self) {
        if let Some(ask) = self.verify_ask.take()
            && ask.stage == Stage::Asked
        {
            self.outbox.push(Action::AnswerVerify(ask.id, false));
        }
    }

    /// Something person `id` sent about verifying; `same` when the number in it is yours.
    /// Returns what to tell you, if anything.
    pub fn verify_received(&mut self, id: u32, name: &str, step: Received, same: bool) -> Option<String> {
        let first = name.split_whitespace().next().unwrap_or(name).to_owned();
        let with_them = self.verify_ask.as_ref().filter(|a| a.id == id).map(|a| a.stage);
        match (step, with_them) {
            // Both asked at once: go straight to comparing.
            (Received::Ask, Some(Stage::Asked)) => {
                self.outbox.push(Action::AnswerVerify(id, true));
                self.open(id, name, Stage::Comparing { same });
                None
            }
            (Received::Ask, None) => {
                if !self.participants.iter().any(|p| p.id == id && !p.is_you) {
                    return None;
                }
                if self.verify_ask.is_none() && !self.verify_declined.contains(&id) {
                    self.open(id, name, Stage::Incoming { same });
                } else {
                    // Ignored: say so, so their ask does not wait forever.
                    self.outbox.push(Action::AnswerVerify(id, false));
                }
                None
            }
            (Received::Accept, Some(Stage::Asked)) => {
                self.open(id, name, Stage::Comparing { same });
                None
            }
            (Received::Decline, Some(Stage::Asked)) => {
                self.verify_ask = None;
                Some(format!("{first} said not now"))
            }
            // They asked again while you still have the comparison open: you are ready.
            (Received::Ask, Some(Stage::Comparing { .. })) => {
                self.outbox.push(Action::AnswerVerify(id, true));
                None
            }
            // They cancelled an ask still on your screen.
            (Received::Decline, Some(Stage::Incoming { .. })) => {
                self.verify_ask = None;
                None
            }
            // They cancelled just as you accepted.
            (Received::Decline, Some(Stage::Comparing { .. })) => {
                self.verify_ask = None;
                Some(format!("{first} cancelled. Nobody was marked verified."))
            }
            _ => None,
        }
    }

    fn open(&mut self, id: u32, name: &str, stage: Stage) {
        self.verify_ask = Some(VerifyAsk {
            id,
            name: name.to_owned(),
            stage,
        });
    }

    /// Drops an ask with someone who left.
    pub(crate) fn tidy_verify(&mut self) {
        let gone = self
            .verify_ask
            .as_ref()
            .is_some_and(|a| !self.participants.iter().any(|p| p.id == a.id));
        if gone {
            self.verify_ask = None;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::Participant;
    use super::*;

    fn call() -> Call {
        let mut call = Call::live("Test".into(), "Jo", true, std::time::Instant::now());
        let mut kenji = call.participants[0].clone();
        kenji.id = 4;
        kenji.is_you = false;
        kenji.name = "Kenji Watanabe".into();
        kenji.safety = "12345 ".repeat(12).trim().to_string();
        call.participants.push(kenji);
        call
    }

    fn kenji(call: &Call) -> &Participant {
        call.participants.iter().find(|p| p.id == 4).unwrap()
    }

    #[test]
    fn asking_then_accepted_then_same_number_verifies_only_on_your_tap() {
        let mut call = call();
        call.ask_verify(4);
        assert_eq!(call.outbox, [Action::AskVerify(4)]);
        call.verify_received(4, "Kenji Watanabe", Received::Accept, true);
        assert_eq!(call.verify_ask.as_ref().unwrap().stage, Stage::Comparing { same: true });
        assert!(!kenji(&call).verified, "accepting is not verifying");
        assert_eq!(call.confirm_verify(true).unwrap(), "Kenji is verified");
        assert!(kenji(&call).verified);
        assert!(call.verify_ask.is_none());
    }

    #[test]
    fn different_numbers_never_verify() {
        let mut call = call();
        call.verify_received(4, "Kenji Watanabe", Received::Ask, false);
        assert_eq!(call.verify_ask.as_ref().unwrap().stage, Stage::Incoming { same: false });
        call.answer_verify(true);
        assert_eq!(call.outbox, [Action::AnswerVerify(4, true)]);
        assert!(call.confirm_verify(true).unwrap().contains("not verified"));
        assert!(!kenji(&call).verified);
    }

    #[test]
    fn messages_alone_never_verify() {
        let mut call = call();
        for step in [Received::Ask, Received::Accept, Received::Decline, Received::Accept] {
            call.verify_received(4, "Kenji", step, true);
        }
        assert!(!kenji(&call).verified);
        assert!(!call.outbox.iter().any(|a| matches!(a, Action::Verify(..))));
    }

    #[test]
    fn not_now_stops_further_prompts_until_you_ask() {
        let mut call = call();
        call.verify_received(4, "Kenji", Received::Ask, true);
        call.answer_verify(false);
        assert!(call.verify_ask.is_none());
        call.verify_received(4, "Kenji", Received::Ask, true);
        assert!(call.verify_ask.is_none(), "ignored");
        call.ask_verify(4);
        assert_eq!(call.verify_ask.as_ref().unwrap().stage, Stage::Asked);
    }

    #[test]
    fn an_ignored_ask_is_declined_so_the_asker_is_not_stuck() {
        let mut call = call();
        call.verify_received(4, "Kenji", Received::Ask, true);
        call.answer_verify(false);
        call.outbox.clear();
        call.verify_received(4, "Kenji", Received::Ask, true);
        assert!(call.verify_ask.is_none());
        assert_eq!(call.outbox, [Action::AnswerVerify(4, false)], "declined list");
        call.outbox.clear();
        let mut sam = kenji(&call).clone();
        sam.id = 5;
        call.participants.push(sam);
        assert!(call.ask_verify(5));
        call.outbox.clear();
        call.verify_received(4, "Kenji", Received::Ask, true);
        assert_eq!(call.verify_ask.as_ref().unwrap().id, 5);
        assert_eq!(call.outbox, [Action::AnswerVerify(4, false)], "busy");
    }

    #[test]
    fn cancelling_a_waiting_ask_frees_you_and_tells_them() {
        let mut me = call();
        assert!(me.ask_verify(4));
        assert!(!me.ask_verify(4), "already open");
        me.cancel_verify();
        assert!(me.verify_ask.is_none());
        assert_eq!(me.outbox, [Action::AskVerify(4), Action::AnswerVerify(4, false)]);
        let mut them = call();
        them.verify_received(4, "Kenji", Received::Ask, true);
        assert!(them.verify_ask.is_some());
        them.verify_received(4, "Kenji", Received::Decline, true);
        assert!(them.verify_ask.is_none(), "their notice closes");
    }

    #[test]
    fn a_cancel_crossing_your_accept_closes_the_comparison() {
        let mut call = call();
        call.verify_received(4, "Kenji", Received::Ask, true);
        call.answer_verify(true);
        let note = call.verify_received(4, "Kenji", Received::Decline, true).unwrap();
        assert!(note.contains("cancelled"));
        assert!(call.verify_ask.is_none());
        assert!(!kenji(&call).verified);
    }

    #[test]
    fn asking_again_while_they_still_compare_is_accepted() {
        let mut call = call();
        call.verify_received(4, "Kenji", Received::Ask, true);
        call.answer_verify(true);
        call.outbox.clear();
        call.verify_received(4, "Kenji", Received::Ask, true);
        assert_eq!(call.outbox, [Action::AnswerVerify(4, true)]);
        assert_eq!(call.verify_ask.as_ref().unwrap().stage, Stage::Comparing { same: true });
    }

    #[test]
    fn crossing_asks_go_straight_to_comparing() {
        let mut call = call();
        call.ask_verify(4);
        call.verify_received(4, "Kenji", Received::Ask, true);
        assert_eq!(call.verify_ask.as_ref().unwrap().stage, Stage::Comparing { same: true });
        assert_eq!(call.outbox, [Action::AskVerify(4), Action::AnswerVerify(4, true)]);
    }

    #[test]
    fn one_ask_at_a_time_and_none_with_strangers() {
        let mut call = call();
        call.verify_received(9, "Nobody", Received::Ask, true);
        assert!(call.verify_ask.is_none(), "not in the call");
        call.ask_verify(4);
        call.verify_received(7, "Other", Received::Ask, true);
        assert_eq!(call.verify_ask.as_ref().unwrap().id, 4);
        assert_eq!(
            call.verify_received(4, "Kenji Watanabe", Received::Decline, true).unwrap(),
            "Kenji said not now"
        );
        assert!(call.verify_ask.is_none());
    }
}
