//! The sounds of OBS Studio, as inputs of the mixer (ADR-0478).
//!
//! There a sound is a source of a scene, or a device of the whole
//! collection; here it is an input of the mixer, heard whatever the scene.
//! So one that no scene lets be heard comes muted. What a filter does not
//! say has the value the public documentation of the program gives.

use openrecord_application::ports::scene_import::ImportedSound;
use openrecord_application::ports::scene_report::{ImportLine, ImportReason, ImportState};
use openrecord_domain::audio_routing::limits::{MAX_CHAIN_EFFECTS, MAX_GAIN, MAX_SYNC_OFFSET_MS};
use openrecord_domain::audio_routing::{
    CompressorSettings, DenoiseSettings, DeviceRef, Effect, EffectSlot, GateSettings, InputKind,
    LimiterSettings,
};
use serde_json::Value;

use super::{clean_name, flag, lines, number, text, RawFilter, RawSource};

/// How the file says a sound is heard.
#[allow(clippy::struct_excessive_bools)] // each is a field of the file
pub(super) struct RawSound {
    volume: f64,
    /// 0 is the left side, 1 the right one.
    balance: f64,
    muted: bool,
    delay_ms: f64,
    /// The user listens to it.
    monitored: bool,
    /// The user alone hears it.
    alone: bool,
    /// Heard only while a key is held.
    push_to_talk: bool,
    /// Sent to no track.
    no_track: bool,
}

impl RawSound {
    pub(super) fn read(source: &Value) -> Self {
        let monitoring = number(source, "monitoring_type", 0.0);
        Self {
            volume: number(source, "volume", 1.0),
            balance: number(source, "balance", 0.5),
            muted: flag(source, "muted", false),
            delay_ms: number(source, "sync", 0.0) / 1_000_000.0,
            monitored: monitoring > 0.5,
            alone: (0.5..1.5).contains(&monitoring),
            push_to_talk: flag(source, "push-to-talk", false),
            no_track: number(source, "mixers", 255.0) < 0.5,
        }
    }
}

/// The input `raw` becomes, called `name`, and what the report says of it
/// and of its filters. `None` when it is no sound this can bring.
pub(super) fn bring(raw: &RawSource, name: &str) -> Option<(ImportedSound, Vec<ImportLine>)> {
    let heard = raw.sound.as_ref()?;
    let kind = kind(&raw.id, &raw.settings)?;
    let mut line = lines::of_source(raw, name);
    bring_as(&mut line, ImportState::Converted);
    line.reasons.push(ImportReason::InMixer);
    let mut sound = ImportedSound::new(name, kind);
    sound.strip.gain = gain(heard.volume);
    sound.strip.pan = between((heard.balance - 0.5) * 2.0, -1.0, 1.0);
    let most = f64::from(MAX_SYNC_OFFSET_MS);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped
    let delay = heard.delay_ms.round().clamp(0.0, most) as u32;
    sound.sync_offset_ms = delay;
    sound.strip.muted = heard.muted || heard.alone || heard.push_to_talk || heard.no_track;
    let out_of_reach = heard.delay_ms < -0.5 || heard.delay_ms > most + 0.5;
    if heard.monitored || heard.push_to_talk || heard.no_track || out_of_reach {
        line.lose(ImportReason::Hearing);
    }
    let mut told = vec![line];
    for filter in &raw.filters {
        let mut line = lines::of_filter(filter, name);
        add(filter, &mut sound, &mut line);
        told.push(line);
    }
    Some((sound, told))
}

/// What a source of the kind `id` captures. The devices of the other
/// systems are named in ways that were not seen.
fn kind(id: &str, s: &Value) -> Option<InputKind> {
    let device = || {
        let id = text(s, "device_id");
        (!matches!(id, "" | "default")).then(|| DeviceRef {
            endpoint_id: id.to_owned(),
            name_hint: None,
            stable_id: None,
        })
    };
    match id {
        "wasapi_input_capture" => {
            Some(device().map_or(InputKind::DefaultCapture, InputKind::Capture))
        }
        "wasapi_output_capture" => {
            Some(device().map_or(InputKind::DefaultLoopback, InputKind::Loopback))
        }
        "wasapi_process_output_capture" => {
            let executable = clean_name(text(s, "window").rsplit(':').next()?, "");
            (!executable.is_empty()).then_some(InputKind::Application { executable })
        }
        _ => None,
    }
}

