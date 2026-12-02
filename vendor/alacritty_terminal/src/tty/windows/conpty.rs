use log::{info, warn};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{Error, Read, Result};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::{mem, ptr};

use sha2::{Digest, Sha256};
use windows_sys::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE, S_OK};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_READ,
};
use windows_sys::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::core::{HRESULT, PWSTR};

use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    STARTUPINFOW, UpdateProcThreadAttribute,
};

use crate::event::{OnResize, WindowSize};
use crate::tty::Options;
use crate::tty::windows::blocking::{UnblockedReader, UnblockedWriter};
use crate::tty::windows::child::ChildExitWatcher;
use crate::tty::windows::{Pty, cmdline, win32_string};

const PIPE_CAPACITY: usize = crate::event_loop::READ_BUFFER_SIZE;

/// The system API remains available for unpackaged developer builds.
/// The official redistributable is pinned and loaded by absolute path only.
type CreatePseudoConsoleFn =
    unsafe extern "system" fn(COORD, HANDLE, HANDLE, u32, *mut HPCON) -> HRESULT;
type ResizePseudoConsoleFn = unsafe extern "system" fn(HPCON, COORD) -> HRESULT;
type ClosePseudoConsoleFn = unsafe extern "system" fn(HPCON);

struct ConptyApi {
    create: CreatePseudoConsoleFn,
    resize: ResizePseudoConsoleFn,
    close: ClosePseudoConsoleFn,
    _module: Option<RuntimeModule>,
}

// Microsoft.Windows.Console.ConPTY 1.25.261109001 (win-x64, MIT).
// Both files must match, including the console host that the DLL will spawn.
const DLL_SHA256: &str = "e971856f89748dc3b458125e9afdd79b5e9574a7c937676116d3cbbd3b71f492";
const HOST_SHA256: &str = "b17e48b07ef153b420f0a6e178bacd31fb4c3390e21ae746586213fc0719a775";

struct RuntimeModule {
    handle: HMODULE,
    // Deny writes/deletes while the module and its adjacent host are in use.
    _files: [File; 3],
}

impl Drop for RuntimeModule {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.handle);
        }
    }
}

fn checked_file(path: &Path, size: u64, expected: &str) -> Result<File> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_file()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || metadata.len() != size
    {
        return Err(Error::other(format!(
            "invalid pinned ConPTY file: {}",
            path.display()
        )));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || metadata.len() != size
    {
        return Err(Error::other("ConPTY file changed before opening"));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    (&mut file).take(size + 1).read_to_end(&mut bytes)?;
    let actual = format!("{:x}", Sha256::digest(&bytes));
    if bytes.len() as u64 != size || actual != expected {
        return Err(Error::other(format!(
            "ConPTY runtime hash mismatch: {}",
            path.display()
        )));
    }
    Ok(file)
}

impl ConptyApi {
    fn new(runtime: Option<&Path>) -> Result<Self> {
        if let Some(directory) = runtime {
            if !directory.is_absolute()
                || std::fs::symlink_metadata(directory)?.file_attributes()
                    & FILE_ATTRIBUTE_REPARSE_POINT
                    != 0
            {
                return Err(Error::other(
                    "ConPTY runtime must be an absolute, non-reparse directory",
                ));
            }
            // Hold a directory handle without delete-sharing as well as the
            // checked files. The runtime is an application-owned directory;
            // do not load adjacent arbitrary DLLs via loader search paths.
            let dir = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(directory)?;
            let meta = dir.metadata()?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(Error::other("ConPTY directory changed before opening"));
            }
            let dll = directory.join("conpty.dll");
            let host = directory.join("OpenConsole.exe");
            let files = [
                dir,
                checked_file(&dll, 119608, DLL_SHA256)?,
                checked_file(&host, 1089336, HOST_SHA256)?,
            ];
            let handle = unsafe {
                LoadLibraryExW(
                    win32_string(&dll).as_ptr(),
                    ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
            };
            if handle.is_null() {
                return Err(Error::last_os_error());
            }
            let module = RuntimeModule {
                handle,
                _files: files,
            };
            let symbol = |name: &[u8]| unsafe {
                GetProcAddress(handle, name.as_ptr())
                    .ok_or_else(|| Error::other("missing pinned ConPTY export"))
            };
            let create = unsafe {
                mem::transmute::<_, CreatePseudoConsoleFn>(symbol(b"ConptyCreatePseudoConsole\0")?)
            };
            let resize = unsafe {
                mem::transmute::<_, ResizePseudoConsoleFn>(symbol(b"ConptyResizePseudoConsole\0")?)
            };
            let close = unsafe {
                mem::transmute::<_, ClosePseudoConsoleFn>(symbol(b"ConptyClosePseudoConsole\0")?)
            };
            info!("Using pinned Microsoft ConPTY 1.25.261109001");
            return Ok(Self {
                create,
                resize,
                close,
                _module: Some(module),
            });
        }
        info!("Using Windows API for pseudoconsole");
        Ok(Self {
            create: CreatePseudoConsole,
            resize: ResizePseudoConsole,
            close: ClosePseudoConsole,
            _module: None,
        })
    }
}

struct AttributeList(Box<[usize]>);
impl Drop for AttributeList {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) }
    }
}

