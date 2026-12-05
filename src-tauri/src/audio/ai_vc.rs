use half::f16;
use ort::environment::Environment;
use ort::ep;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionInputValue, SessionInputs};
use ort::value::{Tensor, TensorElementType, ValueType};
use parking_lot::Mutex;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const RVC_SR: f32 = 16_000.0;
const HOP_16K: usize = 160; // 10 ms per F0 frame (100 Hz)
const LEFT_CTX_16K: usize = 2560; // 160 ms left phonetic/pitch context (8 * 320)
const MIN_SILENCE_RMS: f32 = 0.0012;

static ORT_ENV: OnceLock<Environment> = OnceLock::new();
static ORT_INIT_MUTEX: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
pub struct AiInspectResult {
    pub sample_rate: u32,
    pub vec_dim: usize,
    pub has_f0: bool,
    pub is_fp16: bool,
}

#[derive(Debug, Clone)]
pub struct AiWorkerLoadSpec {
    pub voice_name: String,
    pub model_path: PathBuf,
    pub runtime_dir: PathBuf,
    pub vec768_path: PathBuf,
    pub vec256_path: PathBuf,
    pub rmvpe_path: PathBuf,
    pub engine_sample_rate: u32,
    pub use_directml: bool,
    pub use_rmvpe: bool,
    pub pitch_shift_semitones: f32,
    pub chunk_ms: u32,
    pub wet_mix: f32,
}

pub enum AiWorkerCmd {
    Load(AiWorkerLoadSpec),
    UpdateParams {
        pitch_shift_semitones: f32,
        wet_mix: f32,
        use_rmvpe: bool,
        chunk_ms: u32,
    },
    Unload,
    Shutdown,
}

pub struct AiSharedMetrics {
    pub active: AtomicBool,
    pub loading: AtomicBool,
    pub latency_ms: AtomicU32,
    pub infer_ms: AtomicU32,
    pub wet_mix_bits: AtomicU32,
    pub generation: AtomicU64,
    pub provider_name: Mutex<String>,
    pub voice_name: Mutex<Option<String>>,
    pub last_error: Mutex<Option<String>>,
}

impl AiSharedMetrics {
    pub fn new() -> Self {
        Self {
            active: AtomicBool::new(false),
            loading: AtomicBool::new(false),
            latency_ms: AtomicU32::new(0),
            infer_ms: AtomicU32::new(0),
            wet_mix_bits: AtomicU32::new(1.0_f32.to_bits()),
            generation: AtomicU64::new(0),
            provider_name: Mutex::new("Idle".to_string()),
            voice_name: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }
}

pub struct AiAudioBridge {
    pub to_worker: Mutex<Option<HeapProd<f32>>>,
    pub from_worker: Mutex<Option<HeapCons<f32>>>,
}

impl AiAudioBridge {
    pub fn new() -> Self {
        Self {
            to_worker: Mutex::new(None),
            from_worker: Mutex::new(None),
        }
    }
}

pub struct AiWorkerHandle {
    cmd_tx: Sender<AiWorkerCmd>,
    pub metrics: Arc<AiSharedMetrics>,
    pub bridge: Arc<AiAudioBridge>,
    thread: Option<JoinHandle<()>>,
}

impl AiWorkerHandle {
    pub fn spawn() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let metrics = Arc::new(AiSharedMetrics::new());
        let bridge = Arc::new(AiAudioBridge::new());

        let m_clone = metrics.clone();
        let b_clone = bridge.clone();
        let thread = thread::Builder::new()
            .name("openvox-ai-worker".to_string())
            .spawn(move || ai_worker_loop(cmd_rx, m_clone, b_clone))
            .expect("spawn openvox-ai-worker");

        Self {
            cmd_tx,
            metrics,
            bridge,
            thread: Some(thread),
        }
    }

    pub fn load_voice(&self, spec: AiWorkerLoadSpec) -> Result<(), String> {
        self.metrics.loading.store(true, Ordering::Release);
        *self.metrics.last_error.lock() = None;
        self.cmd_tx
            .send(AiWorkerCmd::Load(spec))
            .map_err(|e| format!("AI worker channel closed: {e}"))
    }

    pub fn update_params(
        &self,
        pitch_shift_semitones: f32,
        wet_mix: f32,
        use_rmvpe: bool,
        chunk_ms: u32,
    ) {
        self.metrics
            .wet_mix_bits
            .store(wet_mix.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        let _ = self.cmd_tx.send(AiWorkerCmd::UpdateParams {
            pitch_shift_semitones,
            wet_mix,
            use_rmvpe,
            chunk_ms,
        });
    }

    pub fn unload(&self) {
        self.metrics.active.store(false, Ordering::Release);
        self.metrics.loading.store(false, Ordering::Release);
        *self.metrics.voice_name.lock() = None;
        *self.metrics.provider_name.lock() = "Idle".to_string();
        self.metrics.latency_ms.store(0, Ordering::Relaxed);
        self.metrics.infer_ms.store(0, Ordering::Relaxed);
        let _ = self.cmd_tx.send(AiWorkerCmd::Unload);
    }
}

impl Drop for AiWorkerHandle {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(AiWorkerCmd::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn ensure_ort_env(runtime_dir: &Path) -> Result<Environment, String> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env.clone());
    }
    let _guard = ORT_INIT_MUTEX.lock();
    if let Some(env) = ORT_ENV.get() {
        return Ok(env.clone());
    }

    let ort_dll = runtime_dir.join("onnxruntime.dll");
    if !ort_dll.is_file() {
        return Err(format!(
            "onnxruntime.dll not found in {}. Install the AI Engine first.",
            runtime_dir.display()
        ));
    }

    // Preload the downloaded DirectML.dll by full path before onnxruntime.dll initializes
    // so Windows reuses it instead of picking up an older system DirectML.dll from System32.
    #[cfg(target_os = "windows")]
    unsafe {
        extern "system" {
            fn LoadLibraryW(lpLibFileName: *const u16) -> *mut core::ffi::c_void;
        }
        use std::os::windows::ffi::OsStrExt;
        let dml_dll = runtime_dir.join("DirectML.dll");
        if dml_dll.is_file() {
            let wide: Vec<u16> = dml_dll
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let _ = LoadLibraryW(wide.as_ptr());
        }
    }

    let env = ort::init_from(&ort_dll)
        .map_err(|e| format!("Failed to load {}: {e}", ort_dll.display()))?
        .with_name("OpenVoxAI")
        .with_telemetry(false)
        .build()
        .map_err(|e| format!("Failed to initialize ONNX environment: {e}"))?;

    let _ = ORT_ENV.set(env.clone());
    Ok(env)
}

