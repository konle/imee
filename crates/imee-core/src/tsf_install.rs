//! Registration of Imee's out-of-process TSF text service.
//!
//! There are two deliberately separate scopes:
//! * current-user COM metadata (HKCU), useful for development and local probes;
//! * machine TSF registration (elevated): COM server + official
//!   `ITfInputProcessorProfileMgr::RegisterProfile`, `ITfCategoryMgr` categories
//!   and `InstallLayoutOrTip` for the signed-in user's keyboard list.
//!
//! The machine path mirrors the sequence used by Rime Weasel's own TSF server,
//! but uses only the stable public Windows APIs. It never touches other TIPs.

use crate::config::clean_path;
use crate::error::{ImeeError, Result};
use crate::{TSF_CLSID, TSF_LANGID, TSF_PROFILE_GUID};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW,
    RegGetValueW, RegSetValueExW,
};

const INSTALL_DIR_KEY: &str = "Software\\Imee";
const INSTALL_DIR_WOW_KEY: &str = "Software\\WOW6432Node\\Imee";
const INSTALL_DIR_VALUE: &str = "InstallDir";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn hive_label(root: HKEY) -> &'static str {
    if root == HKEY_LOCAL_MACHINE {
        "HKLM"
    } else {
        "HKCU"
    }
}

fn reg_create(root: HKEY, subkey: &str) -> Result<HKEY> {
    let w = wide(subkey);
    let mut key: HKEY = std::ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            root,
            w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        let hint = if status == 5 {
            "；需要管理员权限"
        } else {
            ""
        };
        return Err(ImeeError::Other(format!(
            "无法写入注册表项 {}\\{subkey}（错误 {status}{hint}）",
            hive_label(root)
        )));
    }
    Ok(key)
}

fn reg_set_sz(root: HKEY, subkey: &str, name: &str, value: &str) -> Result<()> {
    let key = reg_create(root, subkey)?;
    let name_w = wide(name);
    let value_w = wide(value);
    let bytes = (value_w.len() * 2) as u32;
    let status = unsafe {
        RegSetValueExW(
            key,
            name_w.as_ptr(),
            0,
            REG_SZ,
            value_w.as_ptr() as *const u8,
            bytes,
        )
    };
    unsafe { RegCloseKey(key) };
    if status != ERROR_SUCCESS {
        return Err(ImeeError::Other(format!(
            "写入注册表值 {}\\{subkey}\\{name} 失败（错误 {status}）",
            hive_label(root)
        )));
    }
    Ok(())
}

fn reg_set_dword(root: HKEY, subkey: &str, name: &str, value: u32) -> Result<()> {
    let key = reg_create(root, subkey)?;
    let name_w = wide(name);
    let data = value.to_le_bytes();
    let status = unsafe {
        RegSetValueExW(
            key,
            name_w.as_ptr(),
            0,
            REG_DWORD,
            data.as_ptr(),
            data.len() as u32,
        )
    };
    unsafe { RegCloseKey(key) };
    if status != ERROR_SUCCESS {
        return Err(ImeeError::Other(format!(
            "写入注册表值 {}\\{subkey}\\{name} 失败（错误 {status}）",
            hive_label(root)
        )));
    }
    Ok(())
}

