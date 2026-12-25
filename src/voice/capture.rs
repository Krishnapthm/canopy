//! The microphone, on its own thread: the chosen input or the system's default, mixed to mono and resampled to
//! [`super::RATE`] as little-endian 16-bit samples. It closes the moment `stop`'s sender goes, and
//! that closes the audio channel. Audio stays in memory.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};

use super::session::Update;
use super::{Problem, RATE};

/// An input the user can pick.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Microphone {
    /// What `voice.microphone` holds: stable across restarts.
    pub id: String,
    pub name: String,
}

/// The inputs connected now. Asks the system, so call it off the UI thread and only when a list
/// is about to be shown.
pub fn microphones() -> Vec<Microphone> {
    let Ok(devices) = cpal::default_host().input_devices() else { return vec![] };
    devices.filter_map(|d| Some(Microphone { id: d.id().ok()?.to_string(), name: d.to_string() })).collect()
}

/// `microphone`: an id, or empty for the system's default.
pub fn start(microphone: String, audio: SyncSender<Vec<u8>>, stop: Receiver<()>, updates: async_channel::Sender<Update>, cancel: Arc<AtomicBool>) {
    std::thread::spawn(move || match open(&microphone, audio, updates.clone()) {
        Ok(stream) => {
            let _ = stop.recv();
            drop(stream);
        }
        Err(problem) => {
            cancel.store(true, Ordering::Relaxed);
            let _ = updates.try_send(Update::Failed(problem));
        }
    });
}

fn problem(e: cpal::Error) -> Problem {
    if e.kind() == ErrorKind::PermissionDenied { Problem::MicDenied } else { Problem::MicMissing(e.to_string()) }
}

fn open(microphone: &str, audio: SyncSender<Vec<u8>>, updates: async_channel::Sender<Update>) -> Result<cpal::Stream, Problem> {
    let host = cpal::default_host();
    let chosen = microphone.parse().ok().and_then(|id| host.device_by_id(&id));
    if chosen.is_none() && !microphone.is_empty() { let _ = updates.try_send(Update::MicFallback); }
    let device = chosen.or_else(|| host.default_input_device()).ok_or_else(|| Problem::MicMissing("no input device".into()))?;
    let config = device.default_input_config().map_err(problem)?;
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config.config(), audio, updates),
        SampleFormat::I16 => build::<i16>(&device, config.config(), audio, updates),
        SampleFormat::I32 => build::<i32>(&device, config.config(), audio, updates),
        SampleFormat::U16 => build::<u16>(&device, config.config(), audio, updates),
        other => return Err(Problem::MicMissing(format!("unsupported sample format {other}"))),
    }?;
    stream.play().map_err(problem)?;
    Ok(stream)
}

fn build<T>(device: &cpal::Device, config: cpal::StreamConfig, audio: SyncSender<Vec<u8>>, updates: async_channel::Sender<Update>) -> Result<cpal::Stream, Problem>
where
    T: SizedSample + 'static,
    f32: FromSample<T>,
{
    let mut resample = Resample::new(config.channels, config.sample_rate);
    // Frames of nothing but zeros so far: none once sound arrived or it was said.
    let mut silent = Some(0u64);
    let limit = 5 * u64::from(config.sample_rate);
    let (errors, channels) = (updates.clone(), u64::from(config.channels.max(1)));
    device.build_input_stream(config, move |data: &[T], _: &cpal::InputCallbackInfo| {
        let samples: Vec<f32> = data.iter().map(|s| <f32 as FromSample<T>>::from_sample_(*s)).collect();
        if let Some(frames) = &mut silent {
            *frames += samples.len() as u64 / channels;
            if samples.iter().any(|s| *s != 0.) {
                silent = None;
            } else if *frames >= limit {
                silent = None;
                let _ = updates.try_send(Update::MicSilent);
            }
        }
        // Full only after a minute without a connection: the newest audio is dropped.
        let _ = audio.try_send(resample.push(&samples));
    }, move |e: cpal::Error| {
        // Overruns and a followed change of the default device leave the stream running.
        if matches!(e.kind(), ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated | ErrorKind::PermissionDenied) {
            let _ = errors.try_send(Update::Failed(problem(e)));
        }
    }, None).map_err(problem)
}

/// Interleaved frames to mono at [`RATE`]: each output sample is the average of the input it spans.
struct Resample {
    channels: usize,
    /// Input frames per output sample.
    step: f64,
    pos: f64,
    sum: f32,
    count: u32,
}

impl Resample {
    fn new(channels: u16, rate: u32) -> Self {
        Self { channels: usize::from(channels.max(1)), step: f64::from(rate) / f64::from(RATE), pos: 0., sum: 0., count: 0 }
    }

    fn push(&mut self, samples: &[f32]) -> Vec<u8> {
        let mut out = vec![];
        for frame in samples.chunks_exact(self.channels) {
            self.sum += frame.iter().sum::<f32>() / self.channels as f32;
            self.count += 1;
            self.pos += 1.;
            if self.pos >= self.step {
                let sample = ((self.sum / self.count as f32).clamp(-1., 1.) * f32::from(i16::MAX)) as i16;
                while self.pos >= self.step {
                    out.extend_from_slice(&sample.to_le_bytes());
                    self.pos -= self.step;
                }
                (self.sum, self.count) = (0., 0);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_at_48k_becomes_mono_at_24k_across_callbacks() {
        let mut r = Resample::new(2, 48_000);
        let mut out = r.push(&[1., 0., 1., 0., 0.5, 0.5]);
        out.extend(r.push(&[0.5, 0.5]));
        let half = (i16::MAX / 2).to_le_bytes();
        assert_eq!(out, [half, half].concat());
        assert_eq!(Resample::new(1, 16_000).push(&[0.; 160]).len(), 240 * 2);
    }
}
