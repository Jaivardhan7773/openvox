use crate::audio::ai_vc::{
    ensure_ort_env, infer_rvc_sample_rate, inspect_onnx_session, AiInspectResult,
};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use ureq::config::Config;
use ureq::tls::{TlsConfig, TlsProvider};
use uuid::Uuid;

pub const ORT_DIRECTML_NUPKG_URL: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime.directml/1.24.4/microsoft.ml.onnxruntime.directml.1.24.4.nupkg";
pub const MICROSOFT_AI_DIRECTML_NUPKG_URL: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.ai.directml/1.15.4/microsoft.ai.directml.1.15.4.nupkg";
pub const VEC_768_URL: &str =
    "https://huggingface.co/NaruseMioShirakana/MoeSS-SUBModel/resolve/main/vec-768-layer-12.onnx";
pub const VEC_256_URL: &str =
    "https://huggingface.co/NaruseMioShirakana/MoeSS-SUBModel/resolve/main/vec-256-layer-9.onnx";
pub const RMVPE_URL: &str =
    "https://huggingface.co/lj1995/VoiceConversionWebUI/resolve/main/rmvpe.onnx";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiVoiceModelMeta {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub file_path: String,
    pub accent: String,
    pub sample_rate: u32,
    pub vec_dim: usize,
    pub has_f0: bool,
    pub is_fp16: bool,
    pub default_pitch_shift: f32,
    pub license: String,
    pub source_id: Option<String>,
    pub file_size_bytes: u64,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterAiVoiceOption {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub accent: String,
    pub file_name: String,
    pub url: String,
    pub approx_mb: u32,
    pub vec_dim: usize,
    pub has_f0: bool,
    pub default_pitch_shift: f32,
    pub license: String,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRuntimeStatus {
    pub runtime_ready: bool,
    pub directml_dll_present: bool,
    pub vec768_ready: bool,
    pub vec256_ready: bool,
    pub rmvpe_ready: bool,
    pub ai_dir: String,
    pub download_active: bool,
    pub starter_voices: Vec<StarterAiVoiceOption>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiDownloadProgress {
    pub id: String,
    pub label: String,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub progress: f32,
    pub done: bool,
    pub error: Option<String>,
}

static DOWNLOAD_LOCK: AtomicBool = AtomicBool::new(false);

pub struct DownloadGuard;
impl DownloadGuard {
    pub fn try_acquire() -> Result<Self, String> {
        if DOWNLOAD_LOCK
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("Another AI download is already in progress.".to_string());
        }
        Ok(Self)
    }
}
impl Drop for DownloadGuard {
    fn drop(&mut self) {
        DOWNLOAD_LOCK.store(false, Ordering::SeqCst);
    }
}

pub fn is_download_active() -> bool {
    DOWNLOAD_LOCK.load(Ordering::Relaxed)
}

#[derive(Debug, Clone)]
pub struct AiDirectories {
    pub root: PathBuf,
    pub runtime: PathBuf,
    pub base: PathBuf,
    pub voices: PathBuf,
}

impl AiDirectories {
    pub fn from_config_dir(app_data_dir: &Path) -> Self {
        let root = app_data_dir.join("ai");
        Self {
            runtime: root.join("runtime"),
            base: root.join("base"),
            voices: root.join("voices"),
            root,
        }
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        fs::create_dir_all(&self.runtime).map_err(|e| format!("create ai/runtime failed: {e}"))?;
        fs::create_dir_all(&self.base).map_err(|e| format!("create ai/base failed: {e}"))?;
        fs::create_dir_all(&self.voices).map_err(|e| format!("create ai/voices failed: {e}"))?;
        Ok(())
    }

    pub fn ort_dll(&self) -> PathBuf {
        self.runtime.join("onnxruntime.dll")
    }

    pub fn directml_dll(&self) -> PathBuf {
        self.runtime.join("DirectML.dll")
    }

    pub fn vec768_path(&self) -> PathBuf {
        self.base.join("vec-768-layer-12.onnx")
    }

    pub fn vec256_path(&self) -> PathBuf {
        self.base.join("vec-256-layer-9.onnx")
    }

    pub fn rmvpe_path(&self) -> PathBuf {
        self.base.join("rmvpe.onnx")
    }
}

pub fn builtin_starter_voices() -> Vec<StarterAiVoiceOption> {
    vec![
        StarterAiVoiceOption {
            id: "starter-woman-1".to_string(),
            name: "Aria Studio (Warm Alto)".to_string(),
            category: "Female".to_string(),
            description: "Clean expressive studio female voice for streaming & voice chat (+12 st recommended for deep voices).".to_string(),
            accent: "#c8f53d".to_string(),
            file_name: "woman_1.onnx".to_string(),
            url: "https://huggingface.co/ozada/onnx_rvc/resolve/main/woman_1.onnx".to_string(),
            approx_mb: 110,
            vec_dim: 768,
            has_f0: true,
            default_pitch_shift: 10.0,
            license: "MIT (ozada/onnx_rvc)".to_string(),
            installed: false,
        },
        StarterAiVoiceOption {
            id: "starter-woman-2".to_string(),
            name: "Lyra Bright (Soprano)".to_string(),
            category: "Female".to_string(),
            description: "Crisp lighter-timbre neural voice suited for gaming & anime/character comms.".to_string(),
            accent: "#38bdf8".to_string(),
            file_name: "woman_2.onnx".to_string(),
            url: "https://huggingface.co/ozada/onnx_rvc/resolve/main/woman_2.onnx".to_string(),
            approx_mb: 110,
            vec_dim: 768,
            has_f0: true,
            default_pitch_shift: 12.0,
            license: "MIT (ozada/onnx_rvc)".to_string(),
            installed: false,
        },
        StarterAiVoiceOption {
            id: "starter-woman-3".to_string(),
            name: "Nova Velvet (Mezzo)".to_string(),
            category: "Female".to_string(),
            description: "Balanced studio narrator-style female persona with natural articulation.".to_string(),
            accent: "#f472b6".to_string(),
            file_name: "woman_3.onnx".to_string(),
            url: "https://huggingface.co/ozada/onnx_rvc/resolve/main/woman_3.onnx".to_string(),
            approx_mb: 110,
            vec_dim: 768,
            has_f0: true,
            default_pitch_shift: 8.0,
            license: "MIT (ozada/onnx_rvc)".to_string(),
            installed: false,
        },
        StarterAiVoiceOption {
            id: "starter-rvc-full".to_string(),
            name: "Kael Character (Anime/RP)".to_string(),
            category: "Character".to_string(),
            description: "Full RVC v2 character checkpoint ready for roleplay, podcasts & live voiceovers.".to_string(),
            accent: "#a78bfa".to_string(),
            file_name: "rvc_full.onnx".to_string(),
            url: "https://huggingface.co/Cycl0/voice-changer-models/resolve/main/rvc_full.onnx".to_string(),
            approx_mb: 111,
            vec_dim: 768,
            has_f0: true,
            default_pitch_shift: 0.0,
            license: "MIT (Cycl0/voice-changer-models)".to_string(),
            installed: false,
        },
    ]
}

pub fn collect_ai_status(dirs: &AiDirectories, installed_voices: &[AiVoiceModelMeta]) -> AiRuntimeStatus {
    let ort_ok = file_non_empty(&dirs.ort_dll());
    let dml_ok = file_non_empty(&dirs.directml_dll());
    let vec768_ok = file_non_empty(&dirs.vec768_path());
    let vec256_ok = file_non_empty(&dirs.vec256_path());
    let rmvpe_ok = file_non_empty(&dirs.rmvpe_path());

    let starters = builtin_starter_voices()
        .into_iter()
        .map(|mut opt| {
            let expected_path = dirs.voices.join(&opt.file_name);
            let exists_on_disk = file_non_empty(&expected_path);
            let exists_in_meta = installed_voices
                .iter()
                .any(|v| v.source_id.as_deref() == Some(opt.id.as_str()) && Path::new(&v.file_path).is_file());
            opt.installed = exists_on_disk || exists_in_meta;
            opt
        })
        .collect();

    AiRuntimeStatus {
        runtime_ready: ort_ok,
        directml_dll_present: dml_ok,
        vec768_ready: vec768_ok,
        vec256_ready: vec256_ok,
        rmvpe_ready: rmvpe_ok,
        ai_dir: dirs.root.to_string_lossy().to_string(),
        download_active: is_download_active(),
        starter_voices: starters,
    }
}

pub fn file_non_empty(path: &Path) -> bool {
    fs::metadata(path).map(|m| m.is_file() && m.len() > 1024).unwrap_or(false)
}

pub fn build_http_agent() -> ureq::Agent {
    let config = Config::builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .build(),
        )
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .build();
    config.new_agent()
}

fn emit_progress(
    app: &AppHandle,
    id: &str,
    label: &str,
    stage: &str,
    downloaded: u64,
    total: Option<u64>,
    done: bool,
    error: Option<String>,
) {
    let progress = match total {
        Some(t) if t > 0 => (downloaded as f32 / t as f32).clamp(0.0, 1.0),
        _ => {
            if done {
                1.0
            } else {
                0.0
            }
        }
    };
    let _ = app.emit(
        "openvox-ai-download",
        AiDownloadProgress {
            id: id.to_string(),
            label: label.to_string(),
            stage: stage.to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total,
            progress,
            done,
            error,
        },
    );
}

pub fn download_url_to_path<F>(
    url: &str,
    dest_path: &Path,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(&str, u64, Option<u64>),
{
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
    }

    let part_path = dest_path.with_extension("onnx.part");
    if part_path.exists() {
        let _ = fs::remove_file(&part_path);
    }

    on_progress("Connecting...", 0, None);

    let agent = build_http_agent();
    let mut response = agent
        .get(url)
        .header("User-Agent", "OpenVox/0.1 (Windows; Open-Source Voice Changer)")
        .call()
        .map_err(|e| format!("Download request failed: {e}"))?;

    let total_bytes = response.body().content_length();
    let mut reader = response.body_mut().as_reader();
    let mut out = File::create(&part_path).map_err(|e| format!("Create temp file failed: {e}"))?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!("Network stream interrupted: {e}")
        })?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            format!("Disk write failed: {e}")
        })?;
        downloaded += n as u64;

        if last_emit.elapsed() >= Duration::from_millis(140) {
            on_progress("Downloading...", downloaded, total_bytes);
            last_emit = Instant::now();
        }
    }

    out.flush().map_err(|e| format!("Disk flush failed: {e}"))?;
    drop(out);

    if downloaded < 1024 {
        let _ = fs::remove_file(&part_path);
        return Err("Downloaded file was unexpectedly empty or invalid.".to_string());
    }

    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    fs::rename(&part_path, dest_path).map_err(|e| format!("Finalize file failed: {e}"))?;
    on_progress("Installed", downloaded, Some(downloaded));
    Ok(downloaded)
}

