use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use ringbuf::traits::{Consumer, Producer};
use ringbuf::{HeapCons, HeapProd};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const MAX_ACTIVE_VOICES: usize = 16;

#[derive(Debug, Clone)]
pub struct DecodedClip {
    pub samples: Arc<Vec<f32>>,
    pub duration_ms: u64,
}

pub enum SoundboardCmd {
    Play {
        token: u64,
        samples: Arc<Vec<f32>>,
        gain: f32,
        cut_others: bool,
    },
    StopToken(u64),
    StopAll,
}

struct ActiveVoice {
    token: u64,
    samples: Arc<Vec<f32>>,
    pos: usize,
    gain: f32,
}

pub struct RetiredClip {
    pub _samples: Arc<Vec<f32>>,
}

pub struct ActivePlaybackTracker {
    tokens: [AtomicU64; MAX_ACTIVE_VOICES],
}

impl ActivePlaybackTracker {
    pub fn new() -> Self {
        Self {
            tokens: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }

    pub fn set_slot(&self, idx: usize, token: u64) {
        if idx < MAX_ACTIVE_VOICES {
            self.tokens[idx].store(token, Ordering::Relaxed);
        }
    }

    pub fn active_tokens(&self) -> Vec<u64> {
        let mut out = Vec::new();
        for t in &self.tokens {
            let val = t.load(Ordering::Relaxed);
            if val != 0 {
                out.push(val);
            }
        }
        out
    }
}

pub struct SoundboardMixer {
    voices: Vec<Option<ActiveVoice>>,
    cmd_rx: HeapCons<SoundboardCmd>,
    recycle_tx: HeapProd<RetiredClip>,
    tracker: Arc<ActivePlaybackTracker>,
}

impl SoundboardMixer {
    pub fn new(
        cmd_rx: HeapCons<SoundboardCmd>,
        recycle_tx: HeapProd<RetiredClip>,
        tracker: Arc<ActivePlaybackTracker>,
    ) -> Self {
        let mut voices = Vec::with_capacity(MAX_ACTIVE_VOICES);
        for _ in 0..MAX_ACTIVE_VOICES {
            voices.push(None);
        }
        Self {
            voices,
            cmd_rx,
            recycle_tx,
            tracker,
        }
    }

    fn retire_slot(&mut self, idx: usize) {
        if let Some(v) = self.voices[idx].take() {
            self.tracker.set_slot(idx, 0);
            let _ = self.recycle_tx.try_push(RetiredClip {
                _samples: v.samples,
            });
        }
    }

    fn process_commands(&mut self) {
        while let Some(cmd) = self.cmd_rx.try_pop() {
            match cmd {
                SoundboardCmd::Play {
                    token,
                    samples,
                    gain,
                    cut_others,
                } => {
                    if cut_others {
                        for i in 0..MAX_ACTIVE_VOICES {
                            self.retire_slot(i);
                        }
                    } else {
                        // Also replace if the exact same clip is re-triggered when overlapping is off,
                        // otherwise allow retriggering into free slot.
                    }

                    let mut target_idx = None;
                    for i in 0..MAX_ACTIVE_VOICES {
                        if self.voices[i].is_none() {
                            target_idx = Some(i);
                            break;
                        }
                    }
                    let idx = target_idx.unwrap_or(0);
                    if self.voices[idx].is_some() {
                        self.retire_slot(idx);
                    }
                    self.tracker.set_slot(idx, token);
                    self.voices[idx] = Some(ActiveVoice {
                        token,
                        samples,
                        pos: 0,
                        gain,
                    });
                }
                SoundboardCmd::StopToken(token) => {
                    for i in 0..MAX_ACTIVE_VOICES {
                        if let Some(v) = &self.voices[i] {
                            if v.token == token {
                                self.retire_slot(i);
                            }
                        }
                    }
                }
                SoundboardCmd::StopAll => {
                    for i in 0..MAX_ACTIVE_VOICES {
                        self.retire_slot(i);
                    }
                }
            }
        }
    }

    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        self.process_commands();

        let mut mix = 0.0_f32;
        for i in 0..MAX_ACTIVE_VOICES {
            let mut finished = false;
            if let Some(v) = &mut self.voices[i] {
                if v.pos < v.samples.len() {
                    mix += v.samples[v.pos] * v.gain;
                    v.pos += 1;
                } else {
                    finished = true;
                }
            }
            if finished {
                self.retire_slot(i);
            }
        }
        mix.clamp(-1.0, 1.0)
    }
}

