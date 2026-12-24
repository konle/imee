//! Minimal, version-tolerant bindings to librime's stable C API.
//!
//! Only the prefix of `RimeApi` up to `get_state_label` is declared; librime grows
//! that struct by appending function pointers, so older DLLs remain ABI compatible.

use crate::error::{ImeeError, Result};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::Path;
use std::ptr;

pub type RimeSessionId = usize;
pub type Bool = c_int;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RimeTraits {
    pub data_size: c_int,
    pub shared_data_dir: *const c_char,
    pub user_data_dir: *const c_char,
    pub distribution_name: *const c_char,
    pub distribution_code_name: *const c_char,
    pub distribution_version: *const c_char,
    pub app_name: *const c_char,
    pub modules: *const *const c_char,
    pub min_log_level: c_int,
    pub log_dir: *const c_char,
    pub prebuilt_data_dir: *const c_char,
    pub staging_dir: *const c_char,
}

impl RimeTraits {
    pub fn new(
        shared_data_dir: &CStr,
        user_data_dir: &CStr,
        distribution_name: &CStr,
        distribution_code_name: &CStr,
        distribution_version: &CStr,
        app_name: &CStr,
        log_dir: &CStr,
        staging_dir: &CStr,
    ) -> Self {
        Self {
            data_size: (std::mem::size_of::<Self>() - std::mem::size_of::<c_int>()) as c_int,
            shared_data_dir: shared_data_dir.as_ptr(),
            user_data_dir: user_data_dir.as_ptr(),
            distribution_name: distribution_name.as_ptr(),
            distribution_code_name: distribution_code_name.as_ptr(),
            distribution_version: distribution_version.as_ptr(),
            app_name: app_name.as_ptr(),
            modules: ptr::null(),
            min_log_level: 1,
            log_dir: log_dir.as_ptr(),
            prebuilt_data_dir: ptr::null(),
            staging_dir: staging_dir.as_ptr(),
        }
    }
}

#[repr(C)]
pub struct RimeComposition {
    pub length: c_int,
    pub cursor_pos: c_int,
    pub sel_start: c_int,
    pub sel_end: c_int,
    pub preedit: *mut c_char,
}

#[repr(C)]
pub struct RimeCandidate {
    pub text: *mut c_char,
    pub comment: *mut c_char,
    pub reserved: *mut c_void,
}

#[repr(C)]
pub struct RimeMenu {
    pub page_size: c_int,
    pub page_no: c_int,
    pub is_last_page: Bool,
    pub highlighted_candidate_index: c_int,
    pub num_candidates: c_int,
    pub candidates: *mut RimeCandidate,
    pub select_keys: *mut c_char,
}

#[repr(C)]
pub struct RimeCommit {
    pub data_size: c_int,
    pub text: *mut c_char,
}

#[repr(C)]
pub struct RimeContext {
    pub data_size: c_int,
    pub composition: RimeComposition,
    pub menu: RimeMenu,
    pub commit_text_preview: *mut c_char,
    pub select_labels: *mut *mut c_char,
}

#[repr(C)]
pub struct RimeStatus {
    pub data_size: c_int,
    pub schema_id: *mut c_char,
    pub schema_name: *mut c_char,
    pub is_disabled: Bool,
    pub is_composing: Bool,
    pub is_ascii_mode: Bool,
    pub is_full_shape: Bool,
    pub is_simplified: Bool,
    pub is_traditional: Bool,
    pub is_ascii_punct: Bool,
}

#[repr(C)]
pub struct RimeSchemaListItem {
    pub schema_id: *mut c_char,
    pub name: *mut c_char,
    pub reserved: *mut c_void,
}

#[repr(C)]
pub struct RimeSchemaList {
    pub size: usize,
    pub list: *mut RimeSchemaListItem,
}