pub fn download_file_streaming(
    app: &AppHandle,
    id: &str,
    label: &str,
    url: &str,
    dest_path: &Path,
) -> Result<u64, String> {
    let res = download_url_to_path(url, dest_path, |stage, dl, total| {
        let done = stage == "Installed";
        emit_progress(app, id, label, stage, dl, total, done, None);
    });
    if let Err(ref msg) = res {
        emit_progress(app, id, label, "Failed", 0, None, true, Some(msg.clone()));
    }
    res
}

pub fn ensure_ort_and_directml_dlls<F>(dirs: &AiDirectories, mut on_status: F) -> Result<(), String>
where
    F: FnMut(&str, &str, u64, Option<u64>, bool),
{
    dirs.ensure_dirs()?;

    if !file_non_empty(&dirs.ort_dll()) {
        let nupkg_path = dirs.runtime.join("onnxruntime-directml.nupkg");
        download_url_to_path(ORT_DIRECTML_NUPKG_URL, &nupkg_path, |stage, dl, total| {
            on_status("ONNX Runtime 1.24.4 (win-x64)", stage, dl, total, false);
        })?;
        on_status("Extracting ONNX Runtime DLLs...", "Extracting...", 100, Some(100), false);
        let extract_res = extract_from_nupkg(
            &nupkg_path,
            &dirs.runtime,
            &[
                ("runtimes/win-x64/native/onnxruntime.dll", "onnxruntime.dll"),
                (
                    "runtimes/win-x64/native/onnxruntime_providers_shared.dll",
                    "onnxruntime_providers_shared.dll",
                ),
            ],
            "onnxruntime.dll",
        );
        let _ = fs::remove_file(&nupkg_path);
        extract_res?;
    }

    if !file_non_empty(&dirs.directml_dll()) {
        let dml_nupkg = dirs.runtime.join("microsoft-ai-directml.nupkg");
        download_url_to_path(MICROSOFT_AI_DIRECTML_NUPKG_URL, &dml_nupkg, |stage, dl, total| {
            on_status("Microsoft DirectML 1.15.4 GPU Engine", stage, dl, total, false);
        })?;
        on_status("Extracting DirectML.dll...", "Extracting...", 100, Some(100), false);
        let extract_res = extract_from_nupkg(
            &dml_nupkg,
            &dirs.runtime,
            &[("bin/x64-win/directml.dll", "DirectML.dll")],
            "DirectML.dll",
        );
        let _ = fs::remove_file(&dml_nupkg);
        extract_res?;
    }

    on_status("ONNX Runtime + DirectML Ready", "Installed", 100, Some(100), true);
    Ok(())
}

