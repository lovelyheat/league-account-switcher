//! The only `unsafe` code in the rewrite: Windows' per-user encryption (DPAPI) and the current
//! process's Windows session id. Everything else stays `#![forbid(unsafe_code)]`.

#![cfg_attr(not(windows), forbid(unsafe_code))]

/// Encrypts `plain` so only this Windows user on this PC can decrypt it.
pub fn protect(plain: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
    imp::crypt(plain, entropy, true).ok_or_else(|| "Windows couldn't encrypt the sign-in.".into())
}

/// Decrypts what `protect` wrote, for the same user and entropy.
pub fn unprotect(sealed: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
    imp::crypt(sealed, entropy, false).ok_or_else(|| "Windows couldn't decrypt the saved sign-in.".into())
}

/// The Windows session this process runs in, so the app only touches its own user's programs.
pub fn session_id() -> Option<u32> {
    imp::session_id()
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            input: *const Blob,
            description: *const u16,
            entropy: *const Blob,
            reserved: *const c_void,
            prompt: *const c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *const Blob,
            description: *mut *mut u16,
            entropy: *const Blob,
            reserved: *const c_void,
            prompt: *const c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
        fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    }

    pub fn crypt(input: &[u8], entropy: &[u8], protect: bool) -> Option<Vec<u8>> {
        let input = Blob { len: u32::try_from(input.len()).ok()?, data: input.as_ptr().cast_mut() };
        let entropy = Blob { len: u32::try_from(entropy.len()).ok()?, data: entropy.as_ptr().cast_mut() };
        let mut out = Blob { len: 0, data: ptr::null_mut() };
        // SAFETY: the input blobs borrow live slices that DPAPI only reads; `out` receives a
        // LocalAlloc buffer that is copied, wiped and freed below.
        let ok = unsafe {
            if protect {
                CryptProtectData(
                    &input,
                    ptr::null(),
                    &entropy,
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            } else {
                let none = ptr::null_mut();
                CryptUnprotectData(
                    &input,
                    none,
                    &entropy,
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            }
        };
        if ok == 0 || out.data.is_null() {
            return None;
        }
        // SAFETY: on success DPAPI hands back `out.len` initialised bytes at `out.data`, which this
        // function owns until LocalFree.
        unsafe {
            let copy = std::slice::from_raw_parts(out.data, out.len as usize).to_vec();
            ptr::write_bytes(out.data, 0, out.len as usize);
            LocalFree(out.data.cast());
            Some(copy)
        }
    }

    pub fn session_id() -> Option<u32> {
        let mut id = 0;
        // SAFETY: plain out-parameter call on this process's own id.
        (unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut id) } != 0).then_some(id)
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn crypt(_: &[u8], _: &[u8], _: bool) -> Option<Vec<u8>> {
        None
    }

    pub fn session_id() -> Option<u32> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_needs_the_same_entropy() {
        let sealed = protect(b"sign-in", b"one").unwrap();
        assert_ne!(sealed, b"sign-in");
        assert_eq!(unprotect(&sealed, b"one").unwrap(), b"sign-in");
        assert!(unprotect(&sealed, b"two").is_err());
        assert!(unprotect(b"garbage", b"one").is_err());
    }

    #[test]
    fn knows_its_session() {
        assert!(session_id().is_some());
    }
}
