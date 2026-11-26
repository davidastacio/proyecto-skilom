//! Minimal dynamic FidelityFX API bindings (SDK 2.4.0). No SDK is needed
//! to build; the user supplies the PC DLLs at runtime.
use std::ffi::{CStr, c_char, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};
use windows::Win32::Graphics::Direct3D12::ID3D12Device;
use windows::core::Interface;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Header {
    pub kind: u64,
    pub next: *mut Header,
}

impl Header {
    pub fn new(kind: u64) -> Self {
        Self {
            kind,
            next: null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Resource {
    pub resource: *mut c_void,
    pub description: [u32; 8],
    pub state: u32,
}

#[repr(C)]
pub struct Version {
    pub header: Header,
    pub version: u32,
}

#[repr(C)]
pub struct Backend {
    pub header: Header,
    pub device: *mut c_void,
}

#[repr(C)]
pub struct Override {
    pub header: Header,
    pub id: u64,
}

#[repr(C)]
struct Versions {
    header: Header,
    effect: u64,
    device: *mut c_void,
    count: *mut u64,
    ids: *mut u64,
    names: *mut *const c_char,
}

pub type Create = unsafe extern "C" fn(*mut *mut c_void, *mut Header, *const c_void) -> u32;
pub type Destroy = unsafe extern "C" fn(*mut *mut c_void, *const c_void) -> u32;
pub type Call = unsafe extern "C" fn(*mut *mut c_void, *mut Header) -> u32;

pub struct Api {
    library: windows_sys::Win32::Foundation::HMODULE,
    pub create: Create,
    pub destroy: Destroy,
    pub configure: Call,
    pub dispatch: Call,
    query: Call,
}

// SAFETY: a module reference and immutable function pointers. The owners
// of SDK contexts serialize access to each context separately.
unsafe impl Send for Api {}
// SAFETY: as above.
unsafe impl Sync for Api {}

impl Drop for Api {
    fn drop(&mut self) {
        // SAFETY: owns the reference returned by LoadLibraryExW.
        unsafe {
            windows_sys::Win32::Foundation::FreeLibrary(self.library);
        }
    }
}

impl Api {
    pub fn load(path: &Path) -> Result<Self, String> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::LibraryLoader::*;
        let path = std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: absolute path, restricted DLL dependency search.
        let library = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if library.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let symbol = |name: &CStr| {
            // SAFETY: a live module and a terminated export name.
            unsafe { GetProcAddress(library, name.as_ptr().cast()) }
                .map(|f| f as *const c_void)
                .ok_or_else(|| format!("missing export {}", name.to_string_lossy()))
        };
        let loaded = (|| {
            // SAFETY: the SDK's five published C signatures.
            unsafe {
                Ok(Self {
                    library,
                    create: std::mem::transmute::<*const c_void, Create>(symbol(
                        c"ffxCreateContext",
                    )?),
                    destroy: std::mem::transmute::<*const c_void, Destroy>(symbol(
                        c"ffxDestroyContext",
                    )?),
                    configure: std::mem::transmute::<*const c_void, Call>(symbol(c"ffxConfigure")?),
                    dispatch: std::mem::transmute::<*const c_void, Call>(symbol(c"ffxDispatch")?),
                    query: std::mem::transmute::<*const c_void, Call>(symbol(c"ffxQuery")?),
                })
            }
        })();
        if loaded.is_err() {
            // SAFETY: no Api was constructed to own this reference.
            unsafe {
                windows_sys::Win32::Foundation::FreeLibrary(library);
            }
        }
        loaded
    }

    pub fn versions(
        &self,
        effect: u64,
        device: &ID3D12Device,
    ) -> Result<Vec<(u64, String)>, String> {
        let mut count = 0;
        let mut desc = Versions {
            header: Header::new(4),
            effect,
            device: device.as_raw(),
            count: &mut count,
            ids: null_mut(),
            names: null_mut(),
        };
        // SAFETY: sized descriptor, count output, no context required.
        check(
            unsafe { (self.query)(null_mut(), &mut desc.header) },
            "query versions",
        )?;
        if count == 0 || count > 256 {
            return Err(format!("invalid provider count {count}"));
        }
        let capacity = count as usize;
        let mut ids = vec![0; capacity];
        let mut names = vec![null::<c_char>(); capacity];
        desc.ids = ids.as_mut_ptr();
        desc.names = names.as_mut_ptr();
        // SAFETY: both arrays have the advertised capacity.
        check(
            unsafe { (self.query)(null_mut(), &mut desc.header) },
            "query provider names",
        )?;
        if count as usize > capacity {
            return Err("provider count grew during enumeration".into());
        }
        Ok(ids
            .into_iter()
            .zip(names)
            .take(count as usize)
            .filter_map(|(id, name)| {
                if name.is_null() {
                    return None;
                }
                // SAFETY: SDK-owned terminated provider name, copied before unload.
                Some((
                    id,
                    unsafe { CStr::from_ptr(name) }
                        .to_string_lossy()
                        .into_owned(),
                ))
            })
            .collect())
    }
}

pub fn check(code: u32, operation: &str) -> Result<(), String> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("FidelityFX {operation}: code {code}"))
    }
}

/// Version ordering is numeric: 3.1.10 is newer than 3.1.9. Suffixes in
/// SDK display names are allowed; a different major is never substituted.
pub fn version(name: &str) -> Option<[u32; 3]> {
    let end = name
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(name.len());
    let mut parts = name[..end].split('.');
    let result = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_versions_are_numeric_and_do_not_accept_prefix_collisions() {
        assert!(version("3.1.10") > version("3.1.9"));
        assert_eq!(version("4.1.2 (driver)"), Some([4, 1, 2]));
        assert_ne!(version("4.1.20"), Some([4, 1, 2]));
        assert_eq!(version("unexpected"), None);
    }
}