pub fn install_runtime_and_base(app: &AppHandle, dirs: &AiDirectories) -> Result<(), String> {
    let _guard = DownloadGuard::try_acquire()?;
    dirs.ensure_dirs()?;

    // 1. Download & extract ONNX Runtime + DirectML DLLs if missing
    ensure_ort_and_directml_dlls(dirs, |label, stage, dl, total, done| {
        emit_progress(app, "runtime-directml", label, stage, dl, total, done, None);
    })?;

    // 2. Download ContentVec v2 (768-dim) feature extractor if missing
    if !file_non_empty(&dirs.vec768_path()) {
        download_file_streaming(
            app,
            "base-vec768",
            "ContentVec v2 Feature Model (vec-768)",
            VEC_768_URL,
            &dirs.vec768_path(),
        )?;
    }

    Ok(())
}

pub fn download_base_model(app: &AppHandle, dirs: &AiDirectories, kind: &str) -> Result<(), String> {
    let _guard = DownloadGuard::try_acquire()?;
    dirs.ensure_dirs()?;

    match kind {
        "vec768" => {
            download_file_streaming(
                app,
                "base-vec768",
                "ContentVec v2 Feature Model (vec-768)",
                VEC_768_URL,
                &dirs.vec768_path(),
            )?;
        }
        "vec256" => {
            download_file_streaming(
                app,
                "base-vec256",
                "ContentVec v1 Feature Model (vec-256)",
                VEC_256_URL,
                &dirs.vec256_path(),
            )?;
        }
        "rmvpe" => {
            download_file_streaming(
                app,
                "base-rmvpe",
                "RMVPE Neural Pitch Tracker",
                RMVPE_URL,
                &dirs.rmvpe_path(),
            )?;
        }
        _ => return Err(format!("Unknown AI base model key: {kind}")),
    }

    Ok(())
}