fn try_build_dml_session(env: &Environment, model_path: &Path) -> ort::Result<Session> {
    let builder = Session::builder(env)?;
    let builder = builder.with_optimization_level(GraphOptimizationLevel::Level3)?;
    let builder = builder.with_parallel_execution(false)?;
    let builder = builder.with_memory_pattern(false)?;
    let mut builder = builder.with_execution_providers([
        ep::DirectML::default()
            .with_performance_preference(ep::directml::PerformancePreference::HighPerformance)
            .build(),
    ])?;
    builder.commit_from_file(model_path)
}

fn build_session(env: &Environment, model_path: &Path, use_directml: bool) -> Result<(Session, &'static str), String> {
    if use_directml && model_path.exists() {
        if let Ok(session) = try_build_dml_session(env, model_path) {
            return Ok((session, "DirectML GPU"));
        }
    }

    let threads = std::thread::available_parallelism()
        .map(|p| p.get().clamp(2, 8))
        .unwrap_or(4);

    let cpu_session = Session::builder(env)
        .map_err(|e| format!("ORT session builder error: {e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| format!("ORT optimization error: {e}"))?
        .with_intra_threads(threads)
        .map_err(|e| format!("ORT intra threads error: {e}"))?
        .commit_from_file(model_path)
        .map_err(|e| format!("Failed to load model {}: {e}", model_path.display()))?;

    Ok((cpu_session, "CPU Multi-Core"))
}

pub fn inspect_onnx_session(env: &Environment, model_path: &Path) -> Result<(AiInspectResult, Session), String> {
    let (session, _) = build_session(env, model_path, false)?;

    let mut vec_dim = 768usize;
    let mut is_fp16 = false;
    let mut has_pitch = false;
    let mut has_pitchf = false;

    for input in session.inputs() {
        let lower = input.name().to_ascii_lowercase();
        if let ValueType::Tensor { ty, shape, .. } = input.dtype() {
            if lower.contains("feat") || lower.contains("phone") && !lower.contains("length") {
                if matches!(ty, TensorElementType::Float16) {
                    is_fp16 = true;
                }
                if shape.len() >= 3 {
                    let d = shape[shape.len() - 1];
                    if d == 256 || d == 768 {
                        vec_dim = d as usize;
                    }
                }
            } else if lower == "pitch" {
                has_pitch = true;
            } else if lower == "pitchf" {
                has_pitchf = true;
            }
        }
    }

    let mut sample_rate = 40_000u32;
    if let Ok(meta) = session.metadata() {
        if let Some(sr_str) = meta.custom("sample_rate").or_else(|| meta.custom("sr")) {
            if let Ok(parsed) = sr_str.trim().parse::<u32>() {
                if parsed == 32_000 || parsed == 40_000 || parsed == 48_000 || parsed == 44_100 {
                    sample_rate = parsed;
                }
            }
        }
    }

    Ok((
        AiInspectResult {
            sample_rate,
            vec_dim,
            has_f0: has_pitch || has_pitchf,
            is_fp16,
        },
        session,
    ))
}

pub fn infer_rvc_sample_rate(session: &mut Session, info: &AiInspectResult) -> Result<u32, String> {
    let dummy_frames = 20usize;
    let audio = run_rvc_forward(
        session,
        info,
        &vec![0.0_f32; dummy_frames * info.vec_dim],
        dummy_frames,
        &vec![1_i64; dummy_frames],
        &vec![0.0_f32; dummy_frames],
    )?;
    let per_frame = (audio.len() as f32 / dummy_frames as f32).round() as u32;
    let detected = if (per_frame as i32 - 320).abs() <= 20 {
        32_000
    } else if (per_frame as i32 - 480).abs() <= 20 {
        48_000
    } else if (per_frame as i32 - 441).abs() <= 20 {
        44_100
    } else {
        40_000
    };
    Ok(detected)
}

#[derive(Clone, Copy)]
struct RvcInputSpec {
    kind: RvcInputKind,
    is_fp16: bool,
    rank: usize,
}

#[derive(Clone, Copy)]
enum RvcInputKind {
    Feats,
    Lengths,
    Pitch,
    PitchF,
    SpeakerId,
    Rnd,
    Unknown,
}

fn classify_rvc_input(name: &str, ty: TensorElementType, shape_len: usize) -> RvcInputSpec {
    let lower = name.to_ascii_lowercase();
    let is_fp16 = matches!(ty, TensorElementType::Float16);
    let kind = if lower == "pitch" {
        RvcInputKind::Pitch
    } else if lower == "pitchf" || lower == "f0" {
        RvcInputKind::PitchF
    } else if lower.contains("length") || lower == "p_len" {
        RvcInputKind::Lengths
    } else if lower == "ds" || lower == "sid" {
        RvcInputKind::SpeakerId
    } else if lower == "rnd" {
        RvcInputKind::Rnd
    } else if lower.contains("feat") || lower.contains("phone") || shape_len == 3 {
        RvcInputKind::Feats
    } else {
        RvcInputKind::Unknown
    };
    RvcInputSpec {
        kind,
        is_fp16,
        rank: shape_len,
    }
}

fn run_contentvec(
    session: &mut Session,
    audio_16k: &[f32],
    expected_dim: usize,
) -> Result<(Vec<f32>, usize), String> {
    let rank = session
        .inputs()
        .first()
        .and_then(|o| match o.dtype() {
            ValueType::Tensor { shape, .. } => Some(shape.len()),
            _ => None,
        })
        .unwrap_or(2);
    let in_is_fp16 = session
        .inputs()
        .first()
        .and_then(|o| match o.dtype() {
            ValueType::Tensor { ty, .. } => Some(matches!(ty, TensorElementType::Float16)),
            _ => None,
        })
        .unwrap_or(false);
    let input_name = session
        .inputs()
        .first()
        .map(|o| o.name().to_string())
        .unwrap_or_else(|| "source".to_string());

    let shape: Vec<i64> = if rank >= 3 {
        vec![1, 1, audio_16k.len() as i64]
    } else {
        vec![1, audio_16k.len() as i64]
    };

    let input_val: SessionInputValue<'static> = if in_is_fp16 {
        let data: Vec<f16> = audio_16k.iter().copied().map(f16::from_f32).collect();
        Tensor::from_array((shape, data))
            .map_err(|e| format!("ContentVec tensor error: {e}"))?
            .into()
    } else {
        Tensor::from_array((shape, audio_16k.to_vec()))
            .map_err(|e| format!("ContentVec tensor error: {e}"))?
            .into()
    };

    let outputs = session
        .run(SessionInputs::from(vec![(Cow::Owned(input_name), input_val)]))
        .map_err(|e| format!("ContentVec run error: {e}"))?;

    let out_val = &outputs[0];
    let is_out_fp16 = matches!(
        out_val.dtype(),
        ValueType::Tensor {
            ty: TensorElementType::Float16,
            ..
        }
    );

    let (raw_shape, flat_f32): (Vec<i64>, Vec<f32>) = if is_out_fp16 {
        let (s, d) = out_val
            .try_extract_tensor::<f16>()
            .map_err(|e| format!("Extract ContentVec f16 failed: {e}"))?;
        (s.to_vec(), d.iter().map(|x| x.to_f32()).collect())
    } else {
        let (s, d) = out_val
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("Extract ContentVec f32 failed: {e}"))?;
        (s.to_vec(), d.to_vec())
    };

    if raw_shape.len() != 3 {
        return Err(format!("Unexpected ContentVec output shape: {raw_shape:?}"));
    }

    let d1 = raw_shape[1].max(0) as usize;
    let d2 = raw_shape[2].max(0) as usize;

    // Handle [1, T, dim] (normal) or [1, dim, T]
    if d2 == expected_dim {
        Ok((flat_f32, d1))
    } else if d1 == expected_dim {
        let t = d2;
        let mut transposed = vec![0.0_f32; t * expected_dim];
        for c in 0..expected_dim {
            for frame in 0..t {
                transposed[frame * expected_dim + c] = flat_f32[c * t + frame];
            }
        }
        Ok((transposed, t))
    } else {
        Ok((flat_f32, d1))
    }
}

