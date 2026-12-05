use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use parking_lot::{Mutex, RwLock};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use super::ai_vc::{AiAudioBridge, AiSharedMetrics};
use super::dsp::{db_to_lin, VoiceDspProcessor};
use super::soundboard::{ActivePlaybackTracker, RetiredClip, SoundboardCmd, SoundboardMixer};
use super::{AudioDeviceInfo, AudioDevicesList, DspParams, EngineStartRequest};

pub fn is_virtual_audio_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    [
        "cable",
        "vb-audio",
        "voicemeeter",
        "virtual",
        "droidcam",
        "blackhole",
        "soundflower",
        "pipewire",
        "vac",
        "wave link",
        "sonar",
        "voicemod",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

pub fn is_vb_cable_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("vb-audio") || lower.contains("cable input") || lower.contains("cable output")
}

pub fn list_audio_devices() -> Result<AudioDevicesList, String> {
    let host = cpal::default_host();

    let default_in_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());
    let default_out_name = host
        .default_output_device()
        .and_then(|d| d.name().ok());

    let mut inputs = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for dev in devs {
            let Ok(name) = dev.name() else { continue };
            let Ok(cfg) = dev.default_input_config() else {
                continue;
            };
            inputs.push(AudioDeviceInfo {
                id: name.clone(),
                is_default: default_in_name.as_deref() == Some(name.as_str()),
                is_virtual: is_virtual_audio_name(&name),
                name,
                sample_rate: cfg.sample_rate().0,
                channels: cfg.channels(),
            });
        }
    }

    let mut outputs = Vec::new();
    if let Ok(devs) = host.output_devices() {
        for dev in devs {
            let Ok(name) = dev.name() else { continue };
            let Ok(cfg) = dev.default_output_config() else {
                continue;
            };
            outputs.push(AudioDeviceInfo {
                id: name.clone(),
                is_default: default_out_name.as_deref() == Some(name.as_str()),
                is_virtual: is_virtual_audio_name(&name),
                name,
                sample_rate: cfg.sample_rate().0,
                channels: cfg.channels(),
            });
        }
    }

    Ok(AudioDevicesList { inputs, outputs })
}

enum SupervisorCmd {
    Start {
        req: EngineStartRequest,
        params: Arc<RwLock<DspParams>>,
        sb_cmd_rx: Option<HeapCons<SoundboardCmd>>,
        sb_recycle_tx: Option<HeapProd<RetiredClip>>,
        sb_tracker: Arc<ActivePlaybackTracker>,
        metrics: Arc<EngineMetrics>,
        ai_metrics: Arc<AiSharedMetrics>,
        ai_bridge: Arc<AiAudioBridge>,
        rec_prod: Arc<Mutex<Option<HeapProd<f32>>>>,
        reply: SyncSender<Result<StartedEngineInfo, String>>,
    },
    Stop {
        reply: SyncSender<()>,
    },
}

#[derive(Debug, Clone)]
pub struct StartedEngineInfo {
    pub input_device: String,
    pub virtual_output_device: Option<String>,
    pub monitor_output_device: Option<String>,
    pub sample_rate: u32,
}

pub struct EngineMetrics {
    pub running: AtomicBool,
    pub input_peak_bits: AtomicU32,
    pub output_peak_bits: AtomicU32,
    pub gate_open: AtomicBool,
    pub vb_cable_detected: AtomicBool,
    pub sample_rate: AtomicU32,
    pub rec_active: AtomicBool,
    pub last_error: RwLock<Option<String>>,
}

impl EngineMetrics {
    pub fn new() -> Self {
        Self {
            running: AtomicBool::new(false),
            input_peak_bits: AtomicU32::new(0.0_f32.to_bits()),
            output_peak_bits: AtomicU32::new(0.0_f32.to_bits()),
            gate_open: AtomicBool::new(true),
            vb_cable_detected: AtomicBool::new(false),
            sample_rate: AtomicU32::new(48000),
            rec_active: AtomicBool::new(false),
            last_error: RwLock::new(None),
        }
    }

    pub fn input_peak(&self) -> f32 {
        f32::from_bits(self.input_peak_bits.load(Ordering::Relaxed))
    }

    pub fn output_peak(&self) -> f32 {
        f32::from_bits(self.output_peak_bits.load(Ordering::Relaxed))
    }
}

