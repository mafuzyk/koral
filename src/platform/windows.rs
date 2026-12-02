//! Windows identity and security descriptors. All API failures fail closed.
use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
    IsValidSid, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SetFileSecurityW,
    TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER, TokenIntegrityLevel,
    TokenSessionId, TokenUser,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

pub fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

/// Convert a newly acquired kernel handle into an owned handle.
///
/// # Safety
/// A non-null, non-invalid handle must be valid, non-pseudo and uniquely owned.
pub(crate) unsafe fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: caller transfers ownership of a valid, non-pseudo handle.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub sid: String,
    pub session: u32,
    pub integrity: u32,
}

fn token(process: HANDLE) -> io::Result<OwnedHandle> {
    let mut handle = null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut handle) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: OpenProcessToken returned a new handle.
    unsafe { owned(handle) }
}

// Allocate with native pointer alignment; TOKEN_USER contains a pointer into this buffer.
fn token_info(token: &OwnedHandle, class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<usize>> {
    let mut len = 0;
    unsafe { GetTokenInformation(token.as_raw_handle(), class, null_mut(), 0, &mut len) };
    if len == 0 || len > 1024 * 1024 {
        return Err(io::Error::last_os_error());
    }
    let mut data = vec![0usize; (len as usize).div_ceil(size_of::<usize>())];
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            class,
            data.as_mut_ptr().cast(),
            len,
            &mut len,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(data)
}

fn sid_string(sid: PSID) -> io::Result<String> {
    let mut string = null_mut();
    if unsafe { ConvertSidToStringSidW(sid, &mut string) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut len = 0;
    unsafe {
        while *string.add(len) != 0 {
            len += 1;
        }
        let result = String::from_utf16_lossy(std::slice::from_raw_parts(string, len));
        LocalFree(string.cast());
        Ok(result)
    }
}

impl Identity {
    pub fn current() -> io::Result<Self> {
        Self::from_token(&token(unsafe { GetCurrentProcess() })?)
    }
    pub fn process(pid: u32) -> io::Result<Self> {
        let process = unsafe { owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)) }?;
        Self::from_token(&token(process.as_raw_handle())?)
    }
    pub fn from_token(token: &OwnedHandle) -> io::Result<Self> {
        let user = token_info(token, TokenUser)?;
        let sid = sid_string(unsafe { (*(user.as_ptr().cast::<TOKEN_USER>())).User.Sid })?;
        let session = token_info(token, TokenSessionId)?;
        let session = unsafe { *session.as_ptr().cast::<u32>() };
        let label = token_info(token, TokenIntegrityLevel)?;
        let integrity_sid = unsafe {
            (*(label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()))
                .Label
                .Sid
        };
        let integrity = unsafe {
            if IsValidSid(integrity_sid) == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid integrity SID",
                ));
            }
            let count = *GetSidSubAuthorityCount(integrity_sid);
            if count == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "empty integrity SID",
                ));
            }
            *GetSidSubAuthority(integrity_sid, u32::from(count - 1))
        };
        Ok(Self {
            sid,
            session,
            integrity,
        })
    }
}

pub struct Descriptor(PSECURITY_DESCRIPTOR);
impl Descriptor {
    pub fn new(sddl: &str) -> io::Result<Self> {
        let mut sd = null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(sddl).as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(sd))
    }
    pub fn as_ptr(&self) -> PSECURITY_DESCRIPTOR {
        self.0
    }
}
impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0.cast());
        }
    }
}

