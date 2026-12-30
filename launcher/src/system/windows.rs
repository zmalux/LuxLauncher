//! The Windows side of `system`.

use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HLOCAL, HWND, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, MB_ICONERROR, MessageBoxW, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

use super::Kinds;
use crate::core::job::Result;

pub fn total_memory_mb() -> Option<i32> {
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: the structure says its own size.
    unsafe { GlobalMemoryStatusEx(&mut memory) }.ok()?;
    Some((memory.ullTotalPhys >> 20) as i32)
}

/// Encrypts for the current Windows user (DPAPI), as the older launcher did.
pub fn protect(clear: &[u8]) -> Option<Vec<u8>> {
    crypt(clear, true)
}

pub fn unprotect(hidden: &[u8]) -> Option<Vec<u8>> {
    crypt(hidden, false)
}

fn crypt(data: &[u8], hide: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: Windows only reads the input, and fills the output with memory that is freed below.
    unsafe {
        if hide { CryptProtectData(&input, None, None, None, None, 0, &mut output) } else { CryptUnprotectData(&input, None, None, None, None, 0, &mut output) }.ok()?;
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Some(result)
    }
}

pub fn hide_window(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW.0);
}

/// Sends a file or folder to the Recycle Bin.
pub fn recycle(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    // The list of files ends with two zeros.
    let names: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(names.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16, ..Default::default() };
    // SAFETY: the names live until the call returns.
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 || operation.fAnyOperationsAborted.as_bool() || path.exists() {
        return Err("O Windows não conseguiu mandar para a Lixeira. Feche o que estiver usando estes arquivos e tente de novo.".into());
    }
    Ok(())
}

/// Opens a folder, file or web page with the program Windows uses for it.
pub fn open(path: &str) -> bool {
    // SAFETY: both texts live until the call returns.
    let code = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL) };
    code.0 as usize > 32
}

fn dialog(title: &str, kinds: Kinds) -> rfd::FileDialog {
    rfd::FileDialog::new().set_title(title).add_filter(kinds.0, kinds.1)
}

pub fn pick_files(title: &str, kinds: Kinds, many: bool) -> Vec<PathBuf> {
    let dialog = dialog(title, kinds);
    if many { dialog.pick_files().unwrap_or_default() } else { dialog.pick_file().into_iter().collect() }
}

pub fn pick_target(title: &str, kinds: Kinds, name: &str) -> Option<PathBuf> {
    dialog(title, kinds).set_file_name(name).save_file()
}

/// Puts a text on the clipboard. It fails while another program is using it.
pub fn copy(text: &str) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const UNICODE: u32 = 13;
    let wide: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    // SAFETY: the memory has room for the whole text, and belongs to Windows once SetClipboardData takes it.
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let done = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).is_ok_and(|memory| {
            let place = GlobalLock(memory).cast::<u16>();
            if !place.is_null() {
                place.copy_from_nonoverlapping(wide.as_ptr(), wide.len());
                let _ = GlobalUnlock(memory);
                if SetClipboardData(UNICODE, Some(HANDLE(memory.0))).is_ok() {
                    return true;
                }
            }
            let _ = GlobalFree(Some(memory));
            false
        });
        let _ = CloseClipboard();
        done
    }
}

/// For an error so early that there is no window to show it in.
pub fn complain(text: &str) {
    // SAFETY: both texts live until the call returns.
    unsafe { MessageBoxW(None::<HWND>, &HSTRING::from(text), w!("LuxLauncher"), MB_ICONERROR) };
}

/// Whether this is the only launcher open with this name. If another is, it is asked to come back to the front.
/// `called` runs, in this launcher, each time another one tries to open.
pub fn is_first(name: &str, called: impl Fn() + Send + 'static) -> bool {
    // SAFETY: the event stays open while the program runs.
    unsafe {
        let event = CreateEventW(None, false, false, &HSTRING::from(format!(r"Local\{name}")));
        let another = GetLastError() == ERROR_ALREADY_EXISTS;
        let Ok(event) = event else { return true };
        if another {
            // Windows only lets a program take the front when the one that has it agrees.
            let _ = AllowSetForegroundWindow(u32::MAX);
            let _ = SetEvent(event);
            return false;
        }
        let event = event.0 as usize;
        let _ = std::thread::Builder::new().stack_size(128 << 10).spawn(move || {
            while WaitForSingleObject(windows::Win32::Foundation::HANDLE(event as _), INFINITE).0 == 0 {
                called();
            }
        });
        true
    }
}