type FnSetup = unsafe extern "C" fn(*mut RimeTraits);
type FnNotify = unsafe extern "C" fn(*mut c_void, RimeSessionId, *const c_char, *const c_char);
type FnInitialize = unsafe extern "C" fn(*mut RimeTraits);
type FnBoolVoid = unsafe extern "C" fn() -> Bool;
type FnBoolI32 = unsafe extern "C" fn(Bool) -> Bool;
type FnVoidVoid = unsafe extern "C" fn();
type FnFinalize = unsafe extern "C" fn();
type FnDeploySchema = unsafe extern "C" fn(*const c_char) -> Bool;
type FnDeployConfig = unsafe extern "C" fn(*const c_char, *const c_char) -> Bool;
type FnCreateSession = unsafe extern "C" fn() -> RimeSessionId;
type FnSession = unsafe extern "C" fn(RimeSessionId) -> Bool;
type FnDestroySession = unsafe extern "C" fn(RimeSessionId) -> Bool;
type FnProcessKey = unsafe extern "C" fn(RimeSessionId, c_int, c_int) -> Bool;
type FnCommitArg = unsafe extern "C" fn(RimeSessionId, *mut RimeCommit) -> Bool;
type FnFreeCommit = unsafe extern "C" fn(*mut RimeCommit) -> Bool;
type FnGetContext = unsafe extern "C" fn(RimeSessionId, *mut RimeContext) -> Bool;
type FnFreeContext = unsafe extern "C" fn(*mut RimeContext) -> Bool;
type FnGetStatus = unsafe extern "C" fn(RimeSessionId, *mut RimeStatus) -> Bool;
type FnFreeStatus = unsafe extern "C" fn(*mut RimeStatus) -> Bool;
type FnSetOption = unsafe extern "C" fn(RimeSessionId, *const c_char, Bool);
type FnGetOption = unsafe extern "C" fn(RimeSessionId, *const c_char) -> Bool;
type FnGetProperty = unsafe extern "C" fn(RimeSessionId, *const c_char, *mut c_char, usize) -> Bool;
type FnGetSchemaList = unsafe extern "C" fn(*mut RimeSchemaList) -> Bool;
type FnFreeSchemaList = unsafe extern "C" fn(*mut RimeSchemaList);
type FnGetStringSession = unsafe extern "C" fn(RimeSessionId, *mut c_char, usize) -> Bool;
type FnSelectSchema = unsafe extern "C" fn(RimeSessionId, *const c_char) -> Bool;
type FnSchemaOpen = unsafe extern "C" fn(*const c_char, *mut RimeConfig) -> Bool;
type FnConfigOpen = unsafe extern "C" fn(*const c_char, *mut RimeConfig) -> Bool;
type FnConfigClose = unsafe extern "C" fn(*mut RimeConfig) -> Bool;
type FnConfigGetBool = unsafe extern "C" fn(*mut RimeConfig, *const c_char, *mut Bool) -> Bool;
type FnConfigGetInt = unsafe extern "C" fn(*mut RimeConfig, *const c_char, *mut c_int) -> Bool;
type FnConfigGetDouble = unsafe extern "C" fn(*mut RimeConfig, *const c_char, *mut f64) -> Bool;
type FnConfigGetString =
    unsafe extern "C" fn(*mut RimeConfig, *const c_char, *mut c_char, usize) -> Bool;
type FnConfigGetCstring = unsafe extern "C" fn(*mut RimeConfig, *const c_char) -> *const c_char;
type FnConfigUpdateSig = unsafe extern "C" fn(*mut RimeConfig, *const c_char) -> Bool;
type FnConfigBeginMap =
    unsafe extern "C" fn(*mut RimeConfigIterator, *mut RimeConfig, *const c_char) -> Bool;
type FnConfigNext = unsafe extern "C" fn(*mut RimeConfigIterator) -> Bool;
type FnConfigEnd = unsafe extern "C" fn(*mut RimeConfigIterator);
type FnConfigBeginList =
    unsafe extern "C" fn(*mut RimeConfigIterator, *mut RimeConfig, *const c_char) -> Bool;