fn reg_get_sz(root: HKEY, subkey: &str, name: &str) -> Option<String> {
    let subkey_w = wide(subkey);
    let name_w = wide(name);
    let mut bytes = 0u32;
    let status = unsafe {
        RegGetValueW(
            root,
            subkey_w.as_ptr(),
            name_w.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS || bytes < 2 {
        return None;
    }
    let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            subkey_w.as_ptr(),
            name_w.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    buffer.truncate((bytes as usize / 2).min(buffer.len()));
    while buffer.last() == Some(&0) {
        buffer.pop();
    }
    String::from_utf16(&buffer).ok()
}

fn record_install_dir(root: HKEY, dir: &Path) -> Result<()> {
    let value = clean_path(dir.to_path_buf()).to_string_lossy().into_owned();
    reg_set_sz(root, INSTALL_DIR_KEY, INSTALL_DIR_VALUE, &value)?;
    // 32-bit TSF hosts read the redirected WOW6432Node view. Recording the
    // same trusted installation directory there lets imee_tsf_*_x86.dll find
    // the desktop engine and external UI host beside the installed product.
    reg_set_sz(root, INSTALL_DIR_WOW_KEY, INSTALL_DIR_VALUE, &value)
}

/// Installation directory recorded by the elevated registrar. TSF copies live
/// in System32/SysWOW64, so their own module directory cannot locate
/// imee-engine.exe or imee-ui-host.exe. Only the machine hive is trusted.
pub fn install_dir() -> Option<PathBuf> {
    for key in [INSTALL_DIR_KEY, INSTALL_DIR_WOW_KEY] {
        if let Some(value) = reg_get_sz(HKEY_LOCAL_MACHINE, key, INSTALL_DIR_VALUE) {
            let path = PathBuf::from(value);
            if path.is_dir() {
                return Some(path);
            }
        }
    }
    None
}

fn reg_delete_tree(root: HKEY, subkey: &str) -> Result<()> {
    let w = wide(subkey);
    let status = unsafe { RegDeleteTreeW(root, w.as_ptr()) };
    if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
        let hint = if status == 5 {
            "；需要管理员权限"
        } else {
            ""
        };
        return Err(ImeeError::Other(format!(
            "清理注册表项 {}\\{subkey} 失败（错误 {status}{hint}）",
            hive_label(root)
        )));
    }
    Ok(())
}

fn reg_delete_key(root: HKEY, subkey: &str) {
    let w = wide(subkey);
    unsafe { RegDeleteKeyW(root, w.as_ptr()) };
}

fn clsid_key() -> String {
    format!("Software\\Classes\\CLSID\\{TSF_CLSID}")
}

fn tip_key() -> String {
    format!("Software\\Microsoft\\CTF\\TIP\\{TSF_CLSID}")
}

fn prepare_dll(dll: &Path) -> Result<(PathBuf, String)> {
    let dll = clean_path(
        std::fs::canonicalize(dll)
            .map_err(|e| ImeeError::Other(format!("找不到 TSF 组件 {}：{e}", dll.display())))?,
    );
    if !dll.is_file() {
        return Err(ImeeError::Other(format!(
            "TSF 组件不存在：{}",
            dll.display()
        )));
    }
    let dll_s = dll.to_string_lossy().into_owned();
    Ok((dll, dll_s))
}

fn write_com_registration(root: HKEY, dll: &str) -> Result<()> {
    write_com_registration_at(root, &clsid_key(), dll)
}

fn write_com_registration_at(root: HKEY, cls: &str, dll: &str) -> Result<()> {
    reg_set_sz(root, &cls, "", "Imee Text Service")?;
    reg_set_sz(root, &format!("{cls}\\InprocServer32"), "", dll)?;
    reg_set_sz(
        root,
        &format!("{cls}\\InprocServer32"),
        "ThreadingModel",
        "Apartment",
    )?;
    Ok(())
}

/// Native TSF binaries are deployed beside Windows' own input services.
/// Windows Search loads TIP servers from System32 rather than an arbitrary
/// install folder, and 32-bit hosts (for example WPS Office x86) require the
/// SysWOW64 build.
///
/// The deployed filename includes a content digest in addition to the package
/// version. Rebuilding the same version (or installing a patched 0.15.0 over a
/// running 0.15.0) must never overwrite `System32\imee_tsf_<version>.dll`
/// while Explorer, QQ or SearchHost still has that image mapped: Windows
/// returns `ERROR_SHARING_VIOLATION` (os error 32) and aborts activation.
/// A content-addressed copy lets old hosts keep their mapped image while new
/// instances resolve the fresh DLL.
fn tsf_version_tag() -> String {
    env!("CARGO_PKG_VERSION").replace('.', "_")
}

fn staged_x86_tsf_name() -> String {
    format!("imee_tsf_{}_x86.dll", tsf_version_tag())
}

fn tsf_content_tag(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn deployed_tsf_filename(bytes: &[u8], x86: bool) -> String {
    let version = tsf_version_tag();
    let digest = tsf_content_tag(bytes);
    if x86 {
        format!("imee_tsf_{version}_{digest}_x86.dll")
    } else {
        format!("imee_tsf_{version}_{digest}.dll")
    }
}

fn deploy_system_binary(source: &Path, directory: &str, x86: bool) -> Result<PathBuf> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from(r"C:\Windows"));
    let input = std::fs::read(source)
        .map_err(|e| ImeeError::Other(format!("无法读取 TSF 组件 {}：{e}", source.display())))?;
    let name = deployed_tsf_filename(&input, x86);
    let dest = PathBuf::from(&root).join(directory).join(&name);
    if std::fs::read(&dest).ok().as_deref() == Some(input.as_slice()) {
        return Ok(dest);
    }
    let tmp = PathBuf::from(&root)
        .join(directory)
        .join(format!(".{name}.imee-{}.tmp", std::process::id()));
    std::fs::write(&tmp, &input).map_err(|e| {
        ImeeError::Other(format!(
            "无法写入 TSF 组件临时文件 {}（需要管理员权限）：{e}",
            tmp.display()
        ))
    })?;
    let mut last_error = None;
    for attempt in 0..5 {
        match std::fs::rename(&tmp, &dest) {
            Ok(()) => return Ok(clean_path(dest)),
            Err(e) => {
                last_error = Some(e);
                if attempt < 4 {
                    std::thread::sleep(std::time::Duration::from_millis(120));
                }
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(ImeeError::Other(format!(
        "无法部署版本化 TSF 组件到 {}（需要管理员权限）：{}",
        dest.display(),
        last_error
            .map(|e| e.to_string())
            .unwrap_or_else(|| "未知错误".into())
    )))
}

fn cleanup_deployed_tsf(root: &std::ffi::OsStr, directory: &str, x86: bool) {
    let dir = PathBuf::from(root).join(directory);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let matches = name.starts_with("imee_tsf_")
            && if x86 {
                name.ends_with("_x86.dll")
            } else {
                name.ends_with(".dll") && !name.ends_with("_x86.dll")
            };
        if matches {
            // Loaded images keep their file until the host exits; a failed
            // delete is expected and harmless because new versions use a
            // content-addressed name.
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Write the COM in-proc server registration for the current user (HKCU).
/// This alone does not publish a keyboard profile; use [`register_system`]
/// from an elevated installer to register the input method with Windows.
pub fn register_tsf(dll: &Path) -> Result<()> {
    let (_, dll_s) = prepare_dll(dll)?;
    write_com_registration(HKEY_CURRENT_USER, &dll_s)?;
    // Optional HKCU profile hints. They are not a substitute for the official
    // elevated registration, but make in-process/local-thread development
    // hosts discover the COM class without writing machine state.
    let profile = format!(
        "{}\\LanguageProfile\\0x{TSF_LANGID:08x}\\{TSF_PROFILE_GUID}",
        tip_key()
    );
    reg_set_sz(
        HKEY_CURRENT_USER,
        &profile,
        "Description",
        crate::IME_NAME,
    )?;
    reg_set_sz(HKEY_CURRENT_USER, &profile, "IconFile", &dll_s)?;
    reg_set_dword(HKEY_CURRENT_USER, &profile, "IconIndex", 0)?;
    reg_set_dword(HKEY_CURRENT_USER, &profile, "Enable", 1)?;
    for category in DEV_PROFILE_CATEGORIES {
        reg_set_sz(
            HKEY_CURRENT_USER,
            &format!("{}\\Category\\Category\\{category}\\{TSF_CLSID}", tip_key()),
            "",
            "",
        )?;
        reg_set_sz(
            HKEY_CURRENT_USER,
            &format!("{}\\Category\\Item\\{TSF_CLSID}\\{category}", tip_key()),
            "",
            "",
        )?;
    }
    if let Some(dir) = Path::new(&dll_s).parent() {
        let _ = record_install_dir(HKEY_CURRENT_USER, dir);
    }
    Ok(())
}

const DEV_PROFILE_CATEGORIES: [&str; 5] = [
    "{34745C63-B2F0-4784-8B67-5E12C8701A31}",
    "{49D2F9CF-1F5E-11D7-A6D3-00065B84435C}",
    "{CCF05DD7-4A87-11D7-A6E2-00065B84435C}",
    "{13A016DF-560B-46CD-947A-4C3AF1E0E35D}",
    "{25504FB4-7BAB-4BC1-9C69-CF81890F0EF5}",
];

/// Remove only Imee's HKCU COM and legacy profile entries.
pub fn unregister() -> Result<()> {
    reg_delete_tree(HKEY_CURRENT_USER, &tip_key())?;
    reg_delete_tree(HKEY_CURRENT_USER, &clsid_key())?;
    reg_delete_key(
        HKEY_CURRENT_USER,
        "Software\\Microsoft\\CTF\\TIP\\{8E4B1F3A-2D76-4C9B-A7E1-5F0C3D8B6A21}\\LanguageProfile",
    );
    let _ = reg_delete_tree(HKEY_CURRENT_USER, INSTALL_DIR_KEY);
    let _ = reg_delete_tree(HKEY_CURRENT_USER, INSTALL_DIR_WOW_KEY);
    Ok(())
}

/// True when Imee's COM server registration exists in the current user's hive.
pub fn is_registered() -> bool {
    registry_key_exists(
        HKEY_CURRENT_USER,
        &format!("{}\\InprocServer32", clsid_key()),
    )
}

/// True when Imee's COM server is registered in the machine hive.
pub fn is_registered_machine() -> bool {
    registry_key_exists(
        HKEY_LOCAL_MACHINE,
        &format!("{}\\InprocServer32", clsid_key()),
    )
}

fn registry_key_exists(root: HKEY, key: &str) -> bool {
    let w = wide(key);
    let mut handle: HKEY = std::ptr::null_mut();
    let status = unsafe {
        windows_sys::Win32::System::Registry::RegOpenKeyExW(
            root,
            w.as_ptr(),
            0,
            windows_sys::Win32::System::Registry::KEY_READ,
            &mut handle,
        )
    };
    if status == ERROR_SUCCESS {
        unsafe { RegCloseKey(handle) };
        true
    } else {
        false
    }
}

/// Whether this process has an elevated administrator token.
pub fn is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut std::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

struct ComApartment(bool);

impl ComApartment {
    fn enter() -> Self {
        // S_OK and S_FALSE both require a matching CoUninitialize; a changed
        // threading model returns an error and must not be balanced.
        let hr = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            )
        };
        Self(hr.is_ok())
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

fn imee_guids() -> (windows::core::GUID, windows::core::GUID) {
    (
        windows::core::GUID::from_u128(0x8e4b1f3a_2d76_4c9b_a7e1_5f0c3d8b6a21),
        windows::core::GUID::from_u128(0xd1c6b52e_9c4a_4d77_8f0d_9c4e7a2b1f63),
    )
}

fn profile_categories() -> [windows::core::GUID; 6] {
    use windows::Win32::UI::TextServices::{
        GUID_TFCAT_CATEGORY_OF_TIP, GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
        GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
        GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    };
    [
        GUID_TFCAT_CATEGORY_OF_TIP,
        GUID_TFCAT_TIP_KEYBOARD,
        // Required for Windows Store / AppContainer and modern input hosts
        // such as Windows 11 SearchHost. Without this capability they never
        // load the TIP, even though classic desktop apps work.
        GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
        // Native input indicator / language-bar item. The TIP exposes a real
        // GUID_LBI_INPUTMODE ITfLangBarItemButton, handles ITfSource sink
        // updates and supplies branded mode icons.
        GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
        // Rime ascii/full-shape mode is published through Windows TSF input
        // mode compartments on every snapshot change.
        GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
        // Genuine ITfUIElement provider since 0.11.0 (native candidate list).
        // Modern hosts use this capability when choosing whether to compose
        // candidates themselves instead of leaving the TIP to draw an HWND.
        GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    ]
}

fn publish_profile(dll: &Path) -> std::result::Result<usize, String> {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
    use windows::Win32::UI::TextServices::{
        CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
        ITfInputProcessorProfileMgr,
    };
    let (clsid, profile) = imee_guids();
    let desc: Vec<u16> = crate::IME_NAME.encode_utf16().collect();
    let icon: Vec<u16> = dll.to_string_lossy().encode_utf16().collect();
    unsafe {
        let mgr: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("无法连接 Windows TSF 配置管理器：{e}"))?;
        mgr.RegisterProfile(
            &clsid,
            TSF_LANGID,
            &profile,
            &desc,
            &icon,
            0,
            HKL(std::ptr::null_mut()),
            0,
            BOOL(1),
            0,
        )
        .map_err(|e| {
            if is_elevated() {
                format!("Windows 拒绝了 TSF 语言配置注册：{e}")
            } else {
                format!("TSF 语言配置注册需要管理员权限：{e}")
            }
        })?;

        let categories: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("无法连接 Windows TSF 分类管理器：{e}"))?;
        let mut count = 0usize;
        for category in profile_categories() {
            if let Err(e) = categories.RegisterCategory(
                std::ptr::from_ref(&clsid),
                std::ptr::from_ref(&category),
                std::ptr::from_ref(&clsid),
            ) {
                let _ = mgr.UnregisterProfile(&clsid, TSF_LANGID, &profile, 0);
                return Err(format!("注册 TSF 分类失败：{e}"));
            }
            count += 1;
        }
        Ok(count)
    }
}

fn unpublish_profile() -> (bool, bool) {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::TextServices::{
        CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
        ITfInputProcessorProfileMgr,
    };
    let (clsid, profile) = imee_guids();
    unsafe {
        let mut categories_removed = false;
        if let Ok(categories) =
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        {
            categories_removed = true;
            for category in profile_categories() {
                if categories
                    .UnregisterCategory(
                        &clsid,
                        std::ptr::from_ref(&category),
                        std::ptr::from_ref(&clsid),
                    )
                    .is_err()
                {
                    categories_removed = false;
                }
            }
        }
        let mut profile_removed = false;
        if let Ok(mgr) = CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        ) {
            profile_removed = mgr
                .UnregisterProfile(&clsid, TSF_LANGID, &profile, 0)
                .is_ok();
        }
        (profile_removed, categories_removed)
    }
}

/// Add or remove Imee from the signed-in user's keyboard/input list.
/// `input.dll` is the same API used by Windows Settings and other IME installers.
fn install_layout_or_tip(tip: &str, enable: bool) -> bool {
    let tip_w = wide(tip);
    let dll_name = wide("input.dll");
    unsafe {
        let module = windows_sys::Win32::System::LibraryLoader::LoadLibraryW(dll_name.as_ptr());
        if module.is_null() {
            return false;
        }
        let symbol = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
            module,
            c"InstallLayoutOrTip".as_ptr() as *const u8,
        );
        let mut ok = false;
        if let Some(symbol) = symbol {
            let function: unsafe extern "system" fn(*const u16, u32) -> i32 =
                std::mem::transmute(symbol);
            ok = function(tip_w.as_ptr(), if enable { 0 } else { 0x0000_0001 }) != 0;
        }
        windows_sys::Win32::Foundation::FreeLibrary(module);
        ok
    }
}

/// Result of a real machine-wide TSF installation.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct SystemRegistration {
    pub dll: PathBuf,
    pub elevation: bool,
    pub machine_com: bool,
    pub profile_registered: bool,
    pub categories_registered: usize,
    pub added_to_input_list: bool,
    pub tip: String,
}

