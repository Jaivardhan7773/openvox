use std::f32::consts::PI;
use std::ptr::NonNull;

use super::DspParams;

#[repr(C)]
struct OpenVoxStretch {
    _private: [u8; 0],
}

extern "C" {
    fn openvox_stretch_create(block_samples: i32, interval_samples: i32) -> *mut OpenVoxStretch;
    fn openvox_stretch_destroy(ctx: *mut OpenVoxStretch);
    fn openvox_stretch_reset(ctx: *mut OpenVoxStretch);
    fn openvox_stretch_set_params(
        ctx: *mut OpenVoxStretch,
        pitch_semitones: f32,
        formant_semitones: f32,
        tonality_limit: f32,
    );
    fn openvox_stretch_process_mono(
        ctx: *mut OpenVoxStretch,
        input: *const f32,
        output: *mut f32,
        samples: i32,
    );
}

struct StretchNode {
    ptr: NonNull<OpenVoxStretch>,
}

unsafe impl Send for StretchNode {}

impl StretchNode {
    fn new(sample_rate: f32) -> Self {
        let block_samples = ((sample_rate * 0.044).round() as i32).clamp(1024, 4096);
        let interval_samples = (block_samples / 4).max(256);
        let raw = unsafe { openvox_stretch_create(block_samples, interval_samples) };
        let ptr = NonNull::new(raw).expect("Failed to create OpenVoxStretch");
        Self { ptr }
    }

    fn reset(&mut self) {
        unsafe { openvox_stretch_reset(self.ptr.as_ptr()) };
    }

    fn set_params(&mut self, pitch_semitones: f32, formant_semitones: f32, tonality_limit: f32) {
        unsafe {
            openvox_stretch_set_params(
                self.ptr.as_ptr(),
                pitch_semitones,
                formant_semitones,
                tonality_limit,
            );
        }
    }

    fn process(&mut self, input: &[f32], output: &mut [f32]) {
        let len = input.len().min(output.len());
        if len == 0 {
            return;
        }
        unsafe {
            openvox_stretch_process_mono(
                self.ptr.as_ptr(),
                input.as_ptr(),
                output.as_mut_ptr(),
                len as i32,
            );
        }
    }
}

impl Drop for StretchNode {
    fn drop(&mut self) {
        unsafe { openvox_stretch_destroy(self.ptr.as_ptr()) };
    }
}

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    if db <= -72.0 {
        0.0
    } else {
        10.0_f32.powf(db / 20.0)
    }
}

#[inline]
fn sanitize(x: f32) -> f32 {
    if x.is_finite() {
        if x.abs() < 1e-24 {
            0.0
        } else {
            x
        }
    } else {
        0.0
    }
}

#[derive(Debug, Clone)]
struct SmoothedParam {
    current: f32,
    coeff: f32,
}

impl SmoothedParam {
    fn new(initial: f32, smooth_ms: f32, sample_rate: f32) -> Self {
        let coeff = (-1.0 / (smooth_ms * 0.001 * sample_rate).max(1.0)).exp();
        Self {
            current: initial,
            coeff,
        }
    }

    #[inline]
    fn next(&mut self, target: f32) -> f32 {
        self.current = self.current * self.coeff + target * (1.0 - self.coeff);
        self.current
    }
}

#[derive(Debug, Clone)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn new() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn set_highpass(&mut self, sr: f32, freq: f32, q: f32) {
        let f = freq.clamp(20.0, sr * 0.45);
        let w0 = 2.0 * PI * f / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 + cos_w0) * 0.5) / a0;
        self.b1 = (-(1.0 + cos_w0)) / a0;
        self.b2 = ((1.0 + cos_w0) * 0.5) / a0;
        self.a1 = (-2.0 * cos_w0) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    fn set_lowpass(&mut self, sr: f32, freq: f32, q: f32) {
        let f = freq.clamp(40.0, sr * 0.45);
        let w0 = 2.0 * PI * f / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 - cos_w0) * 0.5) / a0;
        self.b1 = (1.0 - cos_w0) / a0;
        self.b2 = ((1.0 - cos_w0) * 0.5) / a0;
        self.a1 = (-2.0 * cos_w0) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    fn set_peaking(&mut self, sr: f32, freq: f32, q: f32, gain_db: f32) {
        let f = freq.clamp(20.0, sr * 0.45);
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / a0;
        self.b1 = (-2.0 * cos_w0) / a0;
        self.b2 = (1.0 - alpha * a) / a0;
        self.a1 = (-2.0 * cos_w0) / a0;
        self.a2 = (1.0 - alpha / a) / a0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        sanitize(y)
    }
}

