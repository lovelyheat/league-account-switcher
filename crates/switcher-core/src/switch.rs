//! The switch flow. An account with a saved sign-in is switched in one click: the app restores it
//! and starts Riot Client. An account without one gets a first sign-in: the app clears Riot
//! Client's sign-in, starts it, and saves the new sign-in once the person confirms the account.
//! Anything that needs the person's agreement stops the flow at `Ask` before anything changes.

use crate::account::AccountId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Restore the saved sign-in.
    Restore,
    /// Sign in fresh, then save that sign-in.
    SignIn,
}

/// A question the switch can't answer for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    CloseMatch,
    /// Riot Client is signed in to an account no profile has saved. The PUUID, when known, binds
    /// the answer to that account.
    ReplaceUnsaved {
        puuid: Option<String>,
    },
    /// Riot Client is already signed in to the target.
    Restart,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Closing, restoring or starting in the background.
    Working,
    Ask(Ask),
    /// Riot Client shows its sign-in screen; waiting for the person.
    SignIn,
    /// The person said Riot Client shows another account.
    WrongAccount,
    Failed(String),
}

/// How a background step ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    SignIn,
    Ask(Ask),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flow {
    pub target: AccountId,
    pub mode: Mode,
    pub step: Step,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begin {
    /// Start the background step for this account.
    Start,
    /// This account's switch is already under way: a second press does nothing.
    AlreadyOpen,
    /// Another account's switch is under way. Finish or cancel it first.
    Busy,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switcher {
    flow: Option<Flow>,
}

impl Switcher {
    pub fn flow(&self) -> Option<&Flow> {
        self.flow.as_ref()
    }

    pub fn target(&self) -> Option<&AccountId> {
        self.flow.as_ref().map(|f| &f.target)
    }

    pub fn is_working(&self) -> bool {
        matches!(self.flow, Some(Flow { step: Step::Working, .. }))
    }

    pub fn begin(&mut self, id: &AccountId, mode: Mode) -> Begin {
        match &self.flow {
            Some(f) if &f.target == id => Begin::AlreadyOpen,
            Some(_) => Begin::Busy,
            None => {
                self.flow = Some(Flow { target: id.clone(), mode, step: Step::Working });
                Begin::Start
            }
        }
    }

    /// Lands a background step's result. One for an account no longer being switched, or that
    /// comes when nothing is working, is dropped.
    pub fn settle(&mut self, id: &AccountId, outcome: Outcome) -> bool {
        let Some(f) = &mut self.flow else { return false };
        if &f.target != id || f.step != Step::Working {
            return false;
        }
        f.step = match outcome {
            Outcome::Done => {
                self.flow = None;
                return true;
            }
            Outcome::SignIn => Step::SignIn,
            Outcome::Ask(ask) => Step::Ask(ask),
            Outcome::Failed(e) => Step::Failed(e),
        };
        true
    }

    /// The person agreed to the question. Returns it, and the step to run again.
    pub fn agree(&mut self) -> Option<(Ask, Mode)> {
        let f = self.flow.as_mut()?;
        let Step::Ask(ask) = &f.step else { return None };
        let ask = ask.clone();
        f.step = Step::Working;
        Some((ask, f.mode))
    }

    /// Back to working after a failure. Returns the step to run again.
    pub fn retry(&mut self) -> Option<Mode> {
        let f = self.flow.as_mut()?;
        if !matches!(f.step, Step::Failed(_)) {
            return None;
        }
        f.step = Step::Working;
        Some(f.mode)
    }

    /// Starts over with a fresh sign-in, for a saved sign-in Riot no longer accepts.
    pub fn sign_in_again(&mut self) -> bool {
        match &mut self.flow {
            Some(f) if f.step != Step::Working => {
                (f.mode, f.step) = (Mode::SignIn, Step::Working);
                true
            }
            _ => false,
        }
    }

    pub fn wrong_account(&mut self) {
        if let Some(f) = &mut self.flow
            && f.step == Step::SignIn
        {
            f.step = Step::WrongAccount;
        }
    }

    /// The account the person says is signed in, while the flow waits for that answer. The flow
    /// stays open until `finish`, so a failed save can be retried.
    pub fn confirmable(&self) -> Option<&AccountId> {
        match &self.flow {
            Some(Flow { target, step: Step::SignIn | Step::WrongAccount, .. }) => Some(target),
            _ => None,
        }
    }

    pub fn finish(&mut self) {
        self.flow = None;
    }

    /// Closes the flow unless a background step is changing Riot's files right now.
    pub fn cancel(&mut self) -> bool {
        if self.is_working() {
            return false;
        }
        self.flow = None;
        true
    }

    /// Drops the flow when its account is removed.
    pub fn forget(&mut self, id: &AccountId) {
        if self.target() == Some(id) {
            self.flow = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> AccountId {
        AccountId(s.into())
    }

    #[test]
    fn a_second_press_does_not_start_twice() {
        let mut s = Switcher::default();
        assert_eq!(s.begin(&id("a"), Mode::Restore), Begin::Start);
        assert_eq!(s.begin(&id("a"), Mode::Restore), Begin::AlreadyOpen);
        assert_eq!(s.begin(&id("b"), Mode::SignIn), Begin::Busy);
        assert!(s.is_working());
        assert_eq!(s.confirmable(), None, "nothing to confirm before the client is up");
    }

    #[test]
    fn a_restore_closes_the_flow_when_done() {
        let mut s = Switcher::default();
        s.begin(&id("a"), Mode::Restore);
        assert!(s.settle(&id("a"), Outcome::Done));
        assert_eq!(s.flow(), None);
    }

    #[test]
    fn a_sign_in_waits_for_the_person() {
        let mut s = Switcher::default();
        s.begin(&id("a"), Mode::SignIn);
        assert!(s.settle(&id("a"), Outcome::SignIn));
        assert_eq!(s.confirmable(), Some(&id("a")), "the person still has to confirm");
        s.wrong_account();
        assert_eq!(s.flow().unwrap().step, Step::WrongAccount);
        assert_eq!(s.confirmable(), Some(&id("a")));
        s.finish();
        assert_eq!(s.flow(), None);
    }

    #[test]
    fn a_question_runs_the_same_step_again_once_agreed() {
        let mut s = Switcher::default();
        s.begin(&id("a"), Mode::Restore);
        let ask = Ask::ReplaceUnsaved { puuid: None };
        s.settle(&id("a"), Outcome::Ask(ask.clone()));
        assert!(!s.is_working());
        assert_eq!(s.agree(), Some((ask, Mode::Restore)));
        assert!(s.is_working());
        assert_eq!(s.agree(), None, "only one answer per question");
    }

    #[test]
    fn stale_or_cancelled_results_are_dropped() {
        let mut s = Switcher::default();
        s.begin(&id("a"), Mode::SignIn);
        assert!(!s.cancel(), "a running step can't be cancelled");
        s.settle(&id("a"), Outcome::Failed("x".into()));
        assert!(s.cancel());
        assert!(!s.settle(&id("a"), Outcome::Done));
        s.begin(&id("b"), Mode::Restore);
        assert!(!s.settle(&id("a"), Outcome::Done));
        assert!(s.settle(&id("b"), Outcome::Failed("not found".into())));
        assert!(!s.settle(&id("b"), Outcome::Done), "only one answer lands");
        assert_eq!(s.retry(), Some(Mode::Restore));
        assert_eq!(s.retry(), None);
    }

    #[test]
    fn signing_in_again_switches_the_mode() {
        let mut s = Switcher::default();
        s.begin(&id("a"), Mode::Restore);
        assert!(!s.sign_in_again(), "not while working");
        s.settle(&id("a"), Outcome::Failed("expired".into()));
        assert!(s.sign_in_again());
        assert_eq!(s.flow().unwrap().mode, Mode::SignIn);
        assert!(s.is_working());
    }

    #[test]
    fn removing_the_target_ends_its_flow_only() {
        let mut s = Switcher::default();
        s.begin(&id("a"), Mode::Restore);
        s.forget(&id("b"));
        assert!(s.flow().is_some());
        s.forget(&id("a"));
        assert!(s.flow().is_none());
    }
}