/// Register Imee into the Windows input-method list. Must run elevated.
/// Writes the x64 COM server and keyboard TIP profile to HKLM through the
/// official TSF managers, then enables the profile for the current user.
pub fn register_system(dll: &Path) -> Result<SystemRegistration> {
    let (source_dll, _) = prepare_dll(dll)?;
    if !is_elevated() {
        return Err(ImeeError::Other(
            "注册到系统输入法列表需要管理员权限，请从安装程序或“以管理员身份运行”执行".into(),
        ));
    }
    let x86_name = staged_x86_tsf_name();
    let dll = deploy_system_binary(&source_dll, "System32", false)?;
    let x86_source = source_dll
        .parent()
        .map(|dir| dir.join(&x86_name))
        .filter(|p| p.is_file())
        .or_else(|| source_dll.parent().map(|dir| dir.join("imee_tsf_x86.dll")))
        .filter(|p| p.is_file())
        .ok_or_else(|| {
            ImeeError::Other(format!(
                "安装包缺少 32 位 TSF 组件 {}；无法支持 32 位 WPS Office。",
                x86_name
            ))
        })?;
    let x86_dll = deploy_system_binary(&x86_source, "SysWOW64", true)?;
    let dll_s = dll.to_string_lossy().into_owned();
    write_com_registration(HKEY_LOCAL_MACHINE, &dll_s)?;
    let wow_cls = format!("Software\\Classes\\WOW6432Node\\CLSID\\{TSF_CLSID}");
    write_com_registration_at(HKEY_LOCAL_MACHINE, &wow_cls, &x86_dll.to_string_lossy())?;
    let _com = ComApartment::enter();
    let categories = match publish_profile(&dll) {
        Ok(n) => n,
        Err(e) => {
            let _ = reg_delete_tree(HKEY_LOCAL_MACHINE, &clsid_key());
            return Err(ImeeError::Other(e));
        }
    };
    let tip = input_method_tip();
    let added = install_layout_or_tip(&tip, true);
    if let Some(dir) = source_dll.parent() {
        record_install_dir(HKEY_LOCAL_MACHINE, dir)?;
    }
    Ok(SystemRegistration {
        dll,
        elevation: true,
        machine_com: true,
        profile_registered: true,
        categories_registered: categories,
        added_to_input_list: added,
        tip,
    })
}

