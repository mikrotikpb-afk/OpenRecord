//! What can be known to be wrong before going live (ADR-0475).
//!
//! [`LiveChecks::check`] looks at the channels that are on, the files of the
//! videos, the sound heard now and the space for a recording. It starts
//! nothing and sends nothing: a server is only connected to, and the
//! connection closed. A report names channels and videos for the user; it is
//! never logged.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use openrecord_domain::platform;
use openrecord_domain::source::SourceKind;
use openrecord_domain::stream::{Destination, Protocol};

use crate::ports::audio_meters::AudioMeterLevels;
use crate::ports::destinations::{
    CredentialKey, CredentialKind, CredentialStore, DestinationRepository,
};
use crate::ports::live_probe::LiveProbe;
use crate::ports::recordings_folder::RecordingsFolderSettings;
use crate::ports::volume_space::VolumeSpaceProbe;
use crate::services::scene::SceneService;

/// How long a server has to answer.
const ANSWER: Duration = Duration::from_secs(4);

/// Under this free space a recording is warned of: about two hours at
/// 20 Mbit/s. A design choice, not a measured figure.
const ROOM: u64 = 20_000_000_000;

/// Under this peak nothing is heard, as for the silence of a stream.
const QUIET_DBFS: f32 = -80.0;

/// Why a channel could not go live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelProblem {
    /// It has no stream key.
    NoKey,
    /// Its server does not answer: no network, or a wrong address.
    NoAnswer,
}

/// A channel that is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelReport {
    /// Its name.
    pub name: String,
    /// What is wrong with it.
    pub problem: Option<ChannelProblem>,
}

/// What was found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveReport {
    /// The channels that are on.
    pub channels: Vec<ChannelReport>,
    /// The names of the videos whose file is not there.
    pub missing: Vec<String>,
    /// Whether something is heard now; `None` while nothing is measured.
    pub sound: Option<bool>,
    /// Whether a recording has room; `None` when it could not be read.
    pub room: Option<bool>,
}

impl LiveReport {
    /// Whether nothing known would spoil the stream. A silence does not
    /// count: nobody speaks yet, or the video brings its own sound.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        !self.channels.is_empty()
            && self.channels.iter().all(|one| one.problem.is_none())
            && self.missing.is_empty()
            && self.room != Some(false)
    }
}

/// Looks at what a stream needs (see the module).
#[derive(Clone)]
pub struct LiveChecks {
    /// The channels.
    pub destinations: Arc<dyn DestinationRepository>,
    /// Their keys: only whether one is there is read.
    pub credentials: Arc<dyn CredentialStore>,
    /// The videos.
    pub scenes: Arc<SceneService>,
    /// What is heard.
    pub levels: Arc<dyn AudioMeterLevels>,
    /// Where a recording goes.
    pub folder: Arc<dyn RecordingsFolderSettings>,
    /// The space there.
    pub space: Arc<dyn VolumeSpaceProbe>,
    /// The files and the servers.
    pub probe: Arc<dyn LiveProbe>,
}

impl std::fmt::Debug for LiveChecks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveChecks").finish_non_exhaustive()
    }
}

impl LiveChecks {
    /// Look at everything now. Blocks on the disk and the network.
    #[must_use]
    pub fn check(&self) -> LiveReport {
        // A list that cannot be read has no channel to go live on.
        let channels = self.destinations.list().unwrap_or_default();
        let on = channels.iter().filter(|channel| channel.enabled);
        LiveReport {
            channels: on.map(|channel| self.channel(channel)).collect(),
            missing: self.missing(),
            sound: self.sound(),
            room: self.room(),
        }
    }

    fn channel(&self, channel: &Destination) -> ChannelReport {
        let info = platform::find(&channel.platform);
        let needs_key = info.is_some_and(|info| !info.is_custom() && !info.is_plugin());
        let key = CredentialKey {
            destination: channel.id,
            kind: CredentialKind::StreamKey,
        };
        let has_key = || matches!(self.credentials.load(key), Ok(Some(_)));
        let url = channel.ingest_url.as_deref();
        let url = url.or_else(|| info?.default_url(channel.protocol));
        let server = url.and_then(|url| server(url, channel.protocol));
        let problem = if needs_key && !has_key() {
            Some(ChannelProblem::NoKey)
        } else {
            server
                .filter(|(host, port)| !self.probe.answers(host, *port, ANSWER))
                .map(|_| ChannelProblem::NoAnswer)
        };
        ChannelReport {
            name: channel.channel.clone(),
            problem,
        }
    }