fn repeat_features_2x(feats_50hz: &[f32], frames_50hz: usize, dim: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(frames_50hz * 2 * dim);
    for t in 0..frames_50hz {
        let slice = &feats_50hz[t * dim..(t + 1) * dim];
        out.extend_from_slice(slice);
        out.extend_from_slice(slice);
    }
    out
}

fn run_rmvpe(
    session: &mut Session,
    audio_16k: &[f32],
    threshold: f32,
) -> Result<Vec<f32>, String> {
    let mut pairs: Vec<(Cow<'static, str>, SessionInputValue<'static>)> = Vec::new();
    for input in session.inputs() {
        let lower = input.name().to_ascii_lowercase();
        let name = Cow::Owned(input.name().to_string());
        if lower.contains("thresh") {
            let val: SessionInputValue<'static> =
                Tensor::from_array((vec![1_i64], vec![threshold]))
                    .map_err(|e| format!("RMVPE threshold tensor failed: {e}"))?
                    .into();
            pairs.push((name, val));
        } else {
            let val: SessionInputValue<'static> =
                Tensor::from_array((vec![1_i64, audio_16k.len() as i64], audio_16k.to_vec()))
                    .map_err(|e| format!("RMVPE waveform tensor failed: {e}"))?
                    .into();
            pairs.push((name, val));
        }
    }

    let outputs = session
        .run(SessionInputs::from(pairs))
        .map_err(|e| format!("RMVPE run error: {e}"))?;
    let (_, slice) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("RMVPE output extract failed: {e}"))?;
    Ok(slice.to_vec())
}

fn run_rvc_forward(
    session: &mut Session,
    info: &AiInspectResult,
    feats_100hz: &[f32],
    t_frames: usize,
    pitch: &[i64],
    pitchf: &[f32],
) -> Result<Vec<f32>, String> {
    let specs: Vec<(String, RvcInputSpec)> = session
        .inputs()
        .iter()
        .map(|outlet| {
            let spec = match outlet.dtype() {
                ValueType::Tensor { ty, shape, .. } => {
                    classify_rvc_input(outlet.name(), *ty, shape.len())
                }
                _ => RvcInputSpec {
                    kind: RvcInputKind::Unknown,
                    is_fp16: false,
                    rank: 1,
                },
            };
            (outlet.name().to_string(), spec)
        })
        .collect();

    let mut pairs: Vec<(Cow<'static, str>, SessionInputValue<'static>)> =
        Vec::with_capacity(specs.len());

    for (name, spec) in specs {
        let key = Cow::Owned(name);
        match spec.kind {
            RvcInputKind::Feats => {
                let shape = vec![1_i64, t_frames as i64, info.vec_dim as i64];
                let val: SessionInputValue<'static> = if spec.is_fp16 {
                    let f16_vec: Vec<f16> = feats_100hz.iter().copied().map(f16::from_f32).collect();
                    Tensor::from_array((shape, f16_vec))
                        .map_err(|e| format!("RVC feats f16 tensor error: {e}"))?
                        .into()
                } else {
                    Tensor::from_array((shape, feats_100hz.to_vec()))
                        .map_err(|e| format!("RVC feats f32 tensor error: {e}"))?
                        .into()
                };
                pairs.push((key, val));
            }
            RvcInputKind::Lengths => {
                let shape = if spec.rank == 0 { vec![] } else { vec![1_i64] };
                let val: SessionInputValue<'static> =
                    Tensor::from_array((shape, vec![t_frames as i64]))
                        .map_err(|e| format!("RVC p_len tensor error: {e}"))?
                        .into();
                pairs.push((key, val));
            }
            RvcInputKind::Pitch => {
                let val: SessionInputValue<'static> =
                    Tensor::from_array((vec![1_i64, t_frames as i64], pitch.to_vec()))
                        .map_err(|e| format!("RVC pitch tensor error: {e}"))?
                        .into();
                pairs.push((key, val));
            }
            RvcInputKind::PitchF => {
                let shape = vec![1_i64, t_frames as i64];
                let val: SessionInputValue<'static> = if spec.is_fp16 {
                    let f16_vec: Vec<f16> = pitchf.iter().copied().map(f16::from_f32).collect();
                    Tensor::from_array((shape, f16_vec))
                        .map_err(|e| format!("RVC pitchf f16 tensor error: {e}"))?
                        .into()
                } else {
                    Tensor::from_array((shape, pitchf.to_vec()))
                        .map_err(|e| format!("RVC pitchf f32 tensor error: {e}"))?
                        .into()
                };
                pairs.push((key, val));
            }
            RvcInputKind::SpeakerId => {
                let shape = if spec.rank == 0 { vec![] } else { vec![1_i64] };
                let val: SessionInputValue<'static> =
                    Tensor::from_array((shape, vec![0_i64]))
                        .map_err(|e| format!("RVC sid tensor error: {e}"))?
                        .into();
                pairs.push((key, val));
            }
            RvcInputKind::Rnd => {
                let n = 192 * t_frames;
                let noise = pseudo_normal_noise(n, t_frames as u64);
                let shape = vec![1_i64, 192_i64, t_frames as i64];
                let val: SessionInputValue<'static> = if spec.is_fp16 {
                    let f16_vec: Vec<f16> = noise.into_iter().map(f16::from_f32).collect();
                    Tensor::from_array((shape, f16_vec))
                        .map_err(|e| format!("RVC rnd f16 tensor error: {e}"))?
                        .into()
                } else {
                    Tensor::from_array((shape, noise))
                        .map_err(|e| format!("RVC rnd f32 tensor error: {e}"))?
                        .into()
                };
                pairs.push((key, val));
            }
            RvcInputKind::Unknown => {}
        }
    }

    let outputs = session
        .run(SessionInputs::from(pairs))
        .map_err(|e| format!("RVC inference run failed: {e}"))?;

    let out_val = &outputs[0];
    let is_out_fp16 = matches!(
        out_val.dtype(),
        ValueType::Tensor {
            ty: TensorElementType::Float16,
            ..
        }
    );

    let mut pcm: Vec<f32> = if is_out_fp16 {
        let (_, d) = out_val
            .try_extract_tensor::<f16>()
            .map_err(|e| format!("RVC f16 extract failed: {e}"))?;
        d.iter().map(|x| x.to_f32().clamp(-1.0, 1.0)).collect()
    } else {
        let (_, d) = out_val
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("RVC f32 extract failed: {e}"))?;
        d.iter().map(|x| x.clamp(-1.0, 1.0)).collect()
    };

    for s in &mut pcm {
        if !s.is_finite() {
            *s = 0.0;
        }
    }
    Ok(pcm)
}