/// Info returned after removing the machine-wide registration.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct SystemRemoval {
    pub profile_removed: bool,
    pub machine_com_removed: bool,
    pub input_list_updated: bool,
}

/// Remove Imee's TIP profile, keyboard categories and HKLM COM registration.
/// Other input methods and the user's Wanxiang source directory are untouched.
pub fn unregister_system() -> Result<SystemRemoval> {
    if !is_elevated() {
        return Err(ImeeError::Other("注销系统输入法需要管理员权限".into()));
    }
    let _com = ComApartment::enter();
    let (profile_removed, _categories_removed) = unpublish_profile();
    let input_list_updated = install_layout_or_tip(&input_method_tip(), false);
    let _ = reg_delete_tree(HKEY_LOCAL_MACHINE, &tip_key());
    reg_delete_tree(HKEY_LOCAL_MACHINE, &clsid_key())?;
    let wow_cls = format!("Software\\Classes\\WOW6432Node\\CLSID\\{TSF_CLSID}");
    reg_delete_tree(HKEY_LOCAL_MACHINE, &wow_cls)?;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from(r"C:\Windows"));
    // A loaded image can remain locked until its host exits; unregistration
    // itself must still succeed. The next upgrade always uses a new
    // content-addressed name, so leaving locked stale files is harmless.
    cleanup_deployed_tsf(&root, "System32", false);
    cleanup_deployed_tsf(&root, "SysWOW64", true);
    let _ = reg_delete_tree(HKEY_LOCAL_MACHINE, INSTALL_DIR_KEY);
    let _ = reg_delete_tree(HKEY_LOCAL_MACHINE, INSTALL_DIR_WOW_KEY);
    Ok(SystemRemoval {
        profile_removed,
        machine_com_removed: !registry_key_exists(
            HKEY_LOCAL_MACHINE,
            &format!("{}\\InprocServer32", clsid_key()),
        ),
        input_list_updated,
    })
}