pub fn protect_path(path: &Path, directory: bool) -> io::Result<()> {
    // The app only owns its private directories/files. Refuse reparse links.
    use std::os::windows::fs::MetadataExt;
    if std::fs::symlink_metadata(path)?.file_attributes() & 0x400 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "refusing reparse point",
        ));
    }
    let user = Identity::current()?;
    let flags = if directory { "OICI" } else { "" };
    let sd = Descriptor::new(&format!(
        "D:P(A;{flags};FA;;;{})(A;{flags};FA;;;SY)",
        user.sid
    ))?;
    if unsafe {
        SetFileSecurityW(
            wide(path.as_os_str()).as_ptr(),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            sd.as_ptr(),
        )
    } == 0
    {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Only DOS drive and ordinary UNC paths are shell targets, not device paths.
pub fn file_path_kind(path: &Path) -> Option<bool> {
    use std::path::{Component, Prefix};
    if !path.is_absolute() {
        return None;
    }
    let remote = match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(_) => false,
            Prefix::UNC(host, share) => {
                let host = host.to_str()?;
                if !host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
                    || host == "."
                    || host == ".."
                    || !valid_file_component(share.to_str()?)
                {
                    return None;
                }
                true
            }
            _ => return None,
        },
        _ => return None,
    };
    let raw = path.to_str()?;
    if raw.chars().any(char::is_control)
        || raw.contains(['"', '*', '?', '<', '>', '|'])
        || raw
            .bytes()
            .enumerate()
            .any(|(i, b)| b == b':' && (remote || i != 1))
    {
        return None;
    }
    // Inspect the original spelling: components() removes some dot segments.
    let tail = if remote {
        raw.trim_start_matches(['\\', '/'])
    } else {
        raw.get(2..)?
    };
    let mut parts = tail.split(['\\', '/']).filter(|part| !part.is_empty());
    if remote {
        parts.next()?;
        parts.next()?;
    }
    for part in parts {
        if !valid_file_component(part) {
            return None;
        }
    }
    Some(remote)
}

fn valid_file_component(part: &str) -> bool {
    // Reject ambiguous Win32 normalization rather than revealing a different
    // target. Ordinary internal spaces, Unicode and extensions remain valid.
    if part.is_empty() || part.ends_with([' ', '.']) || part == "." || part == ".." {
        return false;
    }
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    if let Some(suffix) = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        && matches!(
            suffix,
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        )
    {
        return false;
    }
    true
}

pub fn file_uri(path: &Path) -> Option<String> {
    let remote = file_path_kind(path)?;
    let path = path.to_str()?.replace('\\', "/");
    let mut encoded = String::new();
    use std::fmt::Write;
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b':' | b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            write!(&mut encoded, "%{byte:02X}").ok()?;
        }
    }
    Some(if remote {
        format!("file:{encoded}")
    } else {
        format!("file:///{encoded}")
    })
}

fn path_from_file_uri(uri: &str) -> io::Result<std::path::PathBuf> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "invalid Windows file URI");
    let (scheme, rest) = uri.split_once(':').ok_or_else(invalid)?;
    if !scheme.eq_ignore_ascii_case("file") {
        return Err(invalid());
    }
    let rest = rest.strip_prefix("//").ok_or_else(invalid)?;
    let (host, path) = rest.split_once('/').ok_or_else(invalid)?;
    if host.contains(['\\', '%', ':', '?', '#']) || path.contains(['\\', '?', '#']) {
        return Err(invalid());
    }
    // localhost is a local authority only for a drive-qualified path;
    // localhost/share/file is an ordinary UNC path, not a relative DOS path.
    let drive_path = path
        .as_bytes()
        .get(..3)
        .is_some_and(|b| b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/');
    let raw = if host.is_empty() || (host.eq_ignore_ascii_case("localhost") && drive_path) {
        path.to_owned()
    } else {
        format!("//{host}/{path}")
    };
    let mut bytes = Vec::with_capacity(raw.len());
    let mut input = raw.bytes();
    while let Some(byte) = input.next() {
        if byte == b'%' {
            let a = input
                .next()
                .and_then(|b| char::from(b).to_digit(16))
                .ok_or_else(invalid)?;
            let b = input
                .next()
                .and_then(|b| char::from(b).to_digit(16))
                .ok_or_else(invalid)?;
            bytes.push((a * 16 + b) as u8);
        } else {
            bytes.push(byte);
        }
    }
    let text = String::from_utf8(bytes).map_err(|_| invalid())?;
    if text.chars().any(char::is_control) || text.contains(['\\', '"', '*', '?', '<', '>', '|']) {
        return Err(invalid());
    }
    let path = std::path::PathBuf::from(text.replace('/', "\\"));
    let remote = file_path_kind(&path).ok_or_else(invalid)?;
    if remote != (!host.is_empty() && !(host.eq_ignore_ascii_case("localhost") && drive_path)) {
        return Err(invalid());
    }
    Ok(path)
}