type FnSimulate = unsafe extern "C" fn(RimeSessionId, *const c_char) -> Bool;
type FnRegisterModule = unsafe extern "C" fn(*mut RimeModule) -> Bool;
type FnFindModule = unsafe extern "C" fn(*const c_char) -> *mut RimeModule;
type FnRunTask = unsafe extern "C" fn(*const c_char) -> Bool;
type FnGetDir = unsafe extern "C" fn() -> *const c_char;
type FnGetUserId = unsafe extern "C" fn() -> *const c_char;
type FnGetSyncDir = unsafe extern "C" fn(*mut c_char, usize);
type FnConfigInit = unsafe extern "C" fn(*mut RimeConfig) -> Bool;
type FnConfigLoadString = unsafe extern "C" fn(*mut RimeConfig, *const c_char) -> Bool;
type FnConfigSetBool = unsafe extern "C" fn(*mut RimeConfig, *const c_char, Bool) -> Bool;
type FnConfigSetInt = unsafe extern "C" fn(*mut RimeConfig, *const c_char, c_int) -> Bool;
type FnConfigSetDouble = unsafe extern "C" fn(*mut RimeConfig, *const c_char, f64) -> Bool;
type FnConfigSetString =
    unsafe extern "C" fn(*mut RimeConfig, *const c_char, *const c_char) -> Bool;
type FnConfigGetItem =
    unsafe extern "C" fn(*mut RimeConfig, *const c_char, *mut RimeConfig) -> Bool;
type FnConfigSetItem =
    unsafe extern "C" fn(*mut RimeConfig, *const c_char, *mut RimeConfig) -> Bool;
type FnConfigClear = unsafe extern "C" fn(*mut RimeConfig, *const c_char) -> Bool;
type FnConfigCreate = unsafe extern "C" fn(*mut RimeConfig, *const c_char) -> Bool;
type FnConfigListSize = unsafe extern "C" fn(*mut RimeConfig, *const c_char) -> usize;
type FnGetInput = unsafe extern "C" fn(RimeSessionId) -> *const c_char;
type FnGetCaretPos = unsafe extern "C" fn(RimeSessionId) -> usize;
type FnSelectCandidate = unsafe extern "C" fn(RimeSessionId, usize) -> Bool;
type FnGetVersion = unsafe extern "C" fn() -> *const c_char;
type FnSetCaretPos = unsafe extern "C" fn(RimeSessionId, usize);
type FnSelectOnPage = unsafe extern "C" fn(RimeSessionId, usize) -> Bool;
type FnCandidateListBegin =
    unsafe extern "C" fn(RimeSessionId, *mut RimeCandidateListIterator) -> Bool;
type FnCandidateListNext = unsafe extern "C" fn(*mut RimeCandidateListIterator) -> Bool;
type FnCandidateListEnd = unsafe extern "C" fn(*mut RimeCandidateListIterator);
type FnUserConfigOpen = unsafe extern "C" fn(*const c_char, *mut RimeConfig) -> Bool;
type FnCandidateListFromIndex =
    unsafe extern "C" fn(RimeSessionId, *mut RimeCandidateListIterator, c_int) -> Bool;
type FnProto = unsafe extern "C" fn(RimeSessionId, *mut c_void);
type FnGetStateLabel = unsafe extern "C" fn(RimeSessionId, *const c_char, Bool) -> *const c_char;

#[repr(C)]
pub struct RimeCandidateListIterator {
    pub ptr: *mut c_void,
    pub index: c_int,
    pub candidate: RimeCandidate,
}

#[repr(C)]
pub struct RimeConfig {
    pub ptr: *mut c_void,
}

#[repr(C)]
pub struct RimeConfigIterator {
    pub list: *mut c_void,
    pub map: *mut c_void,
    pub index: c_int,
    pub key: *const c_char,
    pub path: *const c_char,
}

#[repr(C)]
pub struct RimeModule {
    _private: [u8; 0],
}

