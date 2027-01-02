//! What goes wrong, told on the user's phone (ADR-0476): a recorded show
//! goes live with nobody in front of the computer.
//!
//! The token and the chat live together in the credential store, beside the
//! channels' keys, under an identifier no channel gets. Nothing is sent
//! until the user saved them, and they are saved only once a test message
//! arrived.

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use openrecord_domain::ids::DestinationId;
use tracing::warn;

use crate::errors::ApplicationError;
use crate::ports::destinations::{
    CredentialKey, CredentialKind, CredentialStore, DestinationRepository, Secret,
};
use crate::ports::phone_notices::{PhoneAccess, PhoneProblem, PhoneSender};

/// Where the token and the chat live in the credential store. Channels are
/// numbered from 1 and the relay has 0: none comes to the last number.
pub const PHONE_CREDENTIAL: CredentialKey = CredentialKey {
    destination: DestinationId::from_raw(u64::MAX),
    kind: CredentialKind::StreamKey,
};

/// Most notices on their way at once: a fault that repeats never grows the
/// number of threads.
const MOST_UNDER_WAY: usize = 4;

/// How long to wait before each further try of a notice: a network that is
/// down is often what the notice is about.
const WAITS: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
];

/// Sends notices to the phone.
pub struct PhoneNotices {
    destinations: Arc<dyn DestinationRepository>,
    credentials: Arc<dyn CredentialStore>,
    sender: Arc<dyn PhoneSender>,
    under_way: AtomicUsize,
    waits: [Duration; 3],
}

impl fmt::Debug for PhoneNotices {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhoneNotices")
            .field("under_way", &self.under_way)
            .finish_non_exhaustive()
    }
}

impl PhoneNotices {
    /// Notices sent with `sender`, as kept in `credentials`, which
    /// `destinations` names.
    pub fn new(
        destinations: Arc<dyn DestinationRepository>,
        credentials: Arc<dyn CredentialStore>,
        sender: Arc<dyn PhoneSender>,
    ) -> Self {
        Self {
            destinations,
            credentials,
            sender,
            under_way: AtomicUsize::new(0),
            waits: WAITS,
        }
    }

    /// Whether the user set it up. Blocks on the credential store.
    ///
    /// # Errors
    ///
    /// [`PhoneProblem::NotKept`] when the store cannot be read.
    pub fn is_set(&self) -> Result<bool, PhoneProblem> {
        self.access().map(|access| access.is_some())
    }

    /// Send `test` with `token` to `chat`, and keep both once it arrived.
    /// Blocks on the network and on the credential store.
    ///
    /// # Errors
    ///
    /// Why it did not arrive, or was not kept; what was kept before is left
    /// as it was.
    pub fn set(&self, token: &Secret, chat: &str, test: &str) -> Result<(), PhoneProblem> {
        let access = PhoneAccess::new(token, chat)?;
        self.sender.send(&access, test)?;
        // The store is named by the list of channels: one never saved would
        // have another name at the next start.
        self.destinations.keep().map_err(|e| not_kept(&e))?;
        let both = format!("{}\n{}", access.token.expose(), chat.trim());
        self.credentials
            .store(PHONE_CREDENTIAL, &Secret::new(both))
            .map_err(|e| not_kept(&e))
    }

    /// Forget the token and the chat.
    ///
    /// # Errors
    ///
    /// [`PhoneProblem::NotKept`] when the store refuses.
    pub fn forget(&self) -> Result<(), PhoneProblem> {
        self.credentials
            .delete(PHONE_CREDENTIAL)
            .map_err(|e| not_kept(&e))
    }

