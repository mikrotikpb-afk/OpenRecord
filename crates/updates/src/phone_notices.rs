//! Notices sent to the user's phone by a Telegram bot of theirs
//! (ADR-0476).
//!
//! Telegram takes the bot's token in the address itself. The address is
//! made for the request alone: no error of the HTTPS client, which could
//! repeat it, leaves this crate, and the app's log keeps the client's own
//! lines out.

use std::fmt;

use openrecord_application::ports::phone_notices::{PhoneAccess, PhoneProblem, PhoneSender};
use serde_json::json;

use crate::chat_api::Api;

/// Telegram's API.
const BASE: &str = "https://api.telegram.org";

/// Sends with the Telegram Bot API.
pub struct TelegramNotices {
    api: Api,
}

impl fmt::Debug for TelegramNotices {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelegramNotices").finish_non_exhaustive()
    }
}

impl TelegramNotices {
    /// Over HTTPS only. Nothing is connected to here.
    #[must_use]
    pub fn new() -> Self {
        Self {
            api: Api::https(BASE),
        }
    }
}

impl Default for TelegramNotices {
    fn default() -> Self {
        Self::new()
    }
}

impl PhoneSender for TelegramNotices {
    fn send(&self, access: &PhoneAccess, text: &str) -> Result<(), PhoneProblem> {
        let path = format!("/bot{}/sendMessage", access.token.expose());
        let mut body = json!({ "chat_id": access.chat, "text": text });
        if let Some(topic) = access.topic {
            body["message_thread_id"] = topic.into();
        }
        match self.api.post_json(&path, &body.to_string()) {
            Some(200..=299) => Ok(()),
            // Telegram says 404 for a token it cannot read.
            Some(401 | 404) => Err(PhoneProblem::BadToken),
            Some(400 | 403) => Err(PhoneProblem::BadChat),
            _ => Err(PhoneProblem::Unreachable),
        }
    }
}

#[cfg(test)]
mod tests {
    use openrecord_application::ports::destinations::Secret;

    use super::*;
    use crate::test_server::{Reply, TestServer};

    /// A stand-in token: no bot has it.
    const TOKEN: &str = "123456:NEVER_A_REAL_TOKEN_0000";

    fn answered(status: u16) -> Result<(), PhoneProblem> {
        let path = format!("/bot{TOKEN}/sendMessage");
        let server = TestServer::start(vec![Reply::status(&path, status)]);
        let sender = TelegramNotices {
            api: Api::plain_http_for_tests(server.url("")),
        };
        let access = PhoneAccess::new(&Secret::new(TOKEN), "-100/7").expect("both are good");
        let sent = sender.send(&access, "A test.");
        let asked = server.requests();
        assert!(asked[0].starts_with("POST /bot"), "{status}");
        sent
    }

    #[test]
    fn what_the_service_answers_is_said() {
        assert_eq!(answered(200), Ok(()));
        assert_eq!(answered(401), Err(PhoneProblem::BadToken));
        assert_eq!(answered(404), Err(PhoneProblem::BadToken));
        assert_eq!(answered(400), Err(PhoneProblem::BadChat));
        assert_eq!(answered(403), Err(PhoneProblem::BadChat));
        assert_eq!(answered(429), Err(PhoneProblem::Unreachable));
        assert_eq!(answered(502), Err(PhoneProblem::Unreachable));
    }

    #[test]
    fn only_https_is_spoken() {
        let sender = TelegramNotices {
            api: Api::https("http://127.0.0.1:9"),
        };
        let access = PhoneAccess::new(&Secret::new(TOKEN), "1").expect("both are good");
        let sent = sender.send(&access, "A test.");
        assert_eq!(sent, Err(PhoneProblem::Unreachable));
    }
}