/// Locate the DLL containing this code; used by DllRegisterServer.
pub fn register_inproc() -> Result<()> {
    let dll = current_module_path(register_inproc as *const () as *const u16)?;
    if is_elevated() {
        register_system(&dll).map(|_| ())
    } else {
        register_tsf(&dll)
    }
}

/// Called by DllUnregisterServer. Elevation selects the matching scope.
pub fn unregister_inproc() -> Result<()> {
    if is_elevated() {
        unregister_system().map(|_| ())
    } else {
        unregister()
    }
}

pub fn current_module_path(address: *const u16) -> Result<PathBuf> {
    use windows_sys::Win32::Foundation::HMODULE;
    let mut module: HMODULE = std::ptr::null_mut();
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            address,
            &mut module,
        )
    };
    if ok == 0 {
        return Err(ImeeError::Other("GetModuleHandleExW 失败".into()));
    }
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(ImeeError::Other("GetModuleFileNameW 失败".into()));
    }
    buf.truncate(len);
    Ok(PathBuf::from(OsString::from_wide(&buf)))
}

/// Build the TIP profile identifier understood by language-list APIs.
pub fn input_method_tip() -> String {
    format!("{TSF_LANGID:04x}:{TSF_CLSID}{TSF_PROFILE_GUID}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_profile_advertises_modern_host_compatibility() {
        use windows::Win32::UI::TextServices::{
            GUID_TFCAT_CATEGORY_OF_TIP, GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_COMLESS,
            GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
            GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
        };
        let categories = profile_categories();
        assert_eq!(categories.len(), 6);
        assert!(categories.contains(&GUID_TFCAT_CATEGORY_OF_TIP));
        assert!(categories.contains(&GUID_TFCAT_TIP_KEYBOARD));
        assert!(
            categories.contains(&GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT),
            "Windows 11 SearchHost and modern input hosts filter on IMMERSIVESUPPORT"
        );
        assert!(categories.contains(&GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT));
        assert!(categories.contains(&GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT));
        assert!(
            categories.contains(&GUID_TFCAT_TIPCAP_UIELEMENTENABLED),
            "the TIP publishes a real ITfCandidateListUIElement through ITfUIElementMgr"
        );
        assert!(!categories.contains(&GUID_TFCAT_TIPCAP_COMLESS));
    }

    #[test]
    fn deployed_tsf_names_are_content_addressed_for_same_version_rebuilds() {
        let first = deployed_tsf_filename(b"first-build", false);
        let second = deployed_tsf_filename(b"second-build", false);
        assert_ne!(first, second);
        assert!(first.starts_with(&format!("imee_tsf_{}_", tsf_version_tag())));
        assert!(first.ends_with(".dll") && !first.ends_with("_x86.dll"));
        assert_eq!(first, deployed_tsf_filename(b"first-build", false));

        let x86 = deployed_tsf_filename(b"first-build", true);
        assert!(x86.ends_with("_x86.dll"));
        assert_ne!(x86, first);
        assert_eq!(staged_x86_tsf_name(), format!("imee_tsf_{}_x86.dll", tsf_version_tag()));
    }
}