pub struct AudioEngineHandle {
    cmd_tx: Mutex<Sender<SupervisorCmd>>,
    pub metrics: Arc<EngineMetrics>,
    pub sb_tracker: Arc<ActivePlaybackTracker>,
    sb_cmd_tx: Mutex<Option<HeapProd<SoundboardCmd>>>,
    sb_recycle_rx: Mutex<Option<HeapCons<RetiredClip>>>,
    pub rec_prod: Arc<Mutex<Option<HeapProd<f32>>>>,
    next_token: AtomicU64,
    pub active_info: RwLock<Option<StartedEngineInfo>>,
}

impl AudioEngineHandle {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<SupervisorCmd>();
        let metrics = Arc::new(EngineMetrics::new());
        let sb_tracker = Arc::new(ActivePlaybackTracker::new());

        thread::Builder::new()
            .name("openvox-audio-supervisor".into())
            .spawn(move || supervisor_loop(cmd_rx))
            .expect("Failed to spawn audio supervisor thread");

        Self {
            cmd_tx: Mutex::new(cmd_tx),
            metrics,
            sb_tracker,
            sb_cmd_tx: Mutex::new(None),
            sb_recycle_rx: Mutex::new(None),
            rec_prod: Arc::new(Mutex::new(None)),
            next_token: AtomicU64::new(1),
            active_info: RwLock::new(None),
        }
    }

    pub fn start(
        &self,
        req: EngineStartRequest,
        params: Arc<RwLock<DspParams>>,
        ai_metrics: Arc<AiSharedMetrics>,
        ai_bridge: Arc<AiAudioBridge>,
    ) -> Result<StartedEngineInfo, String> {
        // Stop any existing streams first
        self.stop();

        let (sb_prod, sb_cons) = HeapRb::<SoundboardCmd>::new(128).split();
        let (rec_prod, rec_cons) = HeapRb::<RetiredClip>::new(128).split();

        *self.sb_cmd_tx.lock() = Some(sb_prod);
        *self.sb_recycle_rx.lock() = Some(rec_cons);
        *self.metrics.last_error.write() = None;

        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.cmd_tx
            .lock()
            .send(SupervisorCmd::Start {
                req,
                params,
                sb_cmd_rx: Some(sb_cons),
                sb_recycle_tx: Some(rec_prod),
                sb_tracker: Arc::clone(&self.sb_tracker),
                metrics: Arc::clone(&self.metrics),
                ai_metrics,
                ai_bridge,
                rec_prod: Arc::clone(&self.rec_prod),
                reply: reply_tx,
            })
            .map_err(|e| format!("Audio supervisor unavailable: {e}"))?;

        let res = reply_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Timed out starting audio engine".to_string())?;

        match &res {
            Ok(info) => {
                *self.active_info.write() = Some(info.clone());
            }
            Err(err) => {
                *self.active_info.write() = None;
                *self.metrics.last_error.write() = Some(err.clone());
            }
        }
        res
    }

    pub fn stop(&self) {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        if self
            .cmd_tx
            .lock()
            .send(SupervisorCmd::Stop { reply: reply_tx })
            .is_ok()
        {
            let _ = reply_rx.recv_timeout(Duration::from_secs(2));
        }
        *self.sb_cmd_tx.lock() = None;
        self.drain_recycled();
        *self.sb_recycle_rx.lock() = None;
        *self.active_info.write() = None;
        self.metrics.running.store(false, Ordering::Relaxed);
        self.metrics
            .input_peak_bits
            .store(0.0_f32.to_bits(), Ordering::Relaxed);
        self.metrics
            .output_peak_bits
            .store(0.0_f32.to_bits(), Ordering::Relaxed);
    }

    pub fn drain_recycled(&self) {
        if let Some(rx) = self.sb_recycle_rx.lock().as_mut() {
            while rx.try_pop().is_some() {}
        }
    }

    pub fn send_soundboard_play(
        &self,
        samples: Arc<Vec<f32>>,
        gain: f32,
        cut_others: bool,
    ) -> Result<u64, String> {
        self.drain_recycled();
        let token = self.next_token.fetch_add(1, Ordering::Relaxed).max(1);
        let mut guard = self.sb_cmd_tx.lock();
        let tx = guard
            .as_mut()
            .ok_or_else(|| "Start the audio engine first to play soundboard clips".to_string())?;
        tx.try_push(SoundboardCmd::Play {
            token,
            samples,
            gain,
            cut_others,
        })
        .map_err(|_| "Soundboard command queue is full".to_string())?;
        Ok(token)
    }

    pub fn send_soundboard_stop_token(&self, token: u64) {
        self.drain_recycled();
        if let Some(tx) = self.sb_cmd_tx.lock().as_mut() {
            let _ = tx.try_push(SoundboardCmd::StopToken(token));
        }
    }

    pub fn send_soundboard_stop_all(&self) {
        self.drain_recycled();
        if let Some(tx) = self.sb_cmd_tx.lock().as_mut() {
            let _ = tx.try_push(SoundboardCmd::StopAll);
        }
    }
}