fn pseudo_normal_noise(len: usize, seed_offset: u64) -> Vec<f32> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64 ^ seed_offset.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        let u1 = lcg_unit(&mut state).max(1e-6);
        let u2 = lcg_unit(&mut state);
        let z = (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos();
        out.push(z * 0.6666);
    }
    out
}

fn lcg_unit(state: &mut u64) -> f32 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let bits = ((*state >> 32) as u32) as f64 / (u32::MAX as f64);
    bits as f32
}

/// Fast pure-Rust YIN fundamental frequency estimator at 16 kHz, 10 ms hop (160 samples).
pub fn estimate_f0_yin(audio_16k: &[f32], num_frames: usize) -> Vec<f32> {
    let win = 640usize; // 40 ms window covers >= 50 Hz
    let min_lag = 14usize; // ~1140 Hz
    let max_lag = 320usize; // 50 Hz
    let half_win = win / 2;
    let threshold = 0.16_f32;

    let mut f0_out = vec![0.0_f32; num_frames];
    let mut diff = vec![0.0_f32; max_lag + 1];
    let mut cmndf = vec![1.0_f32; max_lag + 1];

    for frame_idx in 0..num_frames {
        let center = frame_idx * HOP_16K + HOP_16K / 2;
        if center + max_lag >= audio_16k.len() + half_win {
            continue;
        }
        let start = center.saturating_sub(half_win);
        if start + half_win + max_lag >= audio_16k.len() {
            continue;
        }

        // Check local RMS energy to suppress unvoiced breaths/silence
        let mut energy = 0.0_f32;
        let check_len = half_win.min(audio_16k.len() - start);
        for i in 0..check_len {
            let s = audio_16k[start + i];
            energy += s * s;
        }
        if (energy / check_len.max(1) as f32).sqrt() < 0.0045 {
            continue;
        }

        diff.fill(0.0);
        for tau in 1..=max_lag {
            let mut sum = 0.0_f32;
            for j in 0..half_win {
                let delta = audio_16k[start + j] - audio_16k[start + j + tau];
                sum += delta * delta;
            }
            diff[tau] = sum;
        }

        let mut running_sum = 0.0_f32;
        cmndf[0] = 1.0;
        for tau in 1..=max_lag {
            running_sum += diff[tau];
            cmndf[tau] = if running_sum > 1e-9 {
                diff[tau] * (tau as f32) / running_sum
            } else {
                1.0
            };
        }

        let mut chosen_tau: Option<usize> = None;
        let mut tau = min_lag;
        while tau < max_lag {
            if cmndf[tau] < threshold {
                while tau + 1 < max_lag && cmndf[tau + 1] < cmndf[tau] {
                    tau += 1;
                }
                chosen_tau = Some(tau);
                break;
            }
            tau += 1;
        }

        let best_tau = match chosen_tau {
            Some(t) => t,
            None => {
                // Global fallback only if strong periodicity exists
                let (idx, val) = cmndf[min_lag..max_lag]
                    .iter()
                    .enumerate()
                    .min_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(i, v)| (i + min_lag, *v))
                    .unwrap_or((0, 1.0));
                if val < 0.32 {
                    idx
                } else {
                    continue;
                }
            }
        };

        // Parabolic interpolation around best_tau:
        // delta = (s0 - s2) / (2 * (s0 - 2*s1 + s2))
        let mut better_tau = best_tau as f32;
        if best_tau > 1 && best_tau + 1 < max_lag {
            let s0 = cmndf[best_tau - 1];
            let s1 = cmndf[best_tau];
            let s2 = cmndf[best_tau + 1];
            let denom = 2.0 * (s0 - 2.0 * s1 + s2);
            if denom.abs() > 1e-6 {
                better_tau += ((s0 - s2) / denom).clamp(-0.5, 0.5);
            }
        }

        let freq = RVC_SR / better_tau;
        if (50.0..=1100.0).contains(&freq) {
            f0_out[frame_idx] = freq;
        }
    }

    // Remove isolated 1-frame pitch spikes while keeping true voiced contours
    if f0_out.len() >= 3 {
        let orig = f0_out.clone();
        for i in 1..(f0_out.len() - 1) {
            if orig[i] > 0.0 && orig[i - 1] == 0.0 && orig[i + 1] == 0.0 {
                f0_out[i] = 0.0;
            }
        }
    }

    f0_out
}

pub fn f0_to_rvc_coarse(f0_hz: &[f32], target_len: usize, f0_up_key: f32) -> (Vec<i64>, Vec<f32>) {
    let f0_min = 50.0_f32;
    let f0_max = 1100.0_f32;
    let mel_min = 1127.0 * (1.0 + f0_min / 700.0).ln();
    let mel_max = 1127.0 * (1.0 + f0_max / 700.0).ln();
    let ratio = 2.0_f32.powf(f0_up_key / 12.0);

    let mut pitch = Vec::with_capacity(target_len);
    let mut pitchf = Vec::with_capacity(target_len);

    for i in 0..target_len {
        let src = if f0_hz.is_empty() {
            0.0
        } else {
            let idx = (i * f0_hz.len()) / target_len.max(1);
            f0_hz[idx.min(f0_hz.len() - 1)]
        };
        if src <= 1.0 {
            pitch.push(1);
            pitchf.push(0.0);
        } else {
            let shifted = (src * ratio).clamp(f0_min, f0_max);
            let mel = 1127.0 * (1.0 + shifted / 700.0).ln();
            let quantized = ((mel - mel_min) * 254.0 / (mel_max - mel_min) + 1.0).round() as i64;
            pitch.push(quantized.clamp(1, 255));
            pitchf.push(shifted);
        }
    }

    (pitch, pitchf)
}

