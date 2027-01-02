//! Notices sent to the user's phone, through a bot of theirs (ADR-0476).
//!
//! The bot's token gives the bot away: it is a [`Secret`], and no error,
//! log or `Debug` of this module repeats it.

use thiserror::Error;

use super::destinations::Secret;

/// The shortest second part of a token that is taken.
const KEY_BYTES: usize = 20;

/// Who sends, and where to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneAccess {
    /// The bot's token.
    pub token: Secret,
    /// The chat's number, or the `@name` of a public one.
    pub chat: String,
    /// The topic of a group that has topics.
    pub topic: Option<u64>,
}

impl PhoneAccess {
    /// `token`, and the chat typed as `-100123`, `@name`, or with the topic
    /// of a group, `-100123/45`.
    ///
    /// # Errors
    ///
    /// [`PhoneProblem::BadToken`] or [`PhoneProblem::BadChat`] when one of
    /// them does not look like what it should be.
    pub fn new(token: &Secret, chat: &str) -> Result<Self, PhoneProblem> {
        let token = token.expose().trim();
        let (bot, key) = token.split_once(':').ok_or(PhoneProblem::BadToken)?;
        // It is put in an address: nothing else may be in it.
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-');
        if !is_number(bot) || key.len() < KEY_BYTES || !key.bytes().all(plain) {
            return Err(PhoneProblem::BadToken);
        }
        let (chat, topic) = match chat.trim().split_once('/') {
            Some((chat, topic)) => (chat, Some(topic)),
            None => (chat.trim(), None),
        };
        let known = match chat.strip_prefix('@') {
            Some(name) => !name.is_empty() && name.bytes().all(plain),
            None => is_number(chat.strip_prefix('-').unwrap_or(chat)),
        };
        match topic.map(str::parse).transpose() {
            Ok(topic) if known => Ok(Self {
                token: Secret::new(token),
                chat: chat.to_owned(),
                topic,
            }),
            _ => Err(PhoneProblem::BadChat),
        }
    }
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Why a notice did not reach the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PhoneProblem {
    /// The token is not one, or no bot has it.
    #[error("the bot token is not valid")]
    BadToken,
    /// There is no such chat, or the bot is not in it.
    #[error("the bot cannot write in this chat")]
    BadChat,
    /// The service did not answer: trying later may help.
    #[error("the service could not be reached")]
    Unreachable,
    /// The credential store failed.
    #[error("the token could not be saved or read")]
    NotKept,
}

/// Sends a notice; blocks on the network.
pub trait PhoneSender: Send + Sync {
    /// Send `text` once.
    ///
    /// # Errors
    ///
    /// Why it was not taken.
    fn send(&self, access: &PhoneAccess, text: &str) -> Result<(), PhoneProblem>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in token: no bot has it.
    const TOKEN: &str = "123456:NEVER_A_REAL_TOKEN_0000";

    fn read(token: &str, chat: &str) -> Result<(String, Option<u64>), PhoneProblem> {
        PhoneAccess::new(&Secret::new(token), chat).map(|access| (access.chat, access.topic))
    }

    #[test]
    fn a_chat_is_a_number_or_a_name_with_or_without_a_topic() {
        assert_eq!(read(TOKEN, " -100123 "), Ok(("-100123".into(), None)));
        assert_eq!(read(TOKEN, "-100123/45"), Ok(("-100123".into(), Some(45))));
        assert_eq!(read(TOKEN, "@a_chat"), Ok(("@a_chat".into(), None)));
        for chat in ["", "-", "@", "a chat", "12/", "12/x", "1&2"] {
            assert_eq!(read(TOKEN, chat), Err(PhoneProblem::BadChat), "{chat}");
        }
    }

    #[test]
    fn a_token_that_would_change_the_address_is_refused() {
        for token in [
            "",
            "123456",
            "123456:short",
            "x:NEVER_A_REAL_TOKEN_0000",
            "123456:NEVER/A/REAL/TOKEN/0000",
        ] {
            assert_eq!(read(token, "1"), Err(PhoneProblem::BadToken), "{token}");
        }
    }

    #[test]
    fn debug_never_prints_the_token() {
        let access = PhoneAccess::new(&Secret::new(TOKEN), "1").expect("both are good");
        assert!(!format!("{access:?}").contains("NEVER"));
    }
}