struct ActiveStreams {
    _input: Stream,
    _primary_output: Stream,
    _monitor_output: Option<Stream>,
}

fn supervisor_loop(cmd_rx: mpsc::Receiver<SupervisorCmd>) {
    let mut active: Option<ActiveStreams> = None;

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            SupervisorCmd::Stop { reply } => {
                drop(active.take());
                let _ = reply.send(());
            }
            SupervisorCmd::Start {
                req,
                params,
                mut sb_cmd_rx,
                mut sb_recycle_tx,
                sb_tracker,
                metrics,
                ai_metrics,
                ai_bridge,
                rec_prod,
                reply,
            } => {
                drop(active.take());
                let cmd_rx_sb = sb_cmd_rx.take().unwrap();
                let recycle_tx_sb = sb_recycle_tx.take().unwrap();
                match start_streams(
                    req,
                    params,
                    cmd_rx_sb,
                    recycle_tx_sb,
                    sb_tracker,
                    &metrics,
                    ai_metrics,
                    ai_bridge,
                    rec_prod,
                ) {
                    Ok((streams, info)) => {
                        active = Some(streams);
                        metrics.running.store(true, Ordering::Relaxed);
                        metrics
                            .sample_rate
                            .store(info.sample_rate, Ordering::Relaxed);
                        let _ = reply.send(Ok(info));
                    }
                    Err(err) => {
                        metrics.running.store(false, Ordering::Relaxed);
                        let _ = reply.send(Err(err));
                    }
                }
            }
        }
    }
}

fn find_input_device(host: &cpal::Host, name: Option<&str>) -> Result<Device, String> {
    if let Some(target) = name.filter(|s| !s.is_empty()) {
        let devs = host
            .input_devices()
            .map_err(|e| format!("Failed to enumerate input devices: {e}"))?;
        for d in devs {
            if d.name().ok().as_deref() == Some(target) {
                return Ok(d);
            }
        }
        return Err(format!("Input device not found: {target}"));
    }
    host.default_input_device()
        .ok_or_else(|| "No default microphone input device found".to_string())
}

fn find_output_device(host: &cpal::Host, name: &str) -> Result<Device, String> {
    let devs = host
        .output_devices()
        .map_err(|e| format!("Failed to enumerate output devices: {e}"))?;
    for d in devs {
        if d.name().ok().as_deref() == Some(name) {
            return Ok(d);
        }
    }
    Err(format!("Output device not found: {name}"))
}