pub fn decode_audio_file(path: &Path, target_sample_rate: u32) -> Result<DecodedClip, String> {
    let file = File::open(path).map_err(|e| format!("Failed to open audio file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("Unsupported or invalid audio file: {e}"))?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "No audio track found in file".to_string())?;

    let track_id = track.id;
    let src_sample_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| "Audio track missing sample rate".to_string())?;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Failed to initialize decoder: {e}"))?;

    let mut mono_samples: Vec<f32> = Vec::new();
    let max_src_samples = (src_sample_rate as usize) * 600; // 10 min safety cap

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(ref err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => return Err(format!("Error reading packet: {e}")),
        };

        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let channels = spec.channels.count().max(1);
                let mut sample_buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                sample_buf.copy_interleaved_ref(decoded);
                let raw = sample_buf.samples();

                for frame in raw.chunks_exact(channels) {
                    let sum: f32 = frame.iter().copied().sum();
                    mono_samples.push(sum / channels as f32);
                }

                if mono_samples.len() >= max_src_samples {
                    break;
                }
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Audio decode error: {e}")),
        }
    }

    if mono_samples.is_empty() {
        return Err("Decoded audio file contains no samples".to_string());
    }

    let resampled = if src_sample_rate == target_sample_rate {
        mono_samples
    } else {
        resample_cubic(&mono_samples, src_sample_rate, target_sample_rate)
    };

    let duration_ms = ((resampled.len() as f64 / target_sample_rate as f64) * 1000.0).round() as u64;

    Ok(DecodedClip {
        samples: Arc::new(resampled),
        duration_ms,
    })
}

pub fn resample_cubic(input: &[f32], src_sr: u32, dst_sr: u32) -> Vec<f32> {
    if input.is_empty() || src_sr == 0 || dst_sr == 0 {
        return Vec::new();
    }
    if src_sr == dst_sr {
        return input.to_vec();
    }

    let ratio = src_sr as f64 / dst_sr as f64;
    let out_len = ((input.len() as f64) / ratio).ceil() as usize;
    let mut out = Vec::with_capacity(out_len);
    let last = input.len() - 1;

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        if idx >= input.len() {
            break;
        }
        let frac = (src_pos - idx as f64) as f32;

        let i0 = idx.saturating_sub(1);
        let i1 = idx.min(last);
        let i2 = (idx + 1).min(last);
        let i3 = (idx + 2).min(last);

        let y0 = input[i0];
        let y1 = input[i1];
        let y2 = input[i2];
        let y3 = input[i3];

        let c0 = y1;
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        let val = ((c3 * frac + c2) * frac + c1) * frac + c0;
        out.push(val.clamp(-1.0, 1.0));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ringbuf::traits::Split;
    use ringbuf::HeapRb;

    #[test]
    fn resample_cubic_scales_length_accurately() {
        let src: Vec<f32> = (0..4410)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 44100.0).sin() * 0.5)
            .collect();
        let dst = resample_cubic(&src, 44100, 48000);
        assert!((dst.len() as isize - 4800).abs() <= 2);
        assert!(dst.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }

    #[test]
    fn soundboard_mixer_handles_overlap_and_stop_all() {
        let (mut cmd_tx, cmd_rx) = HeapRb::<SoundboardCmd>::new(16).split();
        let (rec_tx, mut rec_rx) = HeapRb::<RetiredClip>::new(16).split();
        let tracker = Arc::new(ActivePlaybackTracker::new());
        let mut mixer = SoundboardMixer::new(cmd_rx, rec_tx, Arc::clone(&tracker));

        let clip_a = Arc::new(vec![0.4_f32; 10]);
        let clip_b = Arc::new(vec![0.3_f32; 10]);
        cmd_tx
            .try_push(SoundboardCmd::Play {
                token: 1,
                samples: clip_a,
                gain: 1.0,
                cut_others: false,
            })
            .ok();
        cmd_tx
            .try_push(SoundboardCmd::Play {
                token: 2,
                samples: clip_b,
                gain: 1.0,
                cut_others: false,
            })
            .ok();

        let s0 = mixer.next_sample();
        assert!((s0 - 0.7).abs() < 1e-5);
        assert_eq!(tracker.active_tokens().len(), 2);

        cmd_tx.try_push(SoundboardCmd::StopAll).ok();
        let s1 = mixer.next_sample();
        assert_eq!(s1, 0.0);
        assert_eq!(tracker.active_tokens().len(), 0);
        assert!(rec_rx.try_pop().is_some());
    }
}