/// RAII Pseudoconsole.
pub struct Conpty {
    pub handle: HPCON,
    api: ConptyApi,
}

impl Drop for Conpty {
    fn drop(&mut self) {
        // XXX: This will block until the conout pipe is drained. Will cause a deadlock if the
        // conout pipe has already been dropped by this point.
        //
        // See PR #3084 and https://docs.microsoft.com/en-us/windows/console/closepseudoconsole.
        unsafe { (self.api.close)(self.handle) }
    }
}

// The ConPTY handle can be sent between threads.
unsafe impl Send for Conpty {}

pub fn new(config: &Options, window_size: WindowSize) -> Result<Pty> {
    let api = ConptyApi::new(config.conpty_runtime.as_deref())?;
    let mut pty_handle: HPCON = 0;

    // Passing 0 as the size parameter allows the "system default" buffer
    // size to be used. There may be small performance and memory advantages
    // to be gained by tuning this in the future, but it's likely a reasonable
    // start point.
    let (conout, conout_pty_handle) = miow::pipe::anonymous(0)?;
    let (conin_pty_handle, conin) = miow::pipe::anonymous(0)?;

    // Create the Pseudo Console, using the pipes.
    let result = unsafe {
        (api.create)(
            window_size.into(),
            conin_pty_handle.as_raw_handle() as HANDLE,
            conout_pty_handle.as_raw_handle() as HANDLE,
            0,
            &mut pty_handle as *mut _,
        )
    };

    if result != S_OK {
        return Err(Error::other(format!(
            "CreatePseudoConsole failed: HRESULT {result:#x}"
        )));
    }
    // The pseudoconsole owns its duplicates, not these caller handles.
    drop(conin_pty_handle);
    drop(conout_pty_handle);
    let conin = UnblockedWriter::new(conin, PIPE_CAPACITY);
    let conout = UnblockedReader::new(conout, PIPE_CAPACITY);
    let conpty = Conpty {
        handle: pty_handle,
        api,
    };

    let mut success;

    // Prepare child process startup info.

    let mut size: usize = 0;

    let mut startup_info_ex: STARTUPINFOEXW = unsafe { mem::zeroed() };

    startup_info_ex.StartupInfo.lpTitle = std::ptr::null_mut() as PWSTR;

    startup_info_ex.StartupInfo.cb = mem::size_of::<STARTUPINFOEXW>() as u32;

    // Setting this flag but leaving all the handles as default (null) ensures the
    // PTY process does not inherit any handles from this Alacritty process.
    startup_info_ex.StartupInfo.dwFlags |= STARTF_USESTDHANDLES;

    // Create the appropriately sized thread attribute list.
    unsafe {
        let failure =
            InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size as *mut usize) > 0;

        // This call was expected to return false.
        if failure {
            return Err(Error::last_os_error());
        }
    }

    let mut attr_list = vec![0usize; size.div_ceil(mem::size_of::<usize>())].into_boxed_slice();
    startup_info_ex.lpAttributeList = attr_list.as_mut_ptr().cast();

    unsafe {
        success = InitializeProcThreadAttributeList(
            startup_info_ex.lpAttributeList,
            1,
            0,
            &mut size as *mut usize,
        ) > 0;

        if !success {
            return Err(Error::last_os_error());
        }
    }
    // Initialized lists require explicit deletion before their storage is freed.
    let _attribute_list = AttributeList(attr_list);

    // Set thread attribute list's Pseudo Console to the specified ConPTY.
    unsafe {
        success = UpdateProcThreadAttribute(
            startup_info_ex.lpAttributeList,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            pty_handle as *mut std::ffi::c_void,
            mem::size_of::<HPCON>(),
            ptr::null_mut(),
            ptr::null_mut(),
        ) > 0;

        if !success {
            return Err(Error::last_os_error());
        }
    }

    // Prepare child process creation arguments.
    let mut cmdline = win32_string(&cmdline(config));
    let cwd = config.working_directory.as_ref().map(win32_string);
    let mut creation_flags = EXTENDED_STARTUPINFO_PRESENT;
    let custom_env_block = convert_custom_env(&config.env);
    let custom_env_block_pointer = match &custom_env_block {
        Some(custom_env_block) => {
            creation_flags |= CREATE_UNICODE_ENVIRONMENT;
            custom_env_block.as_ptr() as *mut std::ffi::c_void
        }
        None => ptr::null_mut(),
    };

    let mut proc_info: PROCESS_INFORMATION = unsafe { mem::zeroed() };
    unsafe {
        success = CreateProcessW(
            ptr::null(),
            cmdline.as_mut_ptr() as PWSTR,
            ptr::null_mut(),
            ptr::null_mut(),
            false as i32,
            creation_flags,
            custom_env_block_pointer,
            cwd.as_ref().map_or_else(ptr::null, |s| s.as_ptr()),
            &mut startup_info_ex.StartupInfo as *mut STARTUPINFOW,
            &mut proc_info as *mut PROCESS_INFORMATION,
        ) > 0;

        if !success {
            return Err(Error::last_os_error());
        }
    }

    // SAFETY: CreateProcessW returned two newly owned handles.
    let process = unsafe { OwnedHandle::from_raw_handle(proc_info.hProcess) };
    let _thread = unsafe { OwnedHandle::from_raw_handle(proc_info.hThread) };
    let child_watcher = ChildExitWatcher::new(process.as_raw_handle())?;

    Ok(Pty::new(conpty, conout, conin, child_watcher))
}