fn start_streams(
    req: EngineStartRequest,
    params: Arc<RwLock<DspParams>>,
    sb_cmd_rx: HeapCons<SoundboardCmd>,
    sb_recycle_tx: HeapProd<RetiredClip>,
    sb_tracker: Arc<ActivePlaybackTracker>,
    metrics: &Arc<EngineMetrics>,
    ai_metrics: Arc<AiSharedMetrics>,
    ai_bridge: Arc<AiAudioBridge>,
    rec_prod: Arc<Mutex<Option<HeapProd<f32>>>>,
) -> Result<(ActiveStreams, StartedEngineInfo), String> {
    if req
        .virtual_output_device
        .as_deref()
        .unwrap_or("")
        .is_empty()
        && req
            .monitor_output_device
            .as_deref()
            .unwrap_or("")
            .is_empty()
    {
        return Err(
            "Select at least a Virtual Mic output or a Headphone Monitor output".to_string(),
        );
    }

    let host = cpal::default_host();
    let input_dev = find_input_device(&host, req.input_device.as_deref())?;
    let input_name = input_dev.name().unwrap_or_else(|_| "Microphone".into());
    let in_supported = input_dev
        .default_input_config()
        .map_err(|e| format!("Input device config error ({input_name}): {e}"))?;
    let in_sr = in_supported.sample_rate().0;
    let in_channels = in_supported.channels() as usize;
    let in_fmt = in_supported.sample_format();
    let in_cfg: StreamConfig = in_supported.into();

    let virtual_dev = match req.virtual_output_device.as_deref() {
        Some(n) if !n.is_empty() => Some(find_output_device(&host, n)?),
        _ => None,
    };
    let monitor_dev = match req.monitor_output_device.as_deref() {
        Some(n) if !n.is_empty() => Some(find_output_device(&host, n)?),
        _ => None,
    };

    let (primary_dev, secondary_monitor_dev, has_virtual) = match (virtual_dev, monitor_dev) {
        (Some(v), m) => (v, m, true),
        (None, Some(m)) => (m, None, false),
        (None, None) => unreachable!(),
    };

    let primary_name = primary_dev.name().unwrap_or_else(|_| "Output".into());
    let primary_supported = primary_dev
        .default_output_config()
        .map_err(|e| format!("Output device config error ({primary_name}): {e}"))?;
    let engine_sr = primary_supported.sample_rate().0;
    let primary_channels = primary_supported.channels() as usize;
    let primary_fmt = primary_supported.sample_format();
    let primary_cfg: StreamConfig = primary_supported.into();

    // Ring buffer between mic capture and primary DSP callback
    let rb_cap = (engine_sr as usize / 2).max(8192);
    let (mut mic_prod, mut mic_cons) = HeapRb::<f32>::new(rb_cap).split();

    // Optional ring buffer between primary output and secondary headphone monitor
    let (mon_prod_opt, mon_cons_opt) = if secondary_monitor_dev.is_some() {
        let (p, c) = HeapRb::<f32>::new(rb_cap).split();
        (Some(p), Some(c))
    } else {
        (None, None)
    };

    // Build input stream with linear rate adaptation if in_sr != engine_sr
    let input_stream = build_input_stream(
        &input_dev,
        &in_cfg,
        in_fmt,
        in_channels,
        in_sr,
        engine_sr,
        move |mono_sample| {
            let _ = mic_prod.try_push(mono_sample);
        },
        Arc::clone(metrics),
    )?;

    // Build primary output stream (runs block-based Signalsmith DSP + Soundboard Mixer)
    let mut dsp = VoiceDspProcessor::new(engine_sr as f32, &params.read());
    let mut sb_mixer = SoundboardMixer::new(sb_cmd_rx, sb_recycle_tx, sb_tracker);
    let mut cached_params = *params.read();
    let min_mic_jitter = (engine_sr as usize * 15) / 1000;
    let target_mic_lag = (engine_sr as usize * 25) / 1000;
    let max_mic_lag = (engine_sr as usize * 55) / 1000;
    let mut mic_primed = false;
    let mut empty_streak = 0usize;
    let mut mon_prod = mon_prod_opt;
    let metrics_primary = Arc::clone(metrics);
    let params_primary = Arc::clone(&params);
    let mut last_mic_sample = 0.0_f32;
    let mut mic_block_buf = vec![0.0_f32; 8192];
    let mut pre_clean_buf = vec![0.0_f32; 8192];
    let mut proc_block_buf = vec![0.0_f32; 8192];

    let primary_stream = build_output_stream(
        &primary_dev,
        &primary_cfg,
        primary_fmt,
        primary_channels,
        move |out_frame_count, write_sample| {
            if let Some(g) = params_primary.try_read() {
                cached_params = *g;
            }

            if !mic_primed {
                if mic_cons.occupied_len() < min_mic_jitter {
                    for _ in 0..out_frame_count {
                        let sb_sample = sb_mixer.next_sample();
                        let sb_gain = if has_virtual {
                            db_to_lin(cached_params.soundboard_mic_gain_db)
                        } else {
                            db_to_lin(cached_params.soundboard_monitor_gain_db)
                        };
                        let s = (sb_sample * sb_gain).clamp(-0.98, 0.98);
                        write_sample(s);
                        if has_virtual {
                            if let Some(mp) = mon_prod.as_mut() {
                                let _ = mp.try_push(
                                    (sb_sample * db_to_lin(cached_params.soundboard_monitor_gain_db))
                                        .clamp(-0.98, 0.98),
                                );
                            }
                        }
                    }
                    return;
                }
                mic_primed = true;
                empty_streak = 0;
            }

            let avail = mic_cons.occupied_len();
            if avail > max_mic_lag + out_frame_count {
                let drop_n = avail.saturating_sub(target_mic_lag);
                for _ in 0..drop_n {
                    let _ = mic_cons.try_pop();
                }
            }

            let frames = out_frame_count.min(mic_block_buf.len());
            let mut in_peak = 0.0_f32;
            for i in 0..frames {
                let mic_sample = match mic_cons.try_pop() {
                    Some(s) => {
                        last_mic_sample = s;
                        empty_streak = 0;
                        s
                    }
                    None => {
                        empty_streak += 1;
                        last_mic_sample *= 0.92;
                        if empty_streak > 256 {
                            mic_primed = false;
                        }
                        last_mic_sample
                    }
                };
                in_peak = in_peak.max(mic_sample.abs());
                mic_block_buf[i] = mic_sample;
            }

            let ai_active = ai_metrics.active.load(Ordering::Acquire)
                && !cached_params.bypass
                && !cached_params.mic_muted;

            if ai_active {
                dsp.process_clean_pre(
                    &mic_block_buf[..frames],
                    &mut pre_clean_buf[..frames],
                    &cached_params,
                );
                if let Some(mut prod_guard) = ai_bridge.to_worker.try_lock() {
                    if let Some(prod) = prod_guard.as_mut() {
                        let _ = prod.push_slice(&pre_clean_buf[..frames]);
                    }
                }
                let wet = f32::from_bits(ai_metrics.wet_mix_bits.load(Ordering::Relaxed))
                    .clamp(0.0, 1.0);
                let popped = if let Some(mut cons_guard) = ai_bridge.from_worker.try_lock() {
                    if let Some(cons) = cons_guard.as_mut() {
                        let max_ai_lag = (engine_sr as usize * 65) / 100;
                        let occ = cons.occupied_len();
                        if occ > max_ai_lag {
                            let drop_n = occ - (engine_sr as usize * 25) / 100;
                            for _ in 0..drop_n {
                                let _ = cons.try_pop();
                            }
                        }
                        cons.pop_slice(&mut proc_block_buf[..frames])
                    } else {
                        0
                    }
                } else {
                    0
                };
                if popped < frames {
                    proc_block_buf[popped..frames].fill(0.0);
                }
                let out_gain = db_to_lin(cached_params.output_gain_db);
                for i in 0..frames {
                    let mixed = proc_block_buf[i] * wet + pre_clean_buf[i] * (1.0 - wet);
                    proc_block_buf[i] = (mixed * out_gain).clamp(-0.98, 0.98);
                }
            } else {
                dsp.process_block(
                    &mic_block_buf[..frames],
                    &mut proc_block_buf[..frames],
                    &cached_params,
                );
            }

            if metrics_primary.rec_active.load(Ordering::Relaxed) {
                if let Some(mut rp) = rec_prod.try_lock() {
                    if let Some(prod) = rp.as_mut() {
                        let _ = prod.push_slice(&proc_block_buf[..frames]);
                    }
                }
            }

            let sb_mic_gain = db_to_lin(cached_params.soundboard_mic_gain_db);
            let sb_mon_gain = db_to_lin(cached_params.soundboard_monitor_gain_db);
            let mon_mic_gain = db_to_lin(cached_params.monitor_mic_gain_db);

            let mut out_peak = 0.0_f32;
            for i in 0..out_frame_count {
                let processed_mic = if i < frames { proc_block_buf[i] } else { 0.0 };
                let sb_sample = sb_mixer.next_sample();

                let virtual_out = (processed_mic + sb_sample * sb_mic_gain).clamp(-0.98, 0.98);
                let monitor_out = ((if cached_params.hear_myself {
                    processed_mic * mon_mic_gain
                } else {
                    0.0
                }) + sb_sample * sb_mon_gain)
                    .clamp(-0.98, 0.98);

                if has_virtual {
                    out_peak = out_peak.max(virtual_out.abs());
                    write_sample(virtual_out);
                    if let Some(mp) = mon_prod.as_mut() {
                        let _ = mp.try_push(monitor_out);
                    }
                } else {
                    out_peak = out_peak.max(monitor_out.abs());
                    write_sample(monitor_out);
                }
            }

            let prev_in = metrics_primary.input_peak();
            let next_in = in_peak.max(prev_in * 0.82);
            metrics_primary
                .input_peak_bits
                .store(next_in.to_bits(), Ordering::Relaxed);

            let prev_out = metrics_primary.output_peak();
            let next_out = out_peak.max(prev_out * 0.82);
            metrics_primary
                .output_peak_bits
                .store(next_out.to_bits(), Ordering::Relaxed);

            metrics_primary
                .gate_open
                .store(dsp.is_gate_open(), Ordering::Relaxed);
        },
        Arc::clone(metrics),
    )?;

    // Optional secondary monitor output stream (when both Virtual Mic and Headphones are selected)
    let mut monitor_name_out: Option<String> = if !has_virtual {
        Some(primary_name.clone())
    } else {
        None
    };

    let monitor_stream = if let (Some(mon_dev), Some(mut mon_cons)) =
        (secondary_monitor_dev, mon_cons_opt)
    {
        let mon_name = mon_dev.name().unwrap_or_else(|_| "Headphones".into());
        monitor_name_out = Some(mon_name.clone());
        let mon_supported = mon_dev
            .default_output_config()
            .map_err(|e| format!("Monitor device config error ({mon_name}): {e}"))?;
        let mon_sr = mon_supported.sample_rate().0;
        let mon_ch = mon_supported.channels() as usize;
        let mon_fmt = mon_supported.sample_format();
        let mon_cfg: StreamConfig = mon_supported.into();

        let max_mon_lag = (engine_sr as usize * 60) / 1000;
        let step = engine_sr as f64 / mon_sr.max(1) as f64;
        let mut frac_pos = 0.0_f64;
        let mut s_curr = 0.0_f32;
        let mut s_next = 0.0_f32;
        let mut initialized = false;

        let stream = build_output_stream(
            &mon_dev,
            &mon_cfg,
            mon_fmt,
            mon_ch,
            move |frames, write_sample| {
                let avail = mon_cons.occupied_len();
                if avail > max_mon_lag + (frames * 2) {
                    let drop_n = avail - max_mon_lag;
                    for _ in 0..drop_n {
                        let _ = mon_cons.try_pop();
                    }
                }

                if engine_sr == mon_sr {
                    for _ in 0..frames {
                        let s = mon_cons.try_pop().unwrap_or(0.0);
                        write_sample(s);
                    }
                } else {
                    if !initialized {
                        s_curr = mon_cons.try_pop().unwrap_or(0.0);
                        s_next = mon_cons.try_pop().unwrap_or(s_curr);
                        initialized = true;
                    }
                    for _ in 0..frames {
                        while frac_pos >= 1.0 {
                            frac_pos -= 1.0;
                            s_curr = s_next;
                            s_next = mon_cons.try_pop().unwrap_or(0.0);
                        }
                        let t = frac_pos as f32;
                        write_sample(s_curr * (1.0 - t) + s_next * t);
                        frac_pos += step;
                    }
                }
            },
            Arc::clone(metrics),
        )?;
        Some(stream)
    } else {
        None
    };

    input_stream
        .play()
        .map_err(|e| format!("Failed to start input stream: {e}"))?;
    primary_stream
        .play()
        .map_err(|e| format!("Failed to start output stream: {e}"))?;
    if let Some(ms) = &monitor_stream {
        ms.play()
            .map_err(|e| format!("Failed to start monitor stream: {e}"))?;
    }

    let info = StartedEngineInfo {
        input_device: input_name,
        virtual_output_device: if has_virtual { Some(primary_name) } else { None },
        monitor_output_device: monitor_name_out,
        sample_rate: engine_sr,
    };

    Ok((
        ActiveStreams {
            _input: input_stream,
            _primary_output: primary_stream,
            _monitor_output: monitor_stream,
        },
        info,
    ))
}