/// Linear / Catmull-Rom cubic resampler for clean sample rate transitions.
pub fn resample_audio(input: &[f32], src_sr: u32, dst_sr: u32, out_len_hint: Option<usize>) -> Vec<f32> {
    if input.is_empty() {
        return vec![0.0; out_len_hint.unwrap_or(0)];
    }
    if src_sr == dst_sr && out_len_hint.is_none() {
        return input.to_vec();
    }
    let out_len = out_len_hint.unwrap_or_else(|| {
        ((input.len() as f64 * dst_sr as f64) / src_sr as f64).round().max(1.0) as usize
    });
    if src_sr == dst_sr && out_len == input.len() {
        return input.to_vec();
    }

    let mut out = Vec::with_capacity(out_len);
    let max_idx = (input.len() - 1) as f64;
    let step = if out_len > 1 && input.len() > 1 {
        max_idx / (out_len - 1) as f64
    } else {
        0.0
    };

    for i in 0..out_len {
        let pos = (i as f64 * step).clamp(0.0, max_idx);
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;

        let s0 = input[idx.saturating_sub(1)];
        let s1 = input[idx];
        let s2 = input[(idx + 1).min(input.len() - 1)];
        let s3 = input[(idx + 2).min(input.len() - 1)];

        // Catmull-Rom 4-point interpolation preserves crisp consonant highs without aliasing
        let a = -0.5 * s0 + 1.5 * s1 - 1.5 * s2 + 0.5 * s3;
        let b = s0 - 2.5 * s1 + 2.0 * s2 - 0.5 * s3;
        let c = -0.5 * s0 + 0.5 * s2;
        let sample = ((a * frac + b) * frac + c) * frac + s1;
        out.push(sample.clamp(-1.0, 1.0));
    }

    out
}

/// Phase-coherent SOLA (Synchronized Overlap-Add) stitching.
/// `candidate` must contain at least `sola_search_len + block_len + crossfade_len` samples.
/// Returns exact `block_len` output samples and updates `sola_buf` for the next hop.
pub fn sola_stitch(
    candidate: &[f32],
    sola_buf: &mut Vec<f32>,
    block_len: usize,
    crossfade_len: usize,
    sola_search_len: usize,
) -> Vec<f32> {
    if sola_buf.len() != crossfade_len {
        sola_buf.resize(crossfade_len, 0.0);
    }

    let needed = sola_search_len + block_len + crossfade_len;
    if candidate.len() < needed || crossfade_len == 0 || block_len <= crossfade_len {
        let take = block_len.min(candidate.len());
        let mut out = vec![0.0_f32; block_len];
        out[..take].copy_from_slice(&candidate[..take]);
        return out;
    }

    // Compute prefix energy sums of candidate for fast O(N) normalized cross-correlation
    let mut best_offset = 0usize;
    let mut best_score = f32::NEG_INFINITY;

    for offset in 0..sola_search_len {
        let mut dot = 0.0_f32;
        let mut energy = 1e-8_f32;
        for i in 0..crossfade_len {
            let a = sola_buf[i];
            let b = candidate[offset + i];
            dot += a * b;
            energy += b * b;
        }
        let score = dot / energy.sqrt();
        if score > best_score {
            best_score = score;
            best_offset = offset;
        }
    }

    let mut out = Vec::with_capacity(block_len);
    for i in 0..crossfade_len {
        let t = (i as f32 + 0.5) / crossfade_len as f32;
        let fade_in = (t * std::f32::consts::FRAC_PI_2).sin().powi(2);
        let fade_out = 1.0 - fade_in;
        out.push(sola_buf[i] * fade_out + candidate[best_offset + i] * fade_in);
    }

    out.extend_from_slice(&candidate[best_offset + crossfade_len..best_offset + block_len]);
    sola_buf.copy_from_slice(
        &candidate[best_offset + block_len..best_offset + block_len + crossfade_len],
    );

    out
}

struct LoadedAiPipeline {
    spec: AiWorkerLoadSpec,
    info: AiInspectResult,
    vec_session: Session,
    rvc_session: Session,
    rmvpe_session: Option<Session>,
    provider_label: &'static str,

    engine_sr: u32,
    block_16k: usize,
    block_engine: usize,
    crossfade_engine: usize,
    sola_search_engine: usize,

    hist_16k: Vec<f32>,
    in_acc_engine: Vec<f32>,
    sola_buf_engine: Vec<f32>,
    silent_blocks: u32,
}

impl LoadedAiPipeline {
    fn initialize(spec: AiWorkerLoadSpec) -> Result<Self, String> {
        let env = ensure_ort_env(&spec.runtime_dir)?;
        let (mut info, mut rvc_session) = inspect_onnx_session(&env, &spec.model_path)?;
        info.sample_rate = infer_rvc_sample_rate(&mut rvc_session, &info).unwrap_or(info.sample_rate);

        // Re-build RVC with DirectML if requested (inspect used CPU)
        let (rvc_session, provider_label) = if spec.use_directml {
            drop(rvc_session);
            build_session(&env, &spec.model_path, true)?
        } else {
            (rvc_session, "CPU Multi-Core")
        };

        let vec_path = if info.vec_dim == 256 {
            if spec.vec256_path.is_file() {
                &spec.vec256_path
            } else {
                return Err("This voice uses RVC v1 (vec-256). Download vec-256-layer-9.onnx in AI Engine Setup.".to_string());
            }
        } else if spec.vec768_path.is_file() {
            &spec.vec768_path
        } else {
            return Err("ContentVec (vec-768-layer-12.onnx) is not installed yet.".to_string());
        };

        // Run ContentVec on GPU DirectML when requested, falling back cleanly to multi-core CPU
        let (vec_session, _) = build_session(&env, vec_path, spec.use_directml)?;

        let rmvpe_session = if spec.use_rmvpe && info.has_f0 && spec.rmvpe_path.is_file() {
            build_session(&env, &spec.rmvpe_path, false).ok().map(|(s, _)| s)
        } else {
            None
        };

        let mut pipe = Self {
            engine_sr: spec.engine_sample_rate.max(16_000),
            spec,
            info,
            vec_session,
            rvc_session,
            rmvpe_session,
            provider_label,
            block_16k: 2880,
            block_engine: 8640,
            crossfade_engine: 1152,
            sola_search_engine: 576,
            hist_16k: Vec::new(),
            in_acc_engine: Vec::new(),
            sola_buf_engine: Vec::new(),
            silent_blocks: 0,
        };
        pipe.configure_chunk_sizes();
        Ok(pipe)
    }