fn extract_from_nupkg(
    nupkg_path: &Path,
    dest_dir: &Path,
    targets: &[(&str, &str)],
    required_out_name: &str,
) -> Result<(), String> {
    let file = File::open(nupkg_path).map_err(|e| format!("Open nupkg failed: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid nupkg archive: {e}"))?;
    let mut found_required = false;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Zip entry error: {e}"))?;
        let lower = entry.name().replace('\\', "/").to_ascii_lowercase();

        for (suffix, out_name) in targets {
            if lower.ends_with(suffix) {
                let out_path = dest_dir.join(out_name);
                let tmp_path = dest_dir.join(format!("{out_name}.part"));
                let mut out = File::create(&tmp_path).map_err(|e| format!("Create DLL failed: {e}"))?;
                std::io::copy(&mut entry, &mut out).map_err(|e| format!("Extract DLL failed: {e}"))?;
                out.flush().map_err(|e| format!("Flush DLL failed: {e}"))?;
                drop(out);
                if out_path.exists() {
                    let _ = fs::remove_file(&out_path);
                }
                fs::rename(&tmp_path, &out_path).map_err(|e| format!("Rename DLL failed: {e}"))?;
                if *out_name == required_out_name {
                    found_required = true;
                }
            }
        }
    }

    if !found_required {
        return Err(format!(
            "Package did not contain expected binary '{required_out_name}'"
        ));
    }

    Ok(())
}

