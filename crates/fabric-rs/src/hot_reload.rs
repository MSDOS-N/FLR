//! Opt-in development hot-reload manager for reloading `extern "C"` Rust logic symbols
//! from freshly compiled `cdylib` artifacts without restarting the Minecraft JVM.

use std::ffi::{CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

static RELOAD_SEQ: AtomicU64 = AtomicU64::new(1);

/// Fixed C-ABI vtable layout exported by hot-reloadable mod logic modules (`get_vtable_symbol`).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct HotReloadVTable {
    pub abi_version: u32,
    pub on_tick: Option<extern "C" fn()>,
    pub on_command: Option<extern "C" fn(*const u8, usize) -> i32>,
}

pub const HOT_RELOAD_ABI_VERSION: u32 = 1;
pub const HOT_RELOAD_ABI_VERSION_V2: u32 = 2;

/// Runtime telemetry exported by hot-reloadable mod libraries (ABI v2).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HotReloadTelemetry {
    pub active_closures: u64,
    pub reload_seq: u64,
    pub tick_count: u64,
}

/// Extended C-ABI vtable layout (ABI v2) supporting Blueprint graph dispatch,
/// asset/resource reload notifications, and live runtime telemetry.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct HotReloadVTableV2 {
    pub abi_version: u32,
    pub on_tick: Option<extern "C" fn()>,
    pub on_command: Option<extern "C" fn(*const u8, usize) -> i32>,
    pub on_graph_dispatch: Option<extern "C" fn(*const u8, usize) -> i32>,
    pub on_resource_sync: Option<extern "C" fn(*const u8, usize) -> i32>,
    pub active_telemetry: Option<extern "C" fn() -> HotReloadTelemetry>,
}

impl From<HotReloadVTable> for HotReloadVTableV2 {
    fn from(v1: HotReloadVTable) -> Self {
        Self {
            abi_version: v1.abi_version,
            on_tick: v1.on_tick,
            on_command: v1.on_command,
            on_graph_dispatch: None,
            on_resource_sync: None,
            active_telemetry: None,
        }
    }
}

#[cfg(unix)]
mod imp {
    use std::ffi::c_void;
    use std::os::raw::{c_char, c_int};

    const RTLD_NOW: c_int = 2;

    #[cfg_attr(target_os = "linux", link(name = "dl"))]
    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
        fn dlerror() -> *const c_char;
    }

    pub unsafe fn open_lib(path: &std::ffi::CStr) -> Result<*mut c_void, String> {
        let _ = unsafe { dlerror() };
        let h = unsafe { dlopen(path.as_ptr(), RTLD_NOW) };
        if h.is_null() {
            let err_ptr = unsafe { dlerror() };
            let msg = if err_ptr.is_null() {
                "dlopen failed".to_string()
            } else {
                unsafe { std::ffi::CStr::from_ptr(err_ptr) }
                    .to_string_lossy()
                    .into_owned()
            };
            return Err(msg);
        }
        Ok(h)
    }

    pub unsafe fn find_sym(handle: *mut c_void, sym: &std::ffi::CStr) -> Result<*mut c_void, String> {
        let _ = unsafe { dlerror() };
        let ptr = unsafe { dlsym(handle, sym.as_ptr()) };
        if ptr.is_null() {
            let err_ptr = unsafe { dlerror() };
            let msg = if err_ptr.is_null() {
                format!("Symbol '{}' not found", sym.to_string_lossy())
            } else {
                unsafe { std::ffi::CStr::from_ptr(err_ptr) }
                    .to_string_lossy()
                    .into_owned()
            };
            return Err(msg);
        }
        Ok(ptr)
    }

    pub unsafe fn close_lib(handle: *mut c_void) {
        if !handle.is_null() {
            let _ = unsafe { dlclose(handle) };
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryA(lpLibFileName: *const u8) -> *mut c_void;
        fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *mut c_void;
        fn FreeLibrary(hModule: *mut c_void) -> i32;
    }

    pub unsafe fn open_lib(path: &std::ffi::CStr) -> Result<*mut c_void, String> {
        let h = unsafe { LoadLibraryA(path.as_ptr().cast()) };
        if h.is_null() {
            return Err(format!("LoadLibraryA failed for {}", path.to_string_lossy()));
        }
        Ok(h)
    }

    pub unsafe fn find_sym(handle: *mut c_void, sym: &std::ffi::CStr) -> Result<*mut c_void, String> {
        let ptr = unsafe { GetProcAddress(handle, sym.as_ptr().cast()) };
        if ptr.is_null() {
            return Err(format!("Symbol '{}' not found", sym.to_string_lossy()));
        }
        Ok(ptr)
    }

    pub unsafe fn close_lib(handle: *mut c_void) {
        if !handle.is_null() {
            let _ = unsafe { FreeLibrary(handle) };
        }
    }
}