    fn missing(&self) -> Vec<String> {
        let scenes = self.scenes.snapshot();
        let gone = |file: &String| !self.probe.is_file(Path::new(file));
        let sources = scenes.sources().iter();
        sources
            .filter(|source| match &source.kind {
                SourceKind::VideoFile(video) => video.file.as_ref().is_some_and(gone),
                SourceKind::MediaPlaylist(list) => list.files.iter().any(gone),
                _ => false,
            })
            .map(|source| source.name.clone())
            .collect()
    }

    fn sound(&self) -> Option<bool> {
        let mut levels = Vec::new();
        self.levels.levels(&mut levels);
        let heard = levels.iter().any(|meter| {
            let channels = usize::from(meter.channels).min(meter.peak_dbfs.len());
            let peaks = &meter.peak_dbfs[..channels];
            peaks.iter().any(|peak| *peak > QUIET_DBFS)
        });
        (!levels.is_empty()).then_some(heard)
    }

    fn room(&self) -> Option<bool> {
        let folder = self.folder.state().ok()?.folder?;
        let space = self.space.space(&folder).ok()?;
        Some(space.available >= ROOM)
    }
}

/// The host and the port `url` connects to, when it takes connections: SRT
/// and plugins do not.
fn server(url: &str, protocol: Protocol) -> Option<(String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let usual = match protocol {
        Protocol::Rtmp => 1935,
        Protocol::Whip if scheme.eq_ignore_ascii_case("http") => 80,
        Protocol::Rtmps | Protocol::Whip => 443,
        Protocol::Srt | Protocol::Plugin => return None,
    };
    let authority = rest.split(['/', '?']).next()?;
    let (host, port) = match authority.rsplit_once(':') {
        // The colons of an address in brackets are its own.
        Some((host, port)) if !port.ends_with(']') => (host, port.parse().ok()?),
        _ => (authority, usual),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    (!host.is_empty()).then(|| (host.to_owned(), port))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use openrecord_domain::ids::DestinationId;
    use openrecord_domain::platform::PlatformId;
    use openrecord_domain::source::VideoFile;

    use super::*;
    use crate::in_memory::{
        InMemoryCredentialStore, InMemoryDestinationRepository, UnavailableRecordingsFolder,
    };
    use crate::ports::audio_meters::NoMeterLevels;
    use crate::ports::destinations::Secret;
    use crate::ports::volume_space::{VolumeSpace, VolumeSpaceError};

    /// Servers that answer or not, and one file that is there.
    #[derive(Default)]
    struct Probe {
        answers: bool,
        asked: Mutex<Vec<(String, u16)>>,
    }

    impl LiveProbe for Probe {
        fn is_file(&self, file: &Path) -> bool {
            file == Path::new("there.mp4")
        }

        fn answers(&self, host: &str, port: u16, _: Duration) -> bool {
            self.asked.lock().unwrap().push((host.to_owned(), port));
            self.answers
        }
    }

    struct NoSpace;

    impl VolumeSpaceProbe for NoSpace {
        fn space(&self, _: &Path) -> Result<VolumeSpace, VolumeSpaceError> {
            Err(VolumeSpaceError::Unreadable)
        }
    }

    fn channel(id: u64, enabled: bool) -> Destination {
        Destination {
            id: DestinationId::from_raw(id),
            platform: PlatformId::new("twitch"),
            channel: format!("channel {id}"),
            protocol: Protocol::Rtmp,
            ingest_url: Some("rtmp://server.example/app".to_owned()),
            enabled,
        }
    }

    fn checks(channels: Vec<Destination>, answers: bool) -> (LiveChecks, Arc<Probe>) {
        let probe = Arc::new(Probe {
            answers,
            ..Probe::default()
        });
        let checks = LiveChecks {
            destinations: Arc::new(InMemoryDestinationRepository::with(channels)),
            credentials: Arc::new(InMemoryCredentialStore::default()),
            scenes: Arc::new(SceneService::in_memory()),
            levels: Arc::new(NoMeterLevels),
            folder: Arc::new(UnavailableRecordingsFolder),
            space: Arc::new(NoSpace),
            probe: Arc::clone(&probe) as _,
        };
        (checks, probe)
    }

    fn give_key(checks: &LiveChecks, id: u64) {
        let key = CredentialKey {
            destination: DestinationId::from_raw(id),
            kind: CredentialKind::StreamKey,
        };
        let secret = Secret::new("a key");
        checks.credentials.store(key, &secret).unwrap();
    }

    #[test]
    fn only_the_channels_that_are_on_are_looked_at() {
        let (checks, probe) = checks(vec![channel(1, true), channel(2, false)], true);
        let problem = |checks: &LiveChecks| checks.check().channels[0].problem;
        assert_eq!(problem(&checks), Some(ChannelProblem::NoKey));
        assert!(probe.asked.lock().unwrap().is_empty(), "no use yet");
        give_key(&checks, 1);
        let report = checks.check();
        assert_eq!(report.channels.len(), 1);
        assert!(report.is_ready(), "what is not known spoils nothing");
        let asked = probe.asked.lock().unwrap().clone();
        assert_eq!(asked, [("server.example".to_owned(), 1935)]);
    }

    #[test]
    fn a_server_that_does_not_answer_is_told() {
        let (checks, _) = checks(vec![channel(1, true)], false);
        give_key(&checks, 1);
        let report = checks.check();
        assert_eq!(report.channels[0].problem, Some(ChannelProblem::NoAnswer));
        assert!(!report.is_ready());
    }

    #[test]
    fn no_channel_is_not_ready() {
        let (checks, _) = checks(vec![channel(1, false)], true);
        assert!(!checks.check().is_ready());
    }

    #[test]
    fn a_video_whose_file_is_gone_is_named() {
        let (checks, _) = checks(Vec::new(), true);
        let scene = checks.scenes.add_scene(Some("Show")).unwrap();
        for (name, file) in [
            ("Here", Some("there.mp4")),
            ("Gone", Some("gone.mp4")),
            ("Not chosen", None),
        ] {
            let video = SourceKind::VideoFile(VideoFile {
                file: file.map(str::to_owned),
                ..VideoFile::default()
            });
            checks.scenes.add_source(scene, video, Some(name)).unwrap();
        }
        assert_eq!(checks.check().missing, ["Gone"]);
    }

    #[test]
    fn a_silence_does_not_keep_from_going_live() {
        let report = LiveReport {
            channels: vec![ChannelReport {
                name: "One".to_owned(),
                problem: None,
            }],
            sound: Some(false),
            room: Some(true),
            ..LiveReport::default()
        };
        assert!(report.is_ready());
        let full = LiveReport {
            room: Some(false),
            ..report
        };
        assert!(!full.is_ready());
    }

    #[test]
    fn the_server_of_an_address_is_read() {
        let at = |host: &str, port| Some((host.to_owned(), port));
        assert_eq!(server("rtmp://a.b/live", Protocol::Rtmp), at("a.b", 1935));
        assert_eq!(server("rtmps://a.b:444/x", Protocol::Rtmps), at("a.b", 444));
        assert_eq!(server("rtmp://[::1]/live", Protocol::Rtmp), at("::1", 1935));
        assert_eq!(server("rtmp://[::1]:99/x", Protocol::Rtmp), at("::1", 99));
        assert_eq!(server("https://a.b?c=d:e", Protocol::Whip), at("a.b", 443));
        assert_eq!(server("http://local/x", Protocol::Whip), at("local", 80));
        assert_eq!(server("srt://a.b:9000", Protocol::Srt), None);
        assert_eq!(server("nothing", Protocol::Rtmp), None);
    }
}