/// File links reveal the target in Explorer, never execute its file association.
fn reveal_file(path: &Path) -> io::Result<()> {
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    let hr = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
    if hr < 0 {
        return Err(io::Error::other(format!("COM initialization: {hr:#x}")));
    }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    let _com = Com;
    let pidl = unsafe { ILCreateFromPathW(wide(path.as_os_str()).as_ptr()) };
    if pidl.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "cannot resolve file link",
        ));
    }
    let hr = unsafe { SHOpenFolderAndSelectItems(pidl, 0, null(), 0) };
    unsafe { ILFree(pidl) };
    if hr < 0 {
        Err(io::Error::other(format!(
            "Explorer selection failed: {hr:#x}"
        )))
    } else {
        Ok(())
    }
}

pub fn open_uri(uri: &str) -> io::Result<()> {
    if uri.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "control character in URI",
        ));
    }
    let scheme = uri.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    match scheme.as_deref() {
        Some("file") => return reveal_file(&path_from_file_uri(uri)?),
        Some("http" | "https" | "mailto") => {}
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported URI scheme",
            ));
        }
    }
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(uri).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        Err(io::Error::other(format!(
            "ShellExecuteW failed ({})",
            result as isize
        )))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_file_uris_round_trip_drive_unc_and_unicode() {
        for text in [
            r"C:\Some dir\ação #1.rs",
            r"\\server\share\file %25.txt",
            r"\\localhost\share\file",
            r"C:\",
            r"C:\console\COM10.txt",
            r"C:\NULled.txt",
        ] {
            let path = Path::new(text);
            let uri = file_uri(path).unwrap();
            assert!(!uri.contains(' '));
            assert_eq!(path_from_file_uri(&uri).unwrap(), path);
        }
        for uri in [
            "file:///C:/a%00b",
            "file:///C:/a:stream",
            "file://./pipe/koral",
            "file:///C:/bad%ZZ",
            "file:///relative",
            "file:///C:/a?query",
        ] {
            assert!(path_from_file_uri(uri).is_err(), "{uri}");
        }
        assert!(file_uri(Path::new(r"\\?\C:\device")).is_none());
        assert_eq!(
            path_from_file_uri("file://localhost/C:/safe.txt").unwrap(),
            Path::new(r"C:\safe.txt")
        );
    }

    #[test]
    fn rejects_dos_aliases_and_ambiguous_normalization_in_both_directions() {
        for (path, uri) in [
            (r"C:\NUL", "file:///C:/NUL"),
            (r"C:\dir\COM1.txt", "file:///C:/dir/COM1.txt"),
            (r"C:\AUX .txt", "file:///C:/AUX%20.txt"),
            (r"C:\LPT¹.log", "file:///C:/LPT%C2%B9.log"),
            (r"C:\CONIN$", "file:///C:/CONIN%24"),
            (r"C:\dir.\file", "file:///C:/dir./file"),
            (r"C:\dir \file", "file:///C:/dir%20/file"),
            (r"C:\dir\..\file", "file:///C:/dir/../file"),
            (
                r"\\localhost\share\PRN.txt",
                "file://localhost/share/PRN.txt",
            ),
            (r"C:\file:stream", "file:///C:/file:stream"),
        ] {
            assert!(file_uri(Path::new(path)).is_none(), "{path}");
            assert!(path_from_file_uri(uri).is_err(), "{uri}");
        }
        assert!(path_from_file_uri("file:////server/share/file").is_err());
    }
}