struct LoadedSlice {
    handle: *mut std::ffi::c_void,
    shadow_path: PathBuf,
}

unsafe impl Send for LoadedSlice {}
unsafe impl Sync for LoadedSlice {}

impl Drop for LoadedSlice {
    fn drop(&mut self) {
        unsafe { imp::close_lib(self.handle) };
        let _ = fs::remove_file(&self.shadow_path);
    }
}

/// Manages hot-swappable `cdylib` reloads by copying the updated shared library to a versioned
/// shadow file before `dlopen` / `LoadLibraryA`, ensuring OS dynamic loaders load updated code.
pub struct HotReloadSession {
    source_lib: PathBuf,
    trigger_file: PathBuf,
    vtable_symbol: CString,
    last_stamp: Option<SystemTime>,
    current: Option<LoadedSlice>,
    current_vtable: Option<HotReloadVTable>,
}

impl HotReloadSession {
    /// Creates a new reload session pointing at `source_lib` (e.g. `config/<id>/hot_reload/libmod.so`)
    /// and watching `trigger_file` (or `source_lib`'s mtime directly if `trigger_file` is absent).
    pub fn new(
        source_lib: impl Into<PathBuf>,
        trigger_file: impl Into<PathBuf>,
        vtable_symbol: &str,
    ) -> Result<Self, String> {
        let vtable_symbol = CString::new(vtable_symbol)
            .map_err(|_| "vtable symbol name cannot contain NUL bytes".to_string())?;
        Ok(Self {
            source_lib: source_lib.into(),
            trigger_file: trigger_file.into(),
            vtable_symbol,
            last_stamp: None,
            current: None,
            current_vtable: None,
        })
    }

    /// Loads `source_lib` immediately and returns its [`HotReloadVTable`].
    pub fn reload_now(&mut self) -> Result<HotReloadVTable, String> {
        if !self.source_lib.is_file() {
            return Err(format!(
                "Hot-reload library does not exist: {}",
                self.source_lib.display()
            ));
        }
        let seq = RELOAD_SEQ.fetch_add(1, Ordering::SeqCst);
        let ext = self
            .source_lib
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("so");
        let shadow_name = format!(
            "{}.hot_{seq}.{ext}",
            self.source_lib
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("flr_hot")
        );
        let shadow_path = self
            .source_lib
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(shadow_name);
        fs::copy(&self.source_lib, &shadow_path).map_err(|e| {
            format!(
                "Failed to copy {} -> {}: {e}",
                self.source_lib.display(),
                shadow_path.display()
            )
        })?;

        let c_path = CString::new(shadow_path.to_string_lossy().as_bytes())
            .map_err(|_| "Shadow library path contains NUL bytes".to_string())?;
        let handle = unsafe { imp::open_lib(&c_path) }?;
        let sym_ptr = match unsafe { imp::find_sym(handle, &self.vtable_symbol) } {
            Ok(p) => p,
            Err(err) => {
                unsafe { imp::close_lib(handle) };
                let _ = fs::remove_file(&shadow_path);
                return Err(err);
            }
        };

        let getter: unsafe extern "C" fn() -> HotReloadVTable =
            unsafe { std::mem::transmute(sym_ptr) };
        let vtable = unsafe { getter() };
        if vtable.abi_version != HOT_RELOAD_ABI_VERSION {
            unsafe { imp::close_lib(handle) };
            let _ = fs::remove_file(&shadow_path);
            return Err(format!(
                "Hot-reload ABI version mismatch: expected {HOT_RELOAD_ABI_VERSION}, got {}",
                vtable.abi_version
            ));
        }

        // Replace `current` after loading `new`, dropping the previous handle + shadow file cleanly.
        self.current = Some(LoadedSlice {
            handle,
            shadow_path,
        });
        self.current_vtable = Some(vtable);
        self.last_stamp = self.read_stamp();
        Ok(vtable)
    }

    fn read_stamp(&self) -> Option<SystemTime> {
        fs::metadata(&self.trigger_file)
            .or_else(|_| fs::metadata(&self.source_lib))
            .ok()?
            .modified()
            .ok()
    }

    /// Checks whether `trigger_file` or `source_lib` was updated; if so, reloads and returns `Ok(true)`.
    pub fn poll_and_reload(&mut self) -> Result<bool, String> {
        let Some(stamp) = self.read_stamp() else {
            return Ok(false);
        };
        if self.last_stamp == Some(stamp) {
            return Ok(false);
        }
        self.reload_now()?;
        Ok(true)
    }