struct VocalCompressor {
    env: f32,
    att: f32,
    rel: f32,
    thresh_db: f32,
    ratio: f32,
    makeup: f32,
}

impl VocalCompressor {
    fn new(sr: f32) -> Self {
        Self {
            env: 0.0,
            att: (-1.0 / (0.005 * sr)).exp(),
            rel: (-1.0 / (0.090 * sr)).exp(),
            thresh_db: -21.0,
            ratio: 3.0,
            makeup: db_to_lin(3.0),
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let level = x.abs();
        let coeff = if level > self.env { self.att } else { self.rel };
        self.env = self.env * coeff + level * (1.0 - coeff);

        let env_db = if self.env > 1e-6 {
            20.0 * self.env.log10()
        } else {
            -120.0
        };

        let gain = if env_db > self.thresh_db {
            let over = env_db - self.thresh_db;
            let compressed_over = over / self.ratio;
            db_to_lin(compressed_over - over)
        } else {
            1.0
        };

        sanitize(x * gain * self.makeup)
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(1)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let output = self.buf[self.idx];
        self.filter_store = output * (1.0 - damp) + self.filter_store * damp;
        self.buf[self.idx] = sanitize(input + self.filter_store * feedback);
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(1)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let output = -input + bufout;
        self.buf[self.idx] = sanitize(input + bufout * 0.5);
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct SchroederReverb {
    combs: [CombFilter; 4],
    allpasses: [AllpassFilter; 2],
}

impl SchroederReverb {
    fn new(sample_rate: f32) -> Self {
        let scale = sample_rate / 44100.0;
        let sz = |n: usize| -> usize { ((n as f32 * scale).round() as usize).max(32) };
        Self {
            combs: [
                CombFilter::new(sz(1116)),
                CombFilter::new(sz(1188)),
                CombFilter::new(sz(1277)),
                CombFilter::new(sz(1356)),
            ],
            allpasses: [AllpassFilter::new(sz(556)), AllpassFilter::new(sz(441))],
        }
    }

    #[inline]
    fn process(&mut self, input: f32, room: f32) -> f32 {
        let feedback = 0.62 + room.clamp(0.0, 1.0) * 0.28;
        let damp = 0.35;
        let scaled = input * 0.22;
        let mut acc = 0.0;
        for comb in &mut self.combs {
            acc += comb.process(scaled, feedback, damp);
        }
        for ap in &mut self.allpasses {
            acc = ap.process(acc);
        }
        sanitize(acc)
    }
}

struct ChorusEffect {
    buf: Vec<f32>,
    write_pos: usize,
    lfo_phase: f32,
    sample_rate: f32,
}

impl ChorusEffect {
    fn new(sample_rate: f32) -> Self {
        Self {
            buf: vec![0.0; 4096],
            write_pos: 0,
            lfo_phase: 0.0,
            sample_rate,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let mask = self.buf.len() - 1;
        self.buf[self.write_pos] = input;

        let lfo1 = (2.0 * PI * self.lfo_phase).sin();
        let lfo2 = (2.0 * PI * (self.lfo_phase + 0.33)).sin();

        let d1 = (0.014 + 0.006 * lfo1) * self.sample_rate;
        let d2 = (0.019 + 0.007 * lfo2) * self.sample_rate;

        let read = |delay: f32| -> f32 {
            let pos = self.write_pos as f32 - delay;
            let i0 = (pos.floor() as isize).rem_euclid(self.buf.len() as isize) as usize;
            let i1 = (i0 + 1) & mask;
            let f = pos - pos.floor();
            self.buf[i0] * (1.0 - f) + self.buf[i1] * f
        };

        let wet = 0.5 * (read(d1) + read(d2));
        self.lfo_phase = (self.lfo_phase + 1.4 / self.sample_rate).fract();
        self.write_pos = (self.write_pos + 1) & mask;
        sanitize(wet)
    }
}

const SCRATCH_CAP: usize = 8192;

pub struct VoiceDspProcessor {
    sample_rate: f32,
    hp_in: Biquad,
    compressor: VocalCompressor,
    warmth_eq: Biquad,
    clarity_eq: Biquad,
    gate_env: f32,
    gate_gain: f32,
    gate_open: bool,
    gate_att: f32,
    gate_rel: f32,
    stretch: StretchNode,
    stretch_active: bool,
    sub_stretch: StretchNode,
    sub_stretch_active: bool,
    sub_lp: Biquad,
    chamber_eq: Biquad,
    ring_phase: f32,
    comb_buf: Vec<f32>,
    comb_idx: usize,
    radio_hp: Biquad,
    radio_lp: Biquad,
    last_radio_low: f32,
    last_radio_high: f32,
    hold_sample: f32,
    hold_counter: f32,
    chorus: ChorusEffect,
    reverb: SchroederReverb,
    sm_in_gain: SmoothedParam,
    sm_out_gain: SmoothedParam,
    sm_pitch_st: SmoothedParam,
    sm_formant_st: SmoothedParam,
    sm_pitch_mix: SmoothedParam,
    sm_sub_mix: SmoothedParam,
    sm_robot_mix: SmoothedParam,
    sm_comb_mix: SmoothedParam,
    sm_drive: SmoothedParam,
    sm_crush_mix: SmoothedParam,
    sm_chorus_mix: SmoothedParam,
    sm_reverb_mix: SmoothedParam,
    pre_buf: Vec<f32>,
    stretch_buf: Vec<f32>,
    sub_buf: Vec<f32>,
}

impl VoiceDspProcessor {
    pub fn new(sample_rate: f32, initial: &DspParams) -> Self {
        let mut hp_in = Biquad::new();
        hp_in.set_highpass(sample_rate, 85.0, 0.707);

        // Trim boxy 240Hz mud and add crisp studio articulation around 3.2kHz
        let mut warmth_eq = Biquad::new();
        warmth_eq.set_peaking(sample_rate, 240.0, 1.1, -1.8);
        let mut clarity_eq = Biquad::new();
        clarity_eq.set_peaking(sample_rate, 3200.0, 0.9, 2.4);

        let mut sub_lp = Biquad::new();
        sub_lp.set_lowpass(sample_rate, 300.0, 0.707);

        let mut chamber_eq = Biquad::new();
        chamber_eq.set_peaking(sample_rate, 720.0, 1.6, 5.5);

        let mut radio_hp = Biquad::new();
        radio_hp.set_highpass(sample_rate, initial.radio_low_hz, 0.9);
        let mut radio_lp = Biquad::new();
        radio_lp.set_lowpass(sample_rate, initial.radio_high_hz, 0.9);

        let comb_len = ((0.0068 * sample_rate).round() as usize).clamp(32, 2048);

        let mut sub_stretch = StretchNode::new(sample_rate);
        let tonality = (7200.0 / sample_rate).clamp(0.08, 0.45);
        sub_stretch.set_params(-12.0, -4.5, tonality);

        Self {
            sample_rate,
            hp_in,
            compressor: VocalCompressor::new(sample_rate),
            warmth_eq,
            clarity_eq,
            gate_env: 0.0,
            gate_gain: if initial.noise_gate_enabled { 0.0 } else { 1.0 },
            gate_open: !initial.noise_gate_enabled,
            gate_att: (-1.0 / (0.003 * sample_rate)).exp(),
            gate_rel: (-1.0 / (0.095 * sample_rate)).exp(),
            stretch: StretchNode::new(sample_rate),
            stretch_active: false,
            sub_stretch,
            sub_stretch_active: false,
            sub_lp,
            chamber_eq,
            ring_phase: 0.0,
            comb_buf: vec![0.0; comb_len],
            comb_idx: 0,
            radio_hp,
            radio_lp,
            last_radio_low: initial.radio_low_hz,
            last_radio_high: initial.radio_high_hz,
            hold_sample: 0.0,
            hold_counter: 0.0,
            chorus: ChorusEffect::new(sample_rate),
            reverb: SchroederReverb::new(sample_rate),
            sm_in_gain: SmoothedParam::new(db_to_lin(initial.input_gain_db), 12.0, sample_rate),
            sm_out_gain: SmoothedParam::new(db_to_lin(initial.output_gain_db), 12.0, sample_rate),
            sm_pitch_st: SmoothedParam::new(initial.pitch_semitones, 20.0, sample_rate),
            sm_formant_st: SmoothedParam::new(initial.formant_tilt * 7.5, 20.0, sample_rate),
            sm_pitch_mix: SmoothedParam::new(initial.pitch_mix, 15.0, sample_rate),
            sm_sub_mix: SmoothedParam::new(initial.sub_octave_mix, 15.0, sample_rate),
            sm_robot_mix: SmoothedParam::new(initial.robot_mix, 15.0, sample_rate),
            sm_comb_mix: SmoothedParam::new(initial.comb_robot_mix, 15.0, sample_rate),
            sm_drive: SmoothedParam::new(initial.drive_amount, 15.0, sample_rate),
            sm_crush_mix: SmoothedParam::new(initial.bitcrush_mix, 15.0, sample_rate),
            sm_chorus_mix: SmoothedParam::new(initial.chorus_mix, 15.0, sample_rate),
            sm_reverb_mix: SmoothedParam::new(initial.reverb_mix, 15.0, sample_rate),
            pre_buf: vec![0.0; SCRATCH_CAP],
            stretch_buf: vec![0.0; SCRATCH_CAP],
            sub_buf: vec![0.0; SCRATCH_CAP],
        }
    }

    fn update_radio_filters(&mut self, low_hz: f32, high_hz: f32) {
        if (low_hz - self.last_radio_low).abs() > 1.0 {
            self.last_radio_low = low_hz;
            self.radio_hp.set_highpass(self.sample_rate, low_hz, 0.9);
        }
        if (high_hz - self.last_radio_high).abs() > 1.0 {
            self.last_radio_high = high_hz;
            self.radio_lp.set_lowpass(self.sample_rate, high_hz, 0.9);
        }
    }

    pub fn is_gate_open(&self) -> bool {
        self.gate_open
    }

    #[inline]
    fn apply_input_and_gate(
        &mut self,
        sample: f32,
        params: &DspParams,
        open_th: f32,
        close_th: f32,
    ) -> f32 {
        let in_gain = self.sm_in_gain.next(db_to_lin(params.input_gain_db));
        let mut x = self.hp_in.process(sample * in_gain);

        let abs_x = x.abs();
        if abs_x > self.gate_env {
            self.gate_env = self.gate_env * self.gate_att + abs_x * (1.0 - self.gate_att);
        } else {
            self.gate_env = self.gate_env * self.gate_rel + abs_x * (1.0 - self.gate_rel);
        }

        if params.noise_gate_enabled {
            if self.gate_open {
                if self.gate_env < close_th {
                    self.gate_open = false;
                }
            } else if self.gate_env >= open_th {
                self.gate_open = true;
            }
            let target_gate = if self.gate_open { 1.0 } else { 0.0 };
            let coeff = if target_gate > self.gate_gain {
                self.gate_att
            } else {
                self.gate_rel
            };
            self.gate_gain = self.gate_gain * coeff + target_gate * (1.0 - coeff);
            x *= self.gate_gain;
        } else {
            self.gate_open = true;
            self.gate_gain = 1.0;
        }
        x
    }

    /// Clean mic pre-conditioning (Input Gain + 85Hz HPF + Hysteresis Noise Gate only)
    /// used as feed into Neural RVC so no pitch/robot/reverb DSP colors the AI input.
    pub fn process_clean_pre(&mut self, input: &[f32], output: &mut [f32], params: &DspParams) {
        let total = input.len().min(output.len());
        if total == 0 {
            return;
        }
        if params.mic_muted {
            output[..total].fill(0.0);
            return;
        }
        let open_th = db_to_lin(params.noise_gate_threshold_db);
        let close_th = db_to_lin(params.noise_gate_threshold_db - 4.0);
        for i in 0..total {
            let x = self.apply_input_and_gate(input[i], params, open_th, close_th);
            output[i] = sanitize(x).clamp(-0.98, 0.98);
        }
    }

    pub fn process_block(&mut self, input: &[f32], output: &mut [f32], params: &DspParams) {
        let total = input.len().min(output.len());
        if total == 0 {
            return;
        }
        if params.mic_muted {
            output[..total].fill(0.0);
            return;
        }

        // Process in chunks bounded by SCRATCH_CAP to guarantee zero allocations
        let mut offset = 0usize;
        while offset < total {
            let n = (total - offset).min(SCRATCH_CAP);
            self.process_chunk(&input[offset..offset + n], &mut output[offset..offset + n], params);
            offset += n;
        }
    }

    fn process_chunk(&mut self, input: &[f32], output: &mut [f32], params: &DspParams) {
        let n = input.len();
        let open_th = db_to_lin(params.noise_gate_threshold_db);
        let close_th = db_to_lin(params.noise_gate_threshold_db - 4.0);

        // Stage 1: Input Gain, HPF, Hysteresis Noise Gate, Studio Vocal Polish
        for i in 0..n {
            let mut x = self.apply_input_and_gate(input[i], params, open_th, close_th);

            if !params.bypass {
                x = self.warmth_eq.process(x);
                x = self.clarity_eq.process(x);
                x = self.compressor.process(x);
            }

            self.pre_buf[i] = x;
        }

        if params.bypass {
            for i in 0..n {
                let out_gain = self.sm_out_gain.next(db_to_lin(params.output_gain_db));
                output[i] = sanitize(self.pre_buf[i] * out_gain).clamp(-0.98, 0.98);
            }
            return;
        }

        // Stage 2: Signalsmith Spectral Pitch + Independent Formant Shift
        let target_pitch = params.pitch_semitones.clamp(-12.0, 12.0);
        let target_formant_st = params.formant_tilt.clamp(-1.0, 1.0) * 7.5;

        let mut smoothed_pitch = target_pitch;
        let mut smoothed_formant = target_formant_st;
        for _ in 0..n {
            smoothed_pitch = self.sm_pitch_st.next(target_pitch);
            smoothed_formant = self.sm_formant_st.next(target_formant_st);
        }

        let need_stretch = smoothed_pitch.abs() > 0.04 || smoothed_formant.abs() > 0.04;
        let tonality_limit = (7500.0 / self.sample_rate).clamp(0.08, 0.45);

        if need_stretch {
            if !self.stretch_active {
                self.stretch.reset();
                self.stretch_active = true;
            }
            self.stretch
                .set_params(smoothed_pitch, smoothed_formant, tonality_limit);
            self.stretch
                .process(&self.pre_buf[..n], &mut self.stretch_buf[..n]);
        } else {
            if self.stretch_active {
                self.stretch.reset();
                self.stretch_active = false;
            }
            self.stretch_buf[..n].copy_from_slice(&self.pre_buf[..n]);
        }

        // Stage 3: Optional Clean Sub-Octave Layer (Demon / Titan depth)
        if params.sub_octave_mix > 0.01 {
            if !self.sub_stretch_active {
                self.sub_stretch.reset();
                self.sub_stretch_active = true;
            }
            self.sub_stretch
                .process(&self.pre_buf[..n], &mut self.sub_buf[..n]);
        } else {
            if self.sub_stretch_active {
                self.sub_stretch.reset();
                self.sub_stretch_active = false;
            }
            self.sub_buf[..n].fill(0.0);
        }

        // Stage 4: Mix, Character FX (Robot, Chamber/Radio, Drive, Crush, Chorus, Reverb), Limiter
        if params.radio_filter_enabled {
            self.update_radio_filters(params.radio_low_hz, params.radio_high_hz);
        }

        for i in 0..n {
            let pitch_mix = self.sm_pitch_mix.next(params.pitch_mix.clamp(0.0, 1.0));
            let sub_mix = self.sm_sub_mix.next(params.sub_octave_mix.clamp(0.0, 1.0));
            let out_gain = self.sm_out_gain.next(db_to_lin(params.output_gain_db));

            let sub = if sub_mix > 0.002 {
                self.sub_lp.process(self.sub_buf[i])
            } else {
                0.0
            };

            let mut sig = self.pre_buf[i] * (1.0 - pitch_mix)
                + self.stretch_buf[i] * pitch_mix
                + sub * sub_mix * 0.72;

            // Ring modulator (robot)
            let robot_mix = self.sm_robot_mix.next(params.robot_mix.clamp(0.0, 1.0));
            let mod_wave = (2.0 * PI * self.ring_phase).sin();
            self.ring_phase = (self.ring_phase
                + params.robot_freq_hz.clamp(20.0, 500.0) / self.sample_rate)
                .fract();
            if robot_mix > 0.002 {
                let ring = sig * mod_wave * 1.35;
                sig = sig * (1.0 - robot_mix) + ring * robot_mix;
            }

            // Metallic comb resonator
            let comb_mix = self.sm_comb_mix.next(params.comb_robot_mix.clamp(0.0, 1.0));
            let comb_delayed = self.comb_buf[self.comb_idx];
            self.comb_buf[self.comb_idx] = sanitize(sig + comb_delayed * 0.6);
            self.comb_idx = (self.comb_idx + 1) % self.comb_buf.len();
            if comb_mix > 0.002 {
                sig = sig * (1.0 - comb_mix * 0.45) + comb_delayed * comb_mix * 0.65;
            }

            // Radio / Gas Mask resonant chamber + bandpass
            if params.radio_filter_enabled {
                sig = self.chamber_eq.process(sig);
                sig = self.radio_hp.process(sig);
                sig = self.radio_lp.process(sig);
            }

            // Warm asymmetric overdrive
            let drive = self.sm_drive.next(params.drive_amount.clamp(0.0, 1.0));
            if drive > 0.002 {
                let k = 1.0 + drive * 9.0;
                let norm = k.tanh();
                let asym = if sig > 0.0 { sig * 1.08 } else { sig * 0.94 };
                sig = (asym * k).tanh() / norm;
            }

            // Bitcrusher
            let crush_mix = self.sm_crush_mix.next(params.bitcrush_mix.clamp(0.0, 1.0));
            self.hold_counter += 1.0;
            let ds = params.downsample_factor.clamp(1.0, 16.0);
            if self.hold_counter >= ds {
                self.hold_counter -= ds;
                let levels = 2.0_f32.powf(params.bitcrush_bits.clamp(3.0, 16.0) - 1.0);
                self.hold_sample = (sig * levels).round() / levels;
            }
            if crush_mix > 0.002 {
                sig = sig * (1.0 - crush_mix) + self.hold_sample * crush_mix;
            }

            // Chorus & Reverb
            let chorus_mix = self.sm_chorus_mix.next(params.chorus_mix.clamp(0.0, 1.0));
            let ch = self.chorus.process(sig);
            if chorus_mix > 0.002 {
                sig = sig * (1.0 - chorus_mix * 0.38) + ch * chorus_mix * 0.8;
            }

            let reverb_mix = self.sm_reverb_mix.next(params.reverb_mix.clamp(0.0, 1.0));
            let rv = self.reverb.process(sig, params.reverb_room);
            if reverb_mix > 0.002 {
                sig = sig * (1.0 - reverb_mix * 0.35) + rv * reverb_mix * 0.85;
            }

            let out = sig * out_gain;
            let limited = if out.abs() > 0.86 {
                out.signum() * (0.86 + 0.12 * ((out.abs() - 0.86) / 0.14).tanh())
            } else {
                out
            };

            output[i] = sanitize(limited).clamp(-0.98, 0.98);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::builtin_presets;

    #[test]
    fn noise_gate_suppresses_quiet_floor_and_opens_for_speech() {
        let sr = 48000.0;
        let params = DspParams {
            noise_gate_enabled: true,
            noise_gate_threshold_db: -40.0,
            pitch_semitones: 0.0,
            pitch_mix: 0.0,
            ..DspParams::default()
        };
        let mut proc = VoiceDspProcessor::new(sr, &params);

        let quiet: Vec<f32> = (0..9600)
            .map(|i| 0.0005 * (2.0 * PI * 180.0 * i as f32 / sr).sin())
            .collect();
        let mut out_q = vec![0.0_f32; 9600];
        proc.process_block(&quiet, &mut out_q, &params);
        let max_quiet = out_q[6000..].iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
        assert!(!proc.is_gate_open());
        assert!(max_quiet < 1e-4, "expected gated silence, got {max_quiet}");

        let speech: Vec<f32> = (0..4800)
            .map(|i| 0.25 * (2.0 * PI * 300.0 * i as f32 / sr).sin())
            .collect();
        let mut out_s = vec![0.0_f32; 4800];
        proc.process_block(&speech, &mut out_s, &params);
        let max_speech = out_s[1000..].iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
        assert!(proc.is_gate_open());
        assert!(max_speech > 0.15);
    }

    #[test]
    fn signalsmith_pitch_shifter_doubles_frequency_at_plus_12_semitones() {
        let sr = 48000.0;
        let params = DspParams {
            noise_gate_enabled: false,
            pitch_semitones: 12.0,
            pitch_mix: 1.0,
            formant_tilt: 0.0,
            ..DspParams::default()
        };
        let mut proc = VoiceDspProcessor::new(sr, &params);

        let total = 48000;
        let input: Vec<f32> = (0..total)
            .map(|i| 0.35 * (2.0 * PI * 220.0 * i as f32 / sr).sin())
            .collect();
        let mut output = vec![0.0_f32; total];
        for chunk_start in (0..total).step_by(480) {
            let end = (chunk_start + 480).min(total);
            proc.process_block(&input[chunk_start..end], &mut output[chunk_start..end], &params);
        }

        let warmup = 24000;
        let mut crossings = 0usize;
        for i in (warmup + 1)..total {
            assert!(output[i].is_finite() && output[i].abs() <= 0.98);
            if output[i - 1] <= 0.0 && output[i] > 0.0 {
                crossings += 1;
            }
        }
        let est_freq = crossings as f32 * 2.0;
        assert!(
            (est_freq - 440.0).abs() < 35.0,
            "expected ~440 Hz at +12st, got {est_freq} Hz"
        );
    }

    #[test]
    fn all_builtin_presets_stay_finite_and_bounded() {
        let sr = 48000.0;
        let input: Vec<f32> = (0..4800)
            .map(|i| 0.4 * (2.0 * PI * 250.0 * i as f32 / sr).sin())
            .collect();
        let mut output = vec![0.0_f32; 4800];
        for preset in builtin_presets() {
            let mut proc = VoiceDspProcessor::new(sr, &preset.params);
            for chunk in (0..4800).step_by(480) {
                proc.process_block(
                    &input[chunk..chunk + 480],
                    &mut output[chunk..chunk + 480],
                    &preset.params,
                );
            }
            for &y in &output {
                assert!(
                    y.is_finite() && y.abs() <= 0.9801,
                    "preset {} produced invalid output {}",
                    preset.id,
                    y
                );
            }
        }
    }
}