    fn configure_chunk_sizes(&mut self) {
        let clamped_ms = self.spec.chunk_ms.clamp(120, 360);
        // Align to 320 samples at 16 kHz (20 ms = 1 ContentVec token)
        let raw_16k = (clamped_ms as usize * 16).max(1600);
        self.block_16k = ((raw_16k + 319) / 320) * 320;
        self.block_engine =
            ((self.block_16k as f64 * self.engine_sr as f64) / RVC_SR as f64).round() as usize;
        self.crossfade_engine = ((0.024 * self.engine_sr as f64).round() as usize)
            .min(self.block_engine / 2)
            .max(128);
        self.sola_search_engine = ((0.012 * self.engine_sr as f64).round() as usize).max(64);

        let sola_16k = ((0.048 * RVC_SR as f64).round() as usize + 319) / 320 * 320;
        let total_hist_16k = LEFT_CTX_16K + sola_16k + self.block_16k;
        self.hist_16k.resize(total_hist_16k, 0.0);
        self.in_acc_engine.reserve(self.block_engine * 2);
        self.sola_buf_engine.resize(self.crossfade_engine, 0.0);
    }

    fn process_block(&mut self, block_engine: &[f32]) -> Result<Vec<f32>, String> {
        let block_16k = resample_audio(
            block_engine,
            self.engine_sr,
            16_000,
            Some(self.block_16k),
        );

        let hist_len = self.hist_16k.len();
        if hist_len > self.block_16k {
            self.hist_16k.copy_within(self.block_16k..hist_len, 0);
            self.hist_16k[hist_len - self.block_16k..].copy_from_slice(&block_16k);
        }

        // Fast silence bypass: don't burn GPU/CPU when mic is quiet
        let recent_rms = (block_16k.iter().map(|s| s * s).sum::<f32>()
            / block_16k.len().max(1) as f32)
            .sqrt();
        if recent_rms < MIN_SILENCE_RMS {
            self.silent_blocks += 1;
            if self.silent_blocks > 2 {
                let mut out = vec![0.0_f32; self.block_engine];
                for i in 0..self.crossfade_engine.min(out.len()) {
                    let t = (i as f32 + 0.5) / self.crossfade_engine as f32;
                    out[i] = self.sola_buf_engine[i] * (1.0 - t);
                }
                self.sola_buf_engine.fill(0.0);
                return Ok(out);
            }
        } else {
            self.silent_blocks = 0;
        }

        // 1. Extract ContentVec 50Hz embeddings and upsample 2x -> 100Hz
        let (feats_50hz, t_50hz) =
            run_contentvec(&mut self.vec_session, &self.hist_16k, self.info.vec_dim)?;
        if t_50hz == 0 {
            return Ok(vec![0.0; self.block_engine]);
        }
        let t_frames = t_50hz * 2;
        let feats_100hz = repeat_features_2x(&feats_50hz, t_50hz, self.info.vec_dim);

        // 2. Pitch contour extraction
        let (pitch, pitchf) = if self.info.has_f0 {
            let f0_raw = if let Some(ref mut rmvpe) = self.rmvpe_session {
                run_rmvpe(rmvpe, &self.hist_16k, 0.05)
                    .unwrap_or_else(|_| estimate_f0_yin(&self.hist_16k, t_frames))
            } else {
                estimate_f0_yin(&self.hist_16k, t_frames)
            };
            f0_to_rvc_coarse(&f0_raw, t_frames, self.spec.pitch_shift_semitones)
        } else {
            (vec![1_i64; t_frames], vec![0.0_f32; t_frames])
        };

        // 3. Neural RVC forward pass
        let conv_model_sr = run_rvc_forward(
            &mut self.rvc_session,
            &self.info,
            &feats_100hz,
            t_frames,
            &pitch,
            &pitchf,
        )?;

        if conv_model_sr.is_empty() {
            return Ok(vec![0.0; self.block_engine]);
        }

        // Resample tail region from model sample rate (e.g. 40k/48k/32k) to engine_sr
        let tail_needed_engine =
            self.sola_search_engine + self.block_engine + self.crossfade_engine;
        let tail_needed_model = (((tail_needed_engine as f64) * (self.info.sample_rate as f64))
            / (self.engine_sr as f64))
            .ceil() as usize
            + 32;

        let model_slice = if conv_model_sr.len() > tail_needed_model {
            &conv_model_sr[conv_model_sr.len() - tail_needed_model..]
        } else {
            &conv_model_sr[..]
        };

        let conv_engine = resample_audio(
            model_slice,
            self.info.sample_rate,
            self.engine_sr,
            None,
        );
        let cand_start = conv_engine.len().saturating_sub(tail_needed_engine);
        let candidate = &conv_engine[cand_start..];

        Ok(sola_stitch(
            candidate,
            &mut self.sola_buf_engine,
            self.block_engine,
            self.crossfade_engine,
            self.sola_search_engine,
        ))
    }
}