    pub fn vtable(&self) -> Option<&HotReloadVTable> {
        self.current_vtable.as_ref()
    }

    /// Utility helper formatting `dlerror`/`CStr` cleanly when testing symbol lookup failures.
    pub fn describe_symbol(&self) -> &CStr {
        &self.vtable_symbol
    }
}

/// Manages hot-swappable `cdylib` reloads supporting both ABI v1 and v2 (`HotReloadVTableV2`).
pub struct HotReloadSessionV2 {
    source_lib: PathBuf,
    trigger_file: PathBuf,
    vtable_symbol: CString,
    last_stamp: Option<SystemTime>,
    current: Option<LoadedSlice>,
    current_vtable: Option<HotReloadVTableV2>,
}

impl HotReloadSessionV2 {
    pub fn new(
        source_lib: impl Into<PathBuf>,
        trigger_file: impl Into<PathBuf>,
        vtable_symbol: &str,
    ) -> Result<Self, String> {
        let vtable_symbol = CString::new(vtable_symbol)
            .map_err(|_| "vtable symbol name cannot contain NUL bytes".to_string())?;
        Ok(Self {
            source_lib: source_lib.into(),
            trigger_file: trigger_file.into(),
            vtable_symbol,
            last_stamp: None,
            current: None,
            current_vtable: None,
        })
    }

    pub fn reload_now(&mut self) -> Result<HotReloadVTableV2, String> {
        if !self.source_lib.is_file() {
            return Err(format!(
                "Hot-reload library does not exist: {}",
                self.source_lib.display()
            ));
        }
        let seq = RELOAD_SEQ.fetch_add(1, Ordering::SeqCst);
        let ext = self
            .source_lib
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("so");
        let shadow_name = format!(
            "{}.hot_{seq}.{ext}",
            self.source_lib
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("flr_hot")
        );
        let shadow_path = self
            .source_lib
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(shadow_name);
        fs::copy(&self.source_lib, &shadow_path).map_err(|e| {
            format!(
                "Failed to copy {} -> {}: {e}",
                self.source_lib.display(),
                shadow_path.display()
            )
        })?;

        let c_path = CString::new(shadow_path.to_string_lossy().as_bytes())
            .map_err(|_| "Shadow library path contains NUL bytes".to_string())?;
        let handle = unsafe { imp::open_lib(&c_path) }?;
        let sym_ptr = match unsafe { imp::find_sym(handle, &self.vtable_symbol) } {
            Ok(p) => p,
            Err(err) => {
                unsafe { imp::close_lib(handle) };
                let _ = fs::remove_file(&shadow_path);
                return Err(err);
            }
        };

        // Read leading `abi_version: u32` via v1 prefix before reading full v2 layout.
        let probe_v1: unsafe extern "C" fn() -> HotReloadVTable =
            unsafe { std::mem::transmute(sym_ptr) };
        let v1_prefix = unsafe { probe_v1() };
        let vtable = match v1_prefix.abi_version {
            HOT_RELOAD_ABI_VERSION => HotReloadVTableV2::from(v1_prefix),
            HOT_RELOAD_ABI_VERSION_V2 => {
                let getter_v2: unsafe extern "C" fn() -> HotReloadVTableV2 =
                    unsafe { std::mem::transmute(sym_ptr) };
                unsafe { getter_v2() }
            }
            other => {
                unsafe { imp::close_lib(handle) };
                let _ = fs::remove_file(&shadow_path);
                return Err(format!(
                    "Unsupported hot-reload ABI version {other} (expected {HOT_RELOAD_ABI_VERSION} or {HOT_RELOAD_ABI_VERSION_V2})"
                ));
            }
        };

        self.current = Some(LoadedSlice {
            handle,
            shadow_path,
        });
        self.current_vtable = Some(vtable);
        self.last_stamp = self.read_stamp();
        Ok(vtable)
    }

    fn read_stamp(&self) -> Option<SystemTime> {
        fs::metadata(&self.trigger_file)
            .or_else(|_| fs::metadata(&self.source_lib))
            .ok()?
            .modified()
            .ok()
    }

    pub fn poll_and_reload(&mut self) -> Result<bool, String> {
        let Some(stamp) = self.read_stamp() else {
            return Ok(false);
        };
        if self.last_stamp == Some(stamp) {
            return Ok(false);
        }
        self.reload_now()?;
        Ok(true)
    }

    pub fn vtable(&self) -> Option<&HotReloadVTableV2> {
        self.current_vtable.as_ref()
    }

    pub fn telemetry(&self) -> Option<HotReloadTelemetry> {
        self.current_vtable
            .as_ref()
            .and_then(|vt| vt.active_telemetry)
            .map(|f| f())
    }
}
