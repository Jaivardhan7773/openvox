use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

pub const VBCABLE_PAGE_URL: &str = "https://vb-audio.com/Cable/";
pub const VBCABLE_FALLBACK_ZIP_URL: &str =
    "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip";

/// Match a Windows capture endpoint (`eCapture`) corresponding to the chosen virtual playback output.
/// e.g. playback `CABLE Input (VB-Audio Virtual Cable)` -> capture `CABLE Output (VB-Audio Virtual Cable)`.
pub fn find_matching_virtual_capture_id(
    capture_endpoints: &[(String, String)],
    virtual_output_name: &str,
) -> Option<String> {
    let out_lower = virtual_output_name.to_ascii_lowercase();
    if out_lower.contains("cable") || out_lower.contains("vb-audio") {
        if let Some((id, _)) = capture_endpoints.iter().find(|(_, name)| {
            let n = name.to_ascii_lowercase();
            n.contains("cable output") || n.contains("vb-audio")
        }) {
            return Some(id.clone());
        }
    }
    if out_lower.contains("voicemeeter") {
        if let Some((id, _)) = capture_endpoints.iter().find(|(_, name)| {
            name.to_ascii_lowercase().contains("voicemeeter")
        }) {
            return Some(id.clone());
        }
    }
    None
}

pub fn extract_vbcable_zip_url(html: &str) -> Option<String> {
    let mut best: Option<String> = None;
    let mut search_from = 0usize;
    while let Some(rel_idx) = html[search_from..].find("https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack") {
        let start = search_from + rel_idx;
        let rest = &html[start..];
        if let Some(end_rel) = rest.find(".zip") {
            let url = &rest[..end_rel + 4];
            if url.len() < 160 && !url.contains('"') && !url.contains('\'') {
                best = Some(url.to_string());
                break;
            }
        }
        search_from = start + 16;
    }
    best
}

pub fn resolve_vbcable_download_url() -> String {
    let agent = crate::ai_manager::build_http_agent();
    if let Ok(mut resp) = agent
        .get(VBCABLE_PAGE_URL)
        .header("User-Agent", "OpenVox/0.1 (Windows)")
        .call()
    {
        let mut body = String::new();
        if resp.body_mut().as_reader().read_to_string(&mut body).is_ok() {
            if let Some(found) = extract_vbcable_zip_url(&body) {
                return found;
            }
        }
    }
    VBCABLE_FALLBACK_ZIP_URL.to_string()
}

pub fn download_and_launch_vbcable_installer() -> Result<String, String> {
    let zip_url = resolve_vbcable_download_url();
    let work_dir = std::env::temp_dir().join("openvox_vbcable");
    fs::create_dir_all(&work_dir).map_err(|e| format!("Create temp dir failed: {e}"))?;

    let zip_path = work_dir.join("VBCABLE_Driver_Pack.zip");
    crate::ai_manager::download_url_to_path(&zip_url, &zip_path, |_, _, _| {})?;

    let file = File::open(&zip_path).map_err(|e| format!("Open downloaded zip failed: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid VB-Cable zip archive: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Zip error: {e}"))?;
        let Some(safe_rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = work_dir.join(safe_rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Create dir failed: {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {e}"))?;
            }
            let mut out = File::create(&out_path).map_err(|e| format!("Extract file failed: {e}"))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Copy extracted file failed: {e}"))?;
        }
    }
    let _ = fs::remove_file(&zip_path);

    let setup_exe = if cfg!(target_arch = "x86_64") {
        work_dir.join("VBCABLE_Setup_x64.exe")
    } else {
        work_dir.join("VBCABLE_Setup.exe")
    };

    if !setup_exe.is_file() {
        return Err(format!(
            "Installer executable not found in extracted package: {}",
            setup_exe.display()
        ));
    }

    launch_elevated_setup(&setup_exe, &work_dir)?;
    Ok("VB-Cable driver installer launched — click 'Install Driver', then Refresh Devices.".to_string())
}