// Windows environment variables are case-insensitive, and the caller is responsible for
// deduplicating environment variables, so do that here while converting.
//
// https://learn.microsoft.com/en-us/previous-versions/troubleshoot/windows/win32/createprocess-cannot-eliminate-duplicate-variables#environment-variables
fn convert_custom_env(custom_env: &HashMap<String, String>) -> Option<Vec<u16>> {
    // Windows inherits parent's env when no `lpEnvironment` parameter is specified.
    if custom_env.is_empty() {
        return None;
    }

    let mut converted_block = Vec::new();
    let mut all_env_keys = HashSet::new();
    for (custom_key, custom_value) in custom_env {
        let custom_key_os = OsStr::new(custom_key);
        if all_env_keys.insert(custom_key_os.to_ascii_uppercase()) {
            add_windows_env_key_value_to_block(
                &mut converted_block,
                custom_key_os,
                OsStr::new(&custom_value),
            );
        } else {
            warn!(
                "Omitting environment variable pair with duplicate key: \
                 '{custom_key}={custom_value}'"
            );
        }
    }

    // Pull the current process environment after, to avoid overwriting the user provided one.
    for (inherited_key, inherited_value) in std::env::vars_os() {
        if all_env_keys.insert(inherited_key.to_ascii_uppercase()) {
            add_windows_env_key_value_to_block(
                &mut converted_block,
                &inherited_key,
                &inherited_value,
            );
        }
    }

    converted_block.push(0);
    Some(converted_block)
}

// According to the `lpEnvironment` parameter description:
// https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessa#parameters
//
// > An environment block consists of a null-terminated block of null-terminated strings. Each
// string is in the following form:
// >
// > name=value\0
fn add_windows_env_key_value_to_block(block: &mut Vec<u16>, key: &OsStr, value: &OsStr) {
    block.extend(key.encode_wide());
    block.push('=' as u16);
    block.extend(value.encode_wide());
    block.push(0);
}

impl OnResize for Conpty {
    fn on_resize(&mut self, window_size: WindowSize) {
        let result = unsafe { (self.api.resize)(self.handle, window_size.into()) };
        if result != S_OK {
            warn!("ResizePseudoConsole failed: HRESULT {result:#x}");
        }
    }
}

impl From<WindowSize> for COORD {
    fn from(window_size: WindowSize) -> Self {
        let lines = window_size.num_lines;
        let columns = window_size.num_cols;
        COORD {
            X: columns as i16,
            Y: lines as i16,
        }
    }
}