/// The public `RimeApi` function table. Fields after `get_state_label` are not required.
#[repr(C)]
pub struct RimeApiRaw {
    pub data_size: c_int,
    pub setup: Option<FnSetup>,
    pub set_notification_handler: Option<FnNotify>,
    pub initialize: Option<FnInitialize>,
    pub finalize: Option<FnFinalize>,
    pub start_maintenance: Option<FnBoolI32>,
    pub is_maintenance_mode: Option<FnBoolVoid>,
    pub join_maintenance_thread: Option<FnVoidVoid>,
    pub deployer_initialize: Option<FnInitialize>,
    pub prebuild: Option<FnBoolVoid>,
    pub deploy: Option<FnBoolVoid>,
    pub deploy_schema: Option<FnDeploySchema>,
    pub deploy_config_file: Option<FnDeployConfig>,
    pub sync_user_data: Option<FnBoolVoid>,
    pub create_session: Option<FnCreateSession>,
    pub find_session: Option<FnSession>,
    pub destroy_session: Option<FnDestroySession>,
    pub cleanup_stale_sessions: Option<FnVoidVoid>,
    pub cleanup_all_sessions: Option<FnVoidVoid>,
    pub process_key: Option<FnProcessKey>,
    pub commit_composition: Option<FnSession>,
    pub clear_composition: Option<unsafe extern "C" fn(RimeSessionId)>,
    pub get_commit: Option<FnCommitArg>,
    pub free_commit: Option<FnFreeCommit>,
    pub get_context: Option<FnGetContext>,
    pub free_context: Option<FnFreeContext>,
    pub get_status: Option<FnGetStatus>,
    pub free_status: Option<FnFreeStatus>,
    pub set_option: Option<FnSetOption>,
    pub get_option: Option<FnGetOption>,
    pub set_property: Option<unsafe extern "C" fn(RimeSessionId, *const c_char, *const c_char)>,
    pub get_property: Option<FnGetProperty>,
    pub get_schema_list: Option<FnGetSchemaList>,
    pub free_schema_list: Option<FnFreeSchemaList>,
    pub get_current_schema: Option<FnGetStringSession>,
    pub select_schema: Option<FnSelectSchema>,
    pub schema_open: Option<FnSchemaOpen>,
    pub config_open: Option<FnConfigOpen>,
    pub config_close: Option<FnConfigClose>,
    pub config_get_bool: Option<FnConfigGetBool>,
    pub config_get_int: Option<FnConfigGetInt>,
    pub config_get_double: Option<FnConfigGetDouble>,
    pub config_get_string: Option<FnConfigGetString>,
    pub config_get_cstring: Option<FnConfigGetCstring>,
    pub config_update_signature: Option<FnConfigUpdateSig>,
    pub config_begin_map: Option<FnConfigBeginMap>,
    pub config_next: Option<FnConfigNext>,
    pub config_end: Option<FnConfigEnd>,
    pub simulate_key_sequence: Option<FnSimulate>,
    pub register_module: Option<FnRegisterModule>,
    pub find_module: Option<FnFindModule>,
    pub run_task: Option<FnRunTask>,
    pub get_shared_data_dir: Option<FnGetDir>,
    pub get_user_data_dir: Option<FnGetDir>,
    pub get_sync_dir: Option<FnGetDir>,
    pub get_user_id: Option<FnGetUserId>,
    pub get_user_data_sync_dir: Option<FnGetSyncDir>,
    pub config_init: Option<FnConfigInit>,
    pub config_load_string: Option<FnConfigLoadString>,
    pub config_set_bool: Option<FnConfigSetBool>,
    pub config_set_int: Option<FnConfigSetInt>,
    pub config_set_double: Option<FnConfigSetDouble>,
    pub config_set_string: Option<FnConfigSetString>,
    pub config_get_item: Option<FnConfigGetItem>,
    pub config_set_item: Option<FnConfigSetItem>,
    pub config_clear: Option<FnConfigClear>,
    pub config_create_list: Option<FnConfigCreate>,
    pub config_create_map: Option<FnConfigCreate>,
    pub config_list_size: Option<FnConfigListSize>,
    pub config_begin_list: Option<FnConfigBeginList>,
    pub get_input: Option<FnGetInput>,
    pub get_caret_pos: Option<FnGetCaretPos>,
    pub select_candidate: Option<FnSelectCandidate>,
    pub get_version: Option<FnGetVersion>,
    pub set_caret_pos: Option<FnSetCaretPos>,
    pub select_candidate_on_current_page: Option<FnSelectOnPage>,
    pub candidate_list_begin: Option<FnCandidateListBegin>,
    pub candidate_list_next: Option<FnCandidateListNext>,
    pub candidate_list_end: Option<FnCandidateListEnd>,
    pub user_config_open: Option<FnUserConfigOpen>,
    pub candidate_list_from_index: Option<FnCandidateListFromIndex>,
    pub get_prebuilt_data_dir: Option<FnGetDir>,
    pub get_staging_dir: Option<FnGetDir>,
    pub commit_proto: Option<FnProto>,
    pub context_proto: Option<FnProto>,
    pub status_proto: Option<FnProto>,
    pub get_state_label: Option<FnGetStateLabel>,
}