fn build_input_stream<F>(
    device: &Device,
    config: &StreamConfig,
    fmt: SampleFormat,
    channels: usize,
    in_sr: u32,
    out_sr: u32,
    mut push_mono: F,
    metrics: Arc<EngineMetrics>,
) -> Result<Stream, String>
where
    F: FnMut(f32) + Send + 'static,
{
    let step = in_sr as f64 / out_sr.max(1) as f64;
    let mut frac_pos = 0.0_f64;
    let mut prev = 0.0_f32;
    let mut has_prev = false;

    let feed_mono = move |mono: f32| {
        if in_sr == out_sr {
            push_mono(mono);
            return;
        }
        if !has_prev {
            prev = mono;
            has_prev = true;
            return;
        }
        while frac_pos < 1.0 {
            let t = frac_pos as f32;
            push_mono(prev * (1.0 - t) + mono * t);
            frac_pos += step;
        }
        frac_pos -= 1.0;
        prev = mono;
    };

    let err_metrics = Arc::clone(&metrics);
    let err_fn = move |err: cpal::StreamError| {
        *err_metrics.last_error.write() = Some(format!("Audio input stream error: {err}"));
    };

    match fmt {
        SampleFormat::F32 => {
            build_typed_in::<f32, _>(device, config, channels, feed_mono, err_fn)
        }
        SampleFormat::I16 => {
            build_typed_in::<i16, _>(device, config, channels, feed_mono, err_fn)
        }
        SampleFormat::U16 => {
            build_typed_in::<u16, _>(device, config, channels, feed_mono, err_fn)
        }
        SampleFormat::I32 => {
            build_typed_in::<i32, _>(device, config, channels, feed_mono, err_fn)
        }
        SampleFormat::F64 => {
            build_typed_in::<f64, _>(device, config, channels, feed_mono, err_fn)
        }
        other => Err(format!("Unsupported input sample format: {other:?}")),
    }
}