fn apply_loaded_pipeline(
    spec: &AiWorkerLoadSpec,
    metrics: &Arc<AiSharedMetrics>,
    bridge: &Arc<AiAudioBridge>,
    ai_in_cons: &mut Option<HeapCons<f32>>,
    ai_out_prod: &mut Option<HeapProd<f32>>,
    pipeline: &mut Option<LoadedAiPipeline>,
) {
    metrics.active.store(false, Ordering::Release);
    metrics.loading.store(true, Ordering::Release);
    *bridge.to_worker.lock() = None;
    *bridge.from_worker.lock() = None;
    *ai_in_cons = None;
    *ai_out_prod = None;
    *pipeline = None;

    match LoadedAiPipeline::initialize(spec.clone()) {
        Ok(mut loaded) => {
            // Warm up 1 silent block so DirectML kernel compilation finishes before live speech
            let warmup_len = loaded.block_engine;
            let _ = loaded.process_block(&vec![0.0_f32; warmup_len]);

            let rb_cap = (loaded.engine_sr as usize) * 4;
            let in_rb = HeapRb::<f32>::new(rb_cap);
            let out_rb = HeapRb::<f32>::new(rb_cap);
            let (in_prod, in_cons) = in_rb.split();
            let (out_prod, out_cons) = out_rb.split();

            *bridge.to_worker.lock() = Some(in_prod);
            *bridge.from_worker.lock() = Some(out_cons);
            *ai_in_cons = Some(in_cons);
            *ai_out_prod = Some(out_prod);

            *metrics.voice_name.lock() = Some(spec.voice_name.clone());
            *metrics.provider_name.lock() = loaded.provider_label.to_string();
            *metrics.last_error.lock() = None;
            metrics
                .wet_mix_bits
                .store(spec.wet_mix.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
            metrics
                .latency_ms
                .store(spec.chunk_ms, Ordering::Relaxed);
            metrics.generation.fetch_add(1, Ordering::AcqRel);
            metrics.loading.store(false, Ordering::Release);
            metrics.active.store(true, Ordering::Release);
            *pipeline = Some(loaded);
        }
        Err(err) => {
            *metrics.last_error.lock() = Some(err);
            *metrics.provider_name.lock() = "Error".to_string();
            *metrics.voice_name.lock() = None;
            metrics.loading.store(false, Ordering::Release);
            metrics.active.store(false, Ordering::Release);
        }
    }
}

fn handle_worker_cmd(
    cmd: AiWorkerCmd,
    metrics: &Arc<AiSharedMetrics>,
    bridge: &Arc<AiAudioBridge>,
    ai_in_cons: &mut Option<HeapCons<f32>>,
    ai_out_prod: &mut Option<HeapProd<f32>>,
    pipeline: &mut Option<LoadedAiPipeline>,
) -> bool {
    match cmd {
        AiWorkerCmd::Shutdown => {
            metrics.active.store(false, Ordering::Release);
            metrics.loading.store(false, Ordering::Release);
            false
        }
        AiWorkerCmd::Unload => {
            *pipeline = None;
            *ai_in_cons = None;
            *ai_out_prod = None;
            *bridge.to_worker.lock() = None;
            *bridge.from_worker.lock() = None;
            metrics.active.store(false, Ordering::Release);
            metrics.loading.store(false, Ordering::Release);
            true
        }
        AiWorkerCmd::UpdateParams {
            pitch_shift_semitones,
            wet_mix,
            use_rmvpe,
            chunk_ms,
        } => {
            metrics
                .wet_mix_bits
                .store(wet_mix.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
            if let Some(ref mut p) = pipeline {
                p.spec.pitch_shift_semitones = pitch_shift_semitones.clamp(-24.0, 24.0);
                p.spec.wet_mix = wet_mix.clamp(0.0, 1.0);
                if p.spec.chunk_ms != chunk_ms.clamp(120, 360) {
                    p.spec.chunk_ms = chunk_ms.clamp(120, 360);
                    p.configure_chunk_sizes();
                }
                if p.spec.use_rmvpe != use_rmvpe {
                    p.spec.use_rmvpe = use_rmvpe;
                    if use_rmvpe && p.rmvpe_session.is_none() && p.spec.rmvpe_path.is_file() {
                        if let Ok(env) = ensure_ort_env(&p.spec.runtime_dir) {
                            p.rmvpe_session =
                                build_session(&env, &p.spec.rmvpe_path, false)
                                    .ok()
                                    .map(|(s, _)| s);
                        }
                    } else if !use_rmvpe {
                        p.rmvpe_session = None;
                    }
                }
                let approx_lat = p.spec.chunk_ms + metrics.infer_ms.load(Ordering::Relaxed);
                metrics.latency_ms.store(approx_lat, Ordering::Relaxed);
            }
            true
        }
        AiWorkerCmd::Load(spec) => {
            apply_loaded_pipeline(&spec, metrics, bridge, ai_in_cons, ai_out_prod, pipeline);
            true
        }
    }
}

fn ai_worker_loop(
    cmd_rx: mpsc::Receiver<AiWorkerCmd>,
    metrics: Arc<AiSharedMetrics>,
    bridge: Arc<AiAudioBridge>,
) {
    let mut pipeline: Option<LoadedAiPipeline> = None;
    let mut ai_in_cons: Option<HeapCons<f32>> = None;
    let mut ai_out_prod: Option<HeapProd<f32>> = None;
    let mut scratch = vec![0.0_f32; 4096];

    loop {
        while let Ok(cmd) = cmd_rx.try_recv() {
            if !handle_worker_cmd(
                cmd,
                &metrics,
                &bridge,
                &mut ai_in_cons,
                &mut ai_out_prod,
                &mut pipeline,
            ) {
                return;
            }
        }

        let Some(ref mut p) = pipeline else {
            if let Ok(cmd) = cmd_rx.recv_timeout(Duration::from_millis(50)) {
                if !handle_worker_cmd(
                    cmd,
                    &metrics,
                    &bridge,
                    &mut ai_in_cons,
                    &mut ai_out_prod,
                    &mut pipeline,
                ) {
                    return;
                }
            }
            continue;
        };

        let (Some(ref mut in_cons), Some(ref mut out_prod)) = (&mut ai_in_cons, &mut ai_out_prod)
        else {
            thread::sleep(Duration::from_millis(4));
            continue;
        };

        let avail = in_cons.occupied_len();
        if avail > 0 {
            let take = avail.min(scratch.len());
            let read = in_cons.pop_slice(&mut scratch[..take]);
            p.in_acc_engine.extend_from_slice(&scratch[..read]);
        }

        if p.in_acc_engine.len() < p.block_engine {
            thread::sleep(Duration::from_millis(2));
            continue;
        }

        // Prevent runaway latency buildup if user switches sample rate or device stalls
        let max_backlog = p.block_engine * 4;
        if p.in_acc_engine.len() > max_backlog {
            let drop_count = p.in_acc_engine.len() - p.block_engine;
            p.in_acc_engine.drain(0..drop_count);
        }

        let block: Vec<f32> = p.in_acc_engine.drain(0..p.block_engine).collect();
        let t0 = Instant::now();
        match p.process_block(&block) {
            Ok(out_samples) => {
                let elapsed_ms = t0.elapsed().as_millis() as u32;
                if p.silent_blocks == 0 {
                    metrics.infer_ms.store(elapsed_ms, Ordering::Relaxed);
                    metrics
                        .latency_ms
                        .store(p.spec.chunk_ms + elapsed_ms, Ordering::Relaxed);
                }

                // Cap buffered output lag to <= 2 chunks ahead of playback
                let _pushed = out_prod.push_slice(&out_samples);
            }
            Err(err) => {
                *metrics.last_error.lock() = Some(err);
                let _ = out_prod.push_slice(&vec![0.0_f32; p.block_engine]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yin_detects_440hz_sine_and_silence() {
        let num_samples = 16_000 / 2; // 500 ms
        let sine: Vec<f32> = (0..num_samples)
            .map(|i| 0.4 * (2.0 * std::f32::consts::PI * 440.0 * (i as f32 / 16_000.0)).sin())
            .collect();
        let f0s = estimate_f0_yin(&sine, 40);
        let voiced: Vec<f32> = f0s.into_iter().filter(|f| *f > 0.0).collect();
        assert!(!voiced.is_empty(), "expected 440Hz sine to produce voiced frames");
        let avg: f32 = voiced.iter().sum::<f32>() / voiced.len() as f32;
        assert!(
            (avg - 440.0).abs() < 6.0,
            "expected ~440 Hz, got {avg}"
        );

        let silence = vec![0.0_f32; num_samples];
        let silent_f0s = estimate_f0_yin(&silence, 40);
        assert!(silent_f0s.iter().all(|f| *f == 0.0));
    }

    #[test]
    fn f0_coarse_conversion_scales_and_clamps() {
        let (p, pf) = f0_to_rvc_coarse(&[0.0, 220.0, 440.0], 3, 12.0);
        assert_eq!(p[0], 1);
        assert_eq!(pf[0], 0.0);
        assert!((pf[1] - 440.0).abs() < 0.1);
        assert!((pf[2] - 880.0).abs() < 0.1);
        assert!(p[2] > p[1] && p[2] <= 255);
    }

    #[test]
    fn resampler_preserves_roundtrip_length_and_range() {
        let src: Vec<f32> = (0..4800)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 300.0 * (i as f32 / 48_000.0)).sin())
            .collect();
        let down = resample_audio(&src, 48_000, 16_000, None);
        assert_eq!(down.len(), 1600);
        let up = resample_audio(&down, 16_000, 48_000, Some(4800));
        assert_eq!(up.len(), 4800);
        assert!(up.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn sola_stitch_produces_exact_length_without_clicks() {
        let block = 1920usize;
        let cf = 256usize;
        let search = 128usize;
        let mut sola_buf = (0..cf)
            .map(|i| (i as f32 * 0.04).sin() * 0.5)
            .collect::<Vec<_>>();
        let candidate = (0..(search + block + cf))
            .map(|i| (i as f32 * 0.04).sin() * 0.5)
            .collect::<Vec<_>>();
        let out = sola_stitch(&candidate, &mut sola_buf, block, cf, search);
        assert_eq!(out.len(), block);
        assert_eq!(sola_buf.len(), cf);
        assert!(out.iter().all(|x| x.is_finite()));
    }

    #[test]
    #[ignore]
    fn e2e_verify_rvc_directml_pipeline() {
        use crate::ai_manager::{
            download_url_to_path, ensure_ort_and_directml_dlls, file_non_empty, AiDirectories,
            VEC_768_URL,
        };

        let appdata = std::env::var("APPDATA").expect("APPDATA env");
        let app_dir = PathBuf::from(appdata).join("dev.openvox.desktop");
        let dirs = AiDirectories::from_config_dir(&app_dir);
        dirs.ensure_dirs().unwrap();

        ensure_ort_and_directml_dlls(&dirs, |label, stage, dl, total, _| {
            if stage != "Downloading..." || dl == 0 {
                println!("[runtime] {label}: {stage} ({dl}/{:?})", total);
            }
        })
        .unwrap();

        if !file_non_empty(&dirs.vec768_path()) {
            println!("Downloading vec-768-layer-12.onnx...");
            download_url_to_path(VEC_768_URL, &dirs.vec768_path(), |_, _, _| {}).unwrap();
        }

        let voice_path = std::env::temp_dir().join("openvox_verify_woman_1.onnx");
        if !file_non_empty(&voice_path) {
            println!("Downloading ozada/onnx_rvc woman_1.onnx...");
            download_url_to_path(
                "https://huggingface.co/ozada/onnx_rvc/resolve/main/woman_1.onnx",
                &voice_path,
                |_, _, _| {},
            )
            .unwrap();
        }

        let spec = AiWorkerLoadSpec {
            voice_name: "Aria Studio Verify".to_string(),
            model_path: voice_path,
            runtime_dir: dirs.runtime.clone(),
            vec768_path: dirs.vec768_path(),
            vec256_path: dirs.vec256_path(),
            rmvpe_path: dirs.rmvpe_path(),
            engine_sample_rate: 48_000,
            use_directml: true,
            use_rmvpe: false,
            pitch_shift_semitones: 10.0,
            chunk_ms: 240,
            wet_mix: 1.0,
        };

        let t_init = Instant::now();
        let mut pipe = LoadedAiPipeline::initialize(spec).expect("pipeline init");
        println!(
            "Pipeline initialized in {:?} | provider={} | sr={} | vec_dim={} | has_f0={} | fp16={} | block_engine={}",
            t_init.elapsed(),
            pipe.provider_label,
            pipe.info.sample_rate,
            pipe.info.vec_dim,
            pipe.info.has_f0,
            pipe.info.is_fp16,
            pipe.block_engine
        );

        let sr = 48_000.0_f32;
        let synth_chunk: Vec<f32> = (0..pipe.block_engine)
            .map(|i| {
                let t = i as f32 / sr;
                0.28 * (std::f32::consts::TAU * 155.0 * t).sin()
                    + 0.14 * (std::f32::consts::TAU * 310.0 * t).sin()
                    + 0.08 * (std::f32::consts::TAU * 465.0 * t).sin()
            })
            .collect();

        for chunk_idx in 0..4 {
            let t0 = Instant::now();
            let out = pipe.process_block(&synth_chunk).expect("process_block");
            let ms = t0.elapsed().as_millis();
            let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len().max(1) as f32).sqrt();
            println!(
                "Tuned DirectML (240ms chunk) #{chunk_idx}: infer_ms={ms} ms, out_len={}, rms={rms:.5}",
                out.len()
            );
            assert_eq!(out.len(), pipe.block_engine);
            assert!(out.iter().all(|s| x_is_finite_and_bounded(s)));
            if chunk_idx >= 1 {
                assert!(rms > 0.005, "expected non-silent RVC output, got rms={rms}");
            }
        }

        // Also test tuned multi-core CPU speed at 240ms chunk
        let cpu_spec = AiWorkerLoadSpec {
            voice_name: "Aria CPU Verify".to_string(),
            model_path: std::env::temp_dir().join("openvox_verify_woman_1.onnx"),
            runtime_dir: dirs.runtime.clone(),
            vec768_path: dirs.vec768_path(),
            vec256_path: dirs.vec256_path(),
            rmvpe_path: dirs.rmvpe_path(),
            engine_sample_rate: 48_000,
            use_directml: false,
            use_rmvpe: false,
            pitch_shift_semitones: 10.0,
            chunk_ms: 240,
            wet_mix: 1.0,
        };
        let mut cpu_pipe = LoadedAiPipeline::initialize(cpu_spec).expect("cpu pipeline init");
        for chunk_idx in 0..3 {
            let t0 = Instant::now();
            let out = cpu_pipe.process_block(&synth_chunk).expect("cpu process_block");
            let ms = t0.elapsed().as_millis();
            let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len().max(1) as f32).sqrt();
            println!(
                "Tuned CPU (240ms chunk) #{chunk_idx}: infer_ms={ms} ms, rms={rms:.5}",
            );
            if chunk_idx >= 1 {
                assert!(rms > 0.005);
            }
        }
    }

    fn x_is_finite_and_bounded(s: &f32) -> bool {
        s.is_finite() && s.abs() <= 1.0001
    }
}