    /// Send `text` from a thread of its own, if the user set it up. Returns
    /// at once; whether it arrived is not told.
    pub fn tell(self: &Arc<Self>, text: String) {
        if self.under_way.fetch_add(1, Ordering::AcqRel) >= MOST_UNDER_WAY {
            self.under_way.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        let this = Arc::clone(self);
        let started = thread::Builder::new()
            .name("openrecord-phone".to_owned())
            .spawn(move || {
                if let Err(problem) = this.deliver(&text) {
                    warn!(%problem, "a notice did not reach the phone");
                }
                this.under_way.fetch_sub(1, Ordering::AcqRel);
            });
        if started.is_err() {
            self.under_way.fetch_sub(1, Ordering::AcqRel);
        }
    }

    /// Send `text`, again later while the service cannot be reached.
    fn deliver(&self, text: &str) -> Result<(), PhoneProblem> {
        let Some(access) = self.access()? else {
            return Ok(());
        };
        for wait in self.waits {
            match self.sender.send(&access, text) {
                Err(PhoneProblem::Unreachable) => thread::sleep(wait),
                done => return done,
            }
        }
        self.sender.send(&access, text)
    }

    fn access(&self) -> Result<Option<PhoneAccess>, PhoneProblem> {
        let kept = self.credentials.load(PHONE_CREDENTIAL);
        let Some(both) = kept.map_err(|e| not_kept(&e))? else {
            return Ok(None);
        };
        match both.expose().split_once('\n') {
            Some((token, chat)) => PhoneAccess::new(&Secret::new(token), chat).map(Some),
            None => Err(PhoneProblem::NotKept),
        }
    }
}

/// The store's own words stay in the log.
fn not_kept(error: &ApplicationError) -> PhoneProblem {
    warn!(%error, "the phone notices could not be kept or read");
    PhoneProblem::NotKept
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::in_memory::{InMemoryCredentialStore, InMemoryDestinationRepository};

    /// A stand-in token: no bot has it.
    const TOKEN: &str = "123456:NEVER_A_REAL_TOKEN_0000";

    /// Answers each message with the last of `answers`, then takes all.
    #[derive(Default)]
    struct Sender {
        answers: Mutex<Vec<PhoneProblem>>,
        sent: Mutex<Vec<String>>,
    }

    impl PhoneSender for Sender {
        fn send(&self, access: &PhoneAccess, text: &str) -> Result<(), PhoneProblem> {
            let line = format!("{} {text}", access.chat);
            self.sent.lock().unwrap().push(line);
            self.answers.lock().unwrap().pop().map_or(Ok(()), Err)
        }
    }

    fn notices(answers: Vec<PhoneProblem>) -> (PhoneNotices, Arc<Sender>) {
        let sender = Arc::new(Sender {
            answers: Mutex::new(answers),
            ..Sender::default()
        });
        let notices = PhoneNotices {
            waits: [Duration::ZERO; 3],
            ..PhoneNotices::new(
                Arc::new(InMemoryDestinationRepository::default()),
                Arc::new(InMemoryCredentialStore::default()),
                Arc::clone(&sender) as _,
            )
        };
        (notices, sender)
    }

    fn sent(sender: &Sender) -> Vec<String> {
        sender.sent.lock().unwrap().clone()
    }

    #[test]
    fn nothing_is_sent_until_it_is_set_up_and_after_it_is_forgotten() {
        let (notices, sender) = notices(Vec::new());
        assert_eq!(notices.is_set(), Ok(false));
        assert_eq!(notices.deliver("lost"), Ok(()));
        assert_eq!(sent(&sender), [""; 0]);

        let token = Secret::new(TOKEN);
        assert_eq!(notices.set(&token, " -100/7 ", "test"), Ok(()));
        assert_eq!(notices.is_set(), Ok(true));
        assert_eq!(notices.deliver("lost"), Ok(()));
        assert_eq!(sent(&sender), ["-100 test", "-100 lost"]);

        assert_eq!(notices.forget(), Ok(()));
        assert_eq!(notices.deliver("lost"), Ok(()));
        assert_eq!(sent(&sender).len(), 2);
    }

    #[test]
    fn a_test_that_does_not_arrive_keeps_nothing() {
        let (notices, _) = notices(vec![PhoneProblem::BadChat]);
        let set = notices.set(&Secret::new(TOKEN), "-100", "test");
        assert_eq!(set, Err(PhoneProblem::BadChat));
        assert_eq!(notices.is_set(), Ok(false));
    }

    #[test]
    fn a_network_that_is_down_is_tried_again_and_a_refusal_is_not() {
        let (notices, sender) = notices(Vec::new());
        notices
            .set(&Secret::new(TOKEN), "1", "test")
            .expect("it arrives");
        *sender.answers.lock().unwrap() = vec![PhoneProblem::Unreachable; 2];
        assert_eq!(notices.deliver("lost"), Ok(()));
        assert_eq!(sent(&sender).len(), 4);

        *sender.answers.lock().unwrap() = vec![PhoneProblem::BadToken];
        assert_eq!(notices.deliver("lost"), Err(PhoneProblem::BadToken));
        assert_eq!(sent(&sender).len(), 5);
    }
}
