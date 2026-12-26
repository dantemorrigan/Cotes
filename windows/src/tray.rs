// Use the existing eframe window and its message loop. No polling thread.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::*, WindowsAndMessaging::*},
};
const CALLBACK: u32 = WM_APP + 141;
const ID: usize = 101;

// Portable installations often replace an older EXE at the same path.
// Tell shell icon providers about this item only, before showing our window.
pub fn refresh_exe_icon(exe: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEITEM as i32,
            SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
            path.as_ptr().cast(),
            null(),
        );
    }
}

fn notify(hwnd: HWND, action: u32) -> bool {
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of_val(&data) as u32;
        data.hWnd = hwnd;
        data.uID = ID as u32;
        data.uCallbackMessage = CALLBACK;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.hIcon = LoadIconW(GetModuleHandleW(null()), ID as *const u16);
        for (dst, ch) in data.szTip.iter_mut().zip("Cotes".encode_utf16()) {
            *dst = ch;
        }
        Shell_NotifyIconW(action, &data) != 0
    }
}
pub fn attach(cc: &eframe::CreationContext<'_>) -> bool {
    let Ok(window) = cc.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(raw) = window.as_raw() else {
        return false;
    };
    let hwnd = raw.hwnd.get() as HWND;
    unsafe {
        // winit sets ICON_SMALL for the title bar. Explorer requests ICON_BIG
        // separately for the taskbar. The shared resource lives until exit.
        let icon = LoadIconW(GetModuleHandleW(null()), ID as *const u16);
        if !icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, icon as LPARAM);
        }
        let restart = RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"));
        SetWindowSubclass(hwnd, Some(handler), ID, restart as usize) != 0 && notify(hwnd, NIM_ADD)
    }
}
unsafe extern "system" fn handler(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    restart: usize,
) -> LRESULT {
    unsafe {
        if msg == CALLBACK && w == id {
            match l as u32 {
                WM_LBUTTONUP => {
                    if IsIconic(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    }
                    SetForegroundWindow(hwnd);
                }
                WM_RBUTTONUP => {
                    let menu = CreatePopupMenu();
                    if !menu.is_null() {
                        AppendMenuW(
                            menu,
                            MF_STRING,
                            1,
                            if crate::lang::english() {
                                windows_sys::w!("Open Cotes")
                            } else {
                                windows_sys::w!("Открыть Cotes")
                            },
                        );
                        AppendMenuW(
                            menu,
                            MF_STRING,
                            2,
                            if crate::lang::english() {
                                windows_sys::w!("Quit")
                            } else {
                                windows_sys::w!("Выйти")
                            },
                        );
                        let mut pos = POINT { x: 0, y: 0 };
                        GetCursorPos(&mut pos);
                        SetForegroundWindow(hwnd);
                        let choice = TrackPopupMenu(
                            menu,
                            TPM_RETURNCMD | TPM_RIGHTBUTTON,
                            pos.x,
                            pos.y,
                            0,
                            hwnd,
                            null(),
                        );
                        DestroyMenu(menu);
                        match choice {
                            1 => {
                                if IsIconic(hwnd) != 0 {
                                    ShowWindow(hwnd, SW_RESTORE);
                                }
                                SetForegroundWindow(hwnd);
                            }
                            2 => {
                                PostMessageW(hwnd, WM_CLOSE, 0, 0);
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            return 0;
        }
        if restart != 0 && msg == restart as u32 {
            notify(hwnd, NIM_ADD);
        }
        if msg == WM_NCDESTROY {
            notify(hwnd, NIM_DELETE);
            RemoveWindowSubclass(hwnd, Some(handler), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}
