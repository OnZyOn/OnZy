//! Per-user Windows Credential Manager entries for explicitly connected models.
use std::io::{Error, Result};
use windows_sys::Win32::Security::Credentials::*;

fn target(service: &str, id: &str) -> Vec<u16> {
    format!("{service}/{id}")
        .encode_utf16()
        .chain([0])
        .collect()
}
pub fn get_generic_password(service: &str, id: &str) -> Result<Vec<u8>> {
    let mut entry = std::ptr::null_mut();
    // CredRead allocates one buffer containing the entry and blob. Copy before freeing it.
    unsafe {
        if CredReadW(
            target(service, id).as_ptr(),
            CRED_TYPE_GENERIC,
            0,
            &mut entry,
        ) == 0
        {
            return Err(Error::last_os_error());
        }
        let data = if (*entry).CredentialBlobSize == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(
                (*entry).CredentialBlob,
                (*entry).CredentialBlobSize as usize,
            )
            .to_vec()
        };
        CredFree(entry.cast());
        Ok(data)
    }
}
pub fn set_generic_password(service: &str, id: &str, data: &[u8]) -> Result<()> {
    let mut name = target(service, id);
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        CredentialBlobSize: u32::try_from(data.len()).map_err(Error::other)?,
        CredentialBlob: data.as_ptr().cast_mut(),
        ..Default::default()
    };
    // Synchronous call, name and data live through it.
    if unsafe { CredWriteW(&entry, 0) } == 0 {
        return Err(Error::last_os_error());
    }
    Ok(())
}
pub fn delete_generic_password(service: &str, id: &str) -> Result<()> {
    if unsafe { CredDeleteW(target(service, id).as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let error = Error::last_os_error();
        if error.raw_os_error() != Some(1168) {
            return Err(error);
        }
    }
    Ok(())
}