/// Bring `filter` to `sound` as an effect, or as a gain. The `line` says
/// what its kind becomes: nothing, until something here stands for it.
fn add(filter: &RawFilter, sound: &mut ImportedSound, line: &mut ImportLine) {
    let base = filter.id.trim_end_matches("_v2");
    if base == "gain_filter" && filter.enabled {
        let more = gain(10.0_f64.powf(number(&filter.settings, "db", 0.0) / 20.0));
        if sound.effects.is_empty() {
            sound.trim = (sound.trim * more).min(MAX_GAIN);
        } else {
            // After an effect, the fader is what comes next.
            sound.strip.gain = (sound.strip.gain * more).min(MAX_GAIN);
        }
        return bring_as(line, ImportState::Converted);
    }
    let Some(effect) = effect(base, &filter.settings) else {
        return;
    };
    if sound.effects.slots.len() == MAX_CHAIN_EFFECTS {
        return lines::leave_out(line, Some(ImportReason::TooMany));
    }
    bring_as(line, ImportState::Converted);
    if matches!(effect, Effect::Denoise(_)) {
        line.lose(ImportReason::Strength);
    }
    sound.effects.slots.push(EffectSlot {
        bypass: !filter.enabled,
        ..EffectSlot::new(effect)
    });
}

fn bring_as(line: &mut ImportLine, state: ImportState) {
    line.state = state;
    line.reasons.clear();
}

fn effect(id: &str, s: &Value) -> Option<Effect> {
    let value = |key: &str, otherwise: f64, low: f64, high: f64| {
        between(number(s, key, otherwise), low, high)
    };
    Some(match id {
        "limiter_filter" => Effect::Limiter(LimiterSettings {
            ceiling_db: value("threshold", -6.0, -60.0, 0.0),
            release_ms: value("release_time", 60.0, 1.0, 5000.0),
            ..LimiterSettings::default()
        }),
        "compressor_filter" => Effect::Compressor(CompressorSettings {
            threshold_db: value("threshold", -18.0, -80.0, 0.0),
            ratio: value("ratio", 10.0, 1.0, 100.0),
            knee_db: 0.0,
            attack_ms: value("attack_time", 6.0, 0.0, 500.0),
            release_ms: value("release_time", 60.0, 1.0, 5000.0),
            makeup_db: value("output_gain", 0.0, -24.0, 36.0),
            ..CompressorSettings::default()
        }),
        "noise_gate_filter" => {
            let open = value("open_threshold", -26.0, -100.0, 0.0);
            let close = value("close_threshold", -32.0, -100.0, 0.0);
            Effect::Gate(GateSettings {
                threshold_db: open,
                hysteresis_db: (open - close).clamp(0.0, 24.0),
                attack_ms: value("attack_time", 25.0, 0.0, 500.0),
                hold_ms: value("hold_time", 200.0, 0.0, 5000.0),
                release_ms: value("release_time", 150.0, 1.0, 5000.0),
                ..GateSettings::default()
            })
        }
        "noise_suppress_filter" => {
            let mut settings = DenoiseSettings::default();
            // The level is that of one method alone.
            if text(s, "method") == "speex" {
                let level = number(s, "suppress_level", -30.0);
                settings.reduction_db = between(-level, 0.0, 60.0);
            }
            Effect::Denoise(settings)
        }
        _ => return None,
    })
}

fn gain(value: f64) -> f32 {
    between(value, 0.0, f64::from(MAX_GAIN))
}

/// `value` between `low` and `high`; `low` when it is no number.
#[allow(clippy::cast_possible_truncation)] // clamped far below what f32 holds
fn between(value: f64, low: f64, high: f64) -> f32 {
    if value.is_finite() {
        value.clamp(low, high) as f32
    } else {
        low as f32
    }
}
