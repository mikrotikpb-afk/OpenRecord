//! Waiting for a device thread to open its stream, for a while only.
//!
//! Opening a stream calls the audio service of Windows, which may never
//! answer: a driver that hangs, a device that is going away. The engine
//! opens its streams under its own lock, so a wait without an end stopped
//! every other sound, then the mixer, then the window. The wait ends after
//! [`PATIENCE`]: the source is then one that could not be opened, which the
//! engine tries again later.
//!
//! A thread in such a call cannot be stopped. It is left to end on its own,
//! which it does as soon as Windows answers, since nobody waits for its
//! stream any more. Until then its endpoint is not opened again: each try
//! would leave one more thread behind.

use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError};
use openrecord_application::ports::audio::{AudioDeviceError, AudioEndpointId, StreamFormat};

/// Longest wait for a stream to open. A usual one takes some tens of
/// milliseconds, a Bluetooth headset that wakes up a few seconds.
pub(super) const PATIENCE: Duration = Duration::from_secs(5);

/// The threads left behind by the streams of this program.
pub(super) static LEFT_BEHIND: LeftBehind = LeftBehind::new();

/// A thread nobody waits for any more.
struct Left {
    endpoint: AudioEndpointId,
    has_ended: Box<dyn Fn() -> bool + Send>,
}

/// The threads still in a call Windows has not answered.
pub(super) struct LeftBehind(Mutex<Vec<Left>>);

impl LeftBehind {
    const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    /// Refuse `endpoint` while a thread left behind is still opening it.
    pub(super) fn check(&self, endpoint: &AudioEndpointId) -> Result<(), AudioDeviceError> {
        let mut left = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        left.retain(|thread| !(thread.has_ended)());
        if left.iter().any(|thread| thread.endpoint == *endpoint) {
            return Err(failed("Windows has still not answered an earlier opening"));
        }
        Ok(())
    }

    /// The format `thread` says on `reply` once its stream is open, and the
    /// thread. Waits for at most `within`.
    pub(super) fn wait<T: 'static>(
        &self,
        endpoint: &AudioEndpointId,
        reply: &Receiver<Result<StreamFormat, AudioDeviceError>>,
        thread: JoinHandle<T>,
        within: Duration,
    ) -> Result<(StreamFormat, JoinHandle<T>), AudioDeviceError> {
        match reply.recv_timeout(within) {
            Ok(Ok(format)) => Ok((format, thread)),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(RecvTimeoutError::Disconnected) => {
                let _ = thread.join();
                Err(failed("the device thread exited during set-up"))
            }
            Err(RecvTimeoutError::Timeout) => {
                let mut left = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                left.push(Left {
                    endpoint: endpoint.clone(),
                    has_ended: Box::new(move || thread.is_finished()),
                });
                Err(failed("Windows did not answer in time"))
            }
        }
    }
}

fn failed(message: &str) -> AudioDeviceError {
    AudioDeviceError::Backend {
        backend: super::BACKEND_ID,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use crossbeam_channel::bounded;

    use super::*;

    #[test]
    fn a_silent_windows_is_waited_for_a_while_and_asked_once() {
        let left = LeftBehind::new();
        let (hung, other) = (
            AudioEndpointId("hung".into()),
            AudioEndpointId("other".into()),
        );
        let (reply_tx, reply) = bounded(1);
        let (answer, answered) = bounded::<()>(0);
        // Windows answers when `answer` is dropped.
        let thread = std::thread::spawn(move || {
            let _ = answered.recv();
            drop(reply_tx);
        });
        let within = Duration::from_millis(20);
        let given_up = left.wait(&hung, &reply, thread, within);
        assert!(given_up.is_err(), "the wait ends");
        assert!(left.check(&hung).is_err(), "no second thread meanwhile");
        assert!(left.check(&other).is_ok(), "the other devices open");

        drop(answer);
        let limit = Instant::now() + Duration::from_secs(10);
        while left.check(&hung).is_err() {
            assert!(Instant::now() < limit, "the thread ended");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn why_a_stream_did_not_open_is_told() {
        let left = LeftBehind::new();
        let endpoint = AudioEndpointId("gone".into());
        let (reply_tx, reply) = bounded(1);
        let thread = std::thread::spawn(move || {
            let _ = reply_tx.send(Err(AudioDeviceError::NotFound));
        });
        let told = left.wait(&endpoint, &reply, thread, PATIENCE);
        assert!(matches!(told, Err(AudioDeviceError::NotFound)));
        assert!(left.check(&endpoint).is_ok(), "nothing is left behind");
    }
}
