//! DPAPI (`CryptProtectData`): encryption bound to the current Windows user.
//! Only this user on this machine can decrypt; no key is stored by Samtix.

use ::windows::Win32::Foundation::{HLOCAL, LocalFree};
use ::windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

use super::os_err;
use crate::Result;

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        // The APIs only read input blobs.
        pbData: data.as_ptr().cast_mut(),
    }
}

/// Copy the output blob and free it with `LocalFree`, as DPAPI requires.
fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: on success DPAPI returns `cbData` bytes at `pbData`, allocated
    // with LocalAlloc; they are copied here and freed exactly once.
    unsafe {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        v
    }
}

pub fn protect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    let input = blob(data);
    let extra = blob(entropy);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input blobs point to live slices for the duration of the
    // call; `out` receives a LocalAlloc'd buffer released by `take`.
    unsafe {
        CryptProtectData(
            &input,
            None,
            Some(&extra),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    }
    .map_err(os_err)?;
    Ok(take(out))
}

pub fn unprotect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    let input = blob(data);
    let extra = blob(entropy);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `protect`.
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&extra),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    }
    .map_err(os_err)?;
    Ok(take(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_wrong_entropy() {
        let secret = "سر secret".as_bytes();
        let enc = protect(secret, b"a").expect("protect");
        assert_ne!(enc.as_slice(), secret);
        assert_eq!(unprotect(&enc, b"a").expect("unprotect"), secret);
        assert!(unprotect(&enc, b"b").is_err());
        let mut bad = enc.clone();
        if let Some(b) = bad.last_mut() {
            *b ^= 0xff;
        }
        assert!(unprotect(&bad, b"a").is_err());
    }
}