#[cfg(target_os = "windows")]
mod win_com {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{Interface, GUID, HRESULT, PCWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eConsole, eMultimedia, ERole, IMMDevice, IMMDeviceEnumerator,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const CLSID_POLICY_CONFIG_CLIENT: GUID =
        GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    #[repr(C)]
    #[allow(non_snake_case)]
    struct IPolicyConfigVtbl {
        pub base__: windows::core::IUnknown_Vtbl,
        pub GetMixFormat: unsafe extern "system" fn(*mut c_void, PCWSTR, *mut *mut c_void) -> HRESULT,
        pub GetDeviceFormat:
            unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *mut *mut c_void) -> HRESULT,
        pub ResetDeviceFormat: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
        pub SetDeviceFormat:
            unsafe extern "system" fn(*mut c_void, PCWSTR, *const c_void, *const c_void) -> HRESULT,
        pub GetProcessingPeriod:
            unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *mut i64, *mut i64) -> HRESULT,
        pub SetProcessingPeriod: unsafe extern "system" fn(*mut c_void, PCWSTR, i64) -> HRESULT,
        pub GetShareMode: unsafe extern "system" fn(*mut c_void, PCWSTR, *mut c_void) -> HRESULT,
        pub SetShareMode: unsafe extern "system" fn(*mut c_void, PCWSTR, *const c_void) -> HRESULT,
        pub GetPropertyValue:
            unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *const c_void, *mut c_void) -> HRESULT,
        pub SetPropertyValue:
            unsafe extern "system" fn(*mut c_void, PCWSTR, i32, *const c_void, *const c_void) -> HRESULT,
        pub SetDefaultEndpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
        pub SetEndpointVisibility: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
    }

    #[repr(transparent)]
    #[derive(Clone, PartialEq, Eq)]
    struct IPolicyConfig(windows::core::IUnknown);

    unsafe impl Interface for IPolicyConfig {
        type Vtable = IPolicyConfigVtbl;
        const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    }

    struct ComGuard(bool);
    impl ComGuard {
        fn init() -> Self {
            unsafe {
                let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                Self(hr.is_ok())
            }
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn read_device_info(dev: &IMMDevice) -> Result<(String, String), String> {
        unsafe {
            let id_pwstr = dev
                .GetId()
                .map_err(|e| format!("IMMDevice::GetId failed: {e}"))?;
            let id = id_pwstr.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id_pwstr.0.cast()));

            let store = dev
                .OpenPropertyStore(STGM_READ)
                .map_err(|e| format!("OpenPropertyStore failed: {e}"))?;
            let mut prop: PROPVARIANT = store
                .GetValue(&PKEY_Device_FriendlyName)
                .map_err(|e| format!("GetValue(FriendlyName) failed: {e}"))?;
            let friendly = prop.to_string();
            let _ = PropVariantClear(&mut prop);

            Ok((id, friendly))
        }
    }

    pub fn list_active_capture_endpoints() -> Result<Vec<(String, String)>, String> {
        let _com = ComGuard::init();
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
            let coll = enumerator
                .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
                .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
            let count = coll
                .GetCount()
                .map_err(|e| format!("GetCount failed: {e}"))?;
            let mut out = Vec::with_capacity(count as usize);
            for idx in 0..count {
                if let Ok(dev) = coll.Item(idx) {
                    if let Ok(pair) = read_device_info(&dev) {
                        out.push(pair);
                    }
                }
            }
            Ok(out)
        }
    }

    pub fn get_default_capture_endpoint() -> Result<(String, String), String> {
        let _com = ComGuard::init();
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
            let dev = enumerator
                .GetDefaultAudioEndpoint(eCapture, eConsole)
                .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
            read_device_info(&dev)
        }
    }

    pub fn set_default_capture_endpoint(device_id: &str) -> Result<(), String> {
        if device_id.trim().is_empty() {
            return Err("Empty endpoint ID".to_string());
        }
        let _com = ComGuard::init();
        let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let policy: IPolicyConfig =
                CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                    .map_err(|e| format!("IPolicyConfig failed: {e}"))?;
            let pcwstr = PCWSTR(wide.as_ptr());
            let vtbl = Interface::vtable(&policy);
            let raw = Interface::as_raw(&policy);
            (vtbl.SetDefaultEndpoint)(raw, pcwstr, eConsole)
                .ok()
                .map_err(|e| format!("SetDefaultEndpoint(Console) failed: {e}"))?;
            (vtbl.SetDefaultEndpoint)(raw, pcwstr, eMultimedia)
                .ok()
                .map_err(|e| format!("SetDefaultEndpoint(Multimedia) failed: {e}"))?;
            (vtbl.SetDefaultEndpoint)(raw, pcwstr, eCommunications)
                .ok()
                .map_err(|e| format!("SetDefaultEndpoint(Communications) failed: {e}"))?;
            Ok(())
        }
    }

    pub fn launch_elevated_setup(exe_path: &Path, work_dir: &Path) -> Result<(), String> {
        let op: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = exe_path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let dir: Vec<u16> = work_dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let res = ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR(dir.as_ptr()),
                SW_SHOWNORMAL,
            );
            if (res.0 as isize) <= 32 {
                return Err(format!(
                    "Windows declined/cancelled launching installer (code {})",
                    res.0 as isize
                ));
            }
        }
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod win_com {
    use super::*;
    pub fn list_active_capture_endpoints() -> Result<Vec<(String, String)>, String> {
        Ok(Vec::new())
    }
    pub fn get_default_capture_endpoint() -> Result<(String, String), String> {
        Err("Only supported on Windows".to_string())
    }
    pub fn set_default_capture_endpoint(_device_id: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn launch_elevated_setup(_exe_path: &Path, _work_dir: &Path) -> Result<(), String> {
        Err("Only supported on Windows".to_string())
    }
}

pub use win_com::{
    get_default_capture_endpoint, launch_elevated_setup, list_active_capture_endpoints,
    set_default_capture_endpoint,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vbcable_zip_url_from_html() {
        let html = r#"<a href="https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip">Download</a>"#;
        assert_eq!(
            extract_vbcable_zip_url(html).as_deref(),
            Some("https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip")
        );
    }

    #[test]
    fn matches_virtual_capture_endpoint_cleanly() {
        let endpoints = vec![
            (
                "{id-realtek}".to_string(),
                "Microphone Array (Realtek(R) Audio)".to_string(),
            ),
            (
                "{id-vbcable}".to_string(),
                "CABLE Output (VB-Audio Virtual Cable)".to_string(),
            ),
        ];
        assert_eq!(
            find_matching_virtual_capture_id(
                &endpoints,
                "CABLE Input (VB-Audio Virtual Cable)"
            )
            .as_deref(),
            Some("{id-vbcable}")
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_com_policy_config_roundtrips_current_default() {
        if let Ok((id, friendly)) = get_default_capture_endpoint() {
            assert!(!id.is_empty());
            assert!(!friendly.is_empty());
            set_default_capture_endpoint(&id).expect("SetDefaultEndpoint to self should succeed");
        }
    }
}