/// Owns the loaded runtime library and a pointer to librime's global API table.
pub struct RimeLibrary {
    module: *mut c_void,
    api: *mut RimeApiRaw,
}

// The engine owns this handle and serialises every call through a mutex.
unsafe impl Send for RimeLibrary {}

#[cfg(windows)]
fn load_module(path: &Path) -> Result<(*mut c_void, *mut c_void)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW};
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), ptr::null_mut(), 0) };
    if module.is_null() {
        return Err(ImeeError::Rime(format!(
            "LoadLibraryExW 失败（{}）：{}",
            path.display(),
            std::io::Error::last_os_error()
        )));
    }
    let symbol = unsafe { GetProcAddress(module, c"rime_get_api".as_ptr() as *const u8) };
    let Some(symbol) = symbol else {
        unsafe { FreeLibrary(module) };
        return Err(ImeeError::Rime(format!(
            "{} 不包含 rime_get_api 导出，可能不是 librime。",
            path.display()
        )));
    };
    Ok((module as *mut c_void, symbol as *const () as *mut c_void))
}

#[cfg(unix)]
fn load_module(path: &Path) -> Result<(*mut c_void, *mut c_void)> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| ImeeError::Rime(format!("路径包含 NUL：{}", path.display())))?;
    let module = unsafe { libc::dlopen(c_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if module.is_null() {
        let detail = unsafe {
            let p = libc::dlerror();
            if p.is_null() {
                String::new()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        };
        return Err(ImeeError::Rime(format!(
            "dlopen 失败（{}）：{}",
            path.display(),
            detail
        )));
    }
    let symbol = unsafe { libc::dlsym(module, c"rime_get_api".as_ptr()) };
    if symbol.is_null() {
        unsafe { libc::dlclose(module) };
        return Err(ImeeError::Rime(format!(
            "{} 不包含 rime_get_api 导出，可能不是 librime。",
            path.display()
        )));
    }
    Ok((module, symbol))
}

#[cfg(windows)]
unsafe fn unload_module(module: *mut c_void) {
    unsafe {
        let _ = windows_sys::Win32::Foundation::FreeLibrary(module);
    }
}

#[cfg(unix)]
unsafe fn unload_module(module: *mut c_void) {
    unsafe {
        let _ = libc::dlclose(module);
    }
}

impl RimeLibrary {
    pub fn load(dll_path: &Path) -> Result<Self> {
        if !dll_path.is_file() {
            return Err(ImeeError::RimeMissing(dll_path.display().to_string()));
        }
        let (module, symbol) = load_module(dll_path)?;
        // SAFETY: the exported symbol has the documented `RimeApi* rime_get_api()` signature.
        let getter: unsafe extern "C" fn() -> *mut RimeApiRaw =
            unsafe { std::mem::transmute(symbol) };
        let api = unsafe { getter() };
        if api.is_null() {
            unsafe { unload_module(module) };
            return Err(ImeeError::Rime("rime_get_api 返回空指针。".into()));
        }
        Ok(Self { module, api })
    }

    pub fn raw(&self) -> &RimeApiRaw {
        unsafe { &*self.api }
    }

    pub fn version(&self) -> String {
        self.raw()
            .get_version
            .and_then(|f| unsafe {
                let p = f();
                if p.is_null() {
                    None
                } else {
                    Some(CStr::from_ptr(p).to_string_lossy().into_owned())
                }
            })
            .unwrap_or_else(|| "unknown".into())
    }
}

impl Drop for RimeLibrary {
    fn drop(&mut self) {
        if !self.module.is_null() {
            unsafe { unload_module(self.module) };
            self.module = ptr::null_mut();
        }
    }
}

/// Copy and free a C string allocated by librime.
pub(crate) unsafe fn take_c_string(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }
}