pub fn build_voice_meta(
    dirs: &AiDirectories,
    onnx_path: &Path,
    custom_name: Option<String>,
    category: Option<String>,
    description: Option<String>,
    accent: Option<String>,
    default_pitch_shift: f32,
    license: Option<String>,
    source_id: Option<String>,
) -> Result<AiVoiceModelMeta, String> {
    if !onnx_path.is_file() {
        return Err(format!("ONNX file not found: {}", onnx_path.display()));
    }
    let file_size_bytes = fs::metadata(onnx_path).map(|m| m.len()).unwrap_or(0);

    let inspected: AiInspectResult = if file_non_empty(&dirs.ort_dll()) {
        let env = ensure_ort_env(&dirs.runtime)?;
        let (info, mut session) = inspect_onnx_session(&env, onnx_path)?;
        let detected_sr = infer_rvc_sample_rate(&mut session, &info).unwrap_or(info.sample_rate);
        AiInspectResult {
            sample_rate: detected_sr,
            ..info
        }
    } else {
        AiInspectResult {
            sample_rate: 40_000,
            vec_dim: 768,
            has_f0: true,
            is_fp16: false,
        }
    };

    let stem = onnx_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom Voice")
        .to_string();

    Ok(AiVoiceModelMeta {
        id: source_id
            .clone()
            .unwrap_or_else(|| format!("ai-{}", Uuid::new_v4())),
        name: custom_name.unwrap_or(stem),
        category: category.unwrap_or_else(|| "Custom AI".to_string()),
        description: description.unwrap_or_else(|| {
            format!(
                "RVC v{} ONNX · {}kHz · {}{}",
                if inspected.vec_dim == 768 { "2" } else { "1" },
                inspected.sample_rate / 1000,
                if inspected.is_fp16 { "FP16" } else { "FP32" },
                if inspected.has_f0 { " · F0" } else { " · No-F0" }
            )
        }),
        file_path: onnx_path.to_string_lossy().to_string(),
        accent: accent.unwrap_or_else(|| "#c8f53d".to_string()),
        sample_rate: inspected.sample_rate,
        vec_dim: inspected.vec_dim,
        has_f0: inspected.has_f0,
        is_fp16: inspected.is_fp16,
        default_pitch_shift,
        license: license.unwrap_or_else(|| "User Imported".to_string()),
        source_id,
        file_size_bytes,
        exists: true,
    })
}

pub fn download_starter_voice(
    app: &AppHandle,
    dirs: &AiDirectories,
    starter_id: &str,
) -> Result<AiVoiceModelMeta, String> {
    let starter = builtin_starter_voices()
        .into_iter()
        .find(|s| s.id == starter_id)
        .ok_or_else(|| format!("Unknown starter voice '{starter_id}'"))?;

    let _guard = DownloadGuard::try_acquire()?;
    dirs.ensure_dirs()?;

    let dest_path = dirs.voices.join(&starter.file_name);
    if !file_non_empty(&dest_path) {
        download_file_streaming(
            app,
            &starter.id,
            &starter.name,
            &starter.url,
            &dest_path,
        )?;
    }

    build_voice_meta(
        dirs,
        &dest_path,
        Some(starter.name),
        Some(starter.category),
        Some(starter.description),
        Some(starter.accent),
        starter.default_pitch_shift,
        Some(starter.license),
        Some(starter.id),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_catalog_uses_mit_generic_voices_only() {
        let starters = builtin_starter_voices();
        assert!(starters.len() >= 3);
        for voice in starters {
            assert!(voice.license.contains("MIT"));
            assert!(voice.url.starts_with("https://huggingface.co/"));
        }
    }

    #[test]
    fn ai_directories_layout_is_clean() {
        let base = PathBuf::from("C:\\temp\\openvox_test");
        let dirs = AiDirectories::from_config_dir(&base);
        assert!(dirs.ort_dll().ends_with("onnxruntime.dll"));
        assert!(dirs.directml_dll().ends_with("DirectML.dll"));
        assert!(dirs.vec768_path().ends_with("vec-768-layer-12.onnx"));
    }
}