fn build_typed_in<T, F>(
    device: &Device,
    config: &StreamConfig,
    channels: usize,
    mut feed_mono: F,
    err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<Stream, String>
where
    T: SizedSample + Sample,
    f32: cpal::FromSample<T>,
    F: FnMut(f32) + Send + 'static,
{
    let ch = channels.max(1);
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                for frame in data.chunks_exact(ch) {
                    let mut sum = 0.0_f32;
                    for &s in frame {
                        sum += s.to_sample::<f32>();
                    }
                    feed_mono(sum / ch as f32);
                }
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("Failed to build input stream: {e}"))
}

fn build_output_stream<F>(
    device: &Device,
    config: &StreamConfig,
    fmt: SampleFormat,
    channels: usize,
    fill_frames: F,
    metrics: Arc<EngineMetrics>,
) -> Result<Stream, String>
where
    F: FnMut(usize, &mut dyn FnMut(f32)) + Send + 'static,
{
    let err_metrics = Arc::clone(&metrics);
    let err_fn = move |err: cpal::StreamError| {
        *err_metrics.last_error.write() = Some(format!("Audio output stream error: {err}"));
    };

    match fmt {
        SampleFormat::F32 => {
            build_typed_out::<f32, _>(device, config, channels, fill_frames, err_fn)
        }
        SampleFormat::I16 => {
            build_typed_out::<i16, _>(device, config, channels, fill_frames, err_fn)
        }
        SampleFormat::U16 => {
            build_typed_out::<u16, _>(device, config, channels, fill_frames, err_fn)
        }
        SampleFormat::I32 => {
            build_typed_out::<i32, _>(device, config, channels, fill_frames, err_fn)
        }
        SampleFormat::F64 => {
            build_typed_out::<f64, _>(device, config, channels, fill_frames, err_fn)
        }
        other => Err(format!("Unsupported output sample format: {other:?}")),
    }
}

fn build_typed_out<T, F>(
    device: &Device,
    config: &StreamConfig,
    channels: usize,
    mut fill_frames: F,
    err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<Stream, String>
where
    T: SizedSample + Sample + cpal::FromSample<f32>,
    F: FnMut(usize, &mut dyn FnMut(f32)) + Send + 'static,
{
    let ch = channels.max(1);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let frame_count = data.len() / ch;
                let mut frame_idx = 0usize;
                let mut writer = |mono: f32| {
                    if frame_idx < frame_count {
                        let sample_val: T = mono.to_sample::<T>();
                        let base = frame_idx * ch;
                        for c in 0..ch {
                            data[base + c] = sample_val;
                        }
                        frame_idx += 1;
                    }
                };
                fill_frames(frame_count, &mut writer);
            },
            err_fn,
            None,
        )
        .map_err(|e| format!("Failed to build output stream: {e}"))
}
