use anyhow::{Result, ensure};
use async_channel::Sender;
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::Path;
use std::sync::OnceLock;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{MOD_ALT, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_V},
        Shell::*,
        WindowsAndMessaging::*,
    },
};
use windows::core::{PCWSTR, w};

const TOGGLE: i32 = 0x5646;
const TRAY: u32 = WM_APP + 0x56;
const OPEN: u32 = WM_APP + 0x57;
static EVENTS: OnceLock<Sender<Command>> = OnceLock::new();
static TASKBAR: OnceLock<u32> = OnceLock::new();

pub enum Command {
    Toggle,
    Show,
    Quit,
}

pub struct Desktop {
    hwnd: HWND,
    previous: HWND,
    pub shortcut: bool,
    pub tray: bool,
}

impl Desktop {
    pub fn attach(window: &Window, tx: Sender<Command>) -> Result<Self> {
        let handle = HasWindowHandle::window_handle(window).map_err(|e| anyhow::anyhow!("{e}"))?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            anyhow::bail!("Нужно окно Windows")
        };
        let hwnd = HWND(handle.hwnd.get() as _);
        ensure!(EVENTS.set(tx).is_ok(), "Окно уже открыто");
        unsafe {
            let _ = TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            SetWindowSubclass(hwnd, Some(callback), 1, 0).ok()?;
            let shortcut =
                RegisterHotKey(Some(hwnd), TOGGLE, MOD_ALT | MOD_NOREPEAT, VK_V.0 as u32).is_ok();
            let tray = icon(hwnd, NIM_ADD);
            Ok(Self {
                hwnd,
                previous: HWND::default(),
                shortcut,
                tray,
            })
        }
    }

    pub fn foreground(&self) -> bool {
        unsafe {
            GetForegroundWindow() == self.hwnd
                && IsWindowVisible(self.hwnd).as_bool()
                && !IsIconic(self.hwnd).as_bool()
        }
    }

    pub fn show(&mut self) {
        unsafe {
            let old = GetForegroundWindow();
            if old != self.hwnd {
                self.previous = old;
            }
            let how = if IsIconic(self.hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindow(self.hwnd, how);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn hide(&mut self) {
        unsafe {
            let was_active = self.foreground();
            let how = if self.tray || self.shortcut {
                SW_HIDE
            } else {
                SW_MINIMIZE
            };
            let _ = ShowWindow(self.hwnd, how);
            if was_active
                && IsWindow(Some(self.previous)).as_bool()
                && IsWindowVisible(self.previous).as_bool()
            {
                let _ = SetForegroundWindow(self.previous);
            }
            self.previous = HWND::default();
        }
    }

    pub fn copy(&self, path: &Path) -> Result<()> {
        ensure!(
            path.is_absolute() && path.symlink_metadata()?.is_file(),
            "Файл недоступен"
        );
        let text = path
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Путь не поддерживается"))?;
        let _guard = clipboard_win::Clipboard::new_attempts_for(self.hwnd.0, 12)
            .map_err(|_| anyhow::anyhow!("Буфер обмена занят"))?;
        clipboard_win::raw::set_file_list_with(&[text], clipboard_win::options::DoClear)
            .map_err(|_| anyhow::anyhow!("Не удалось скопировать файл"))
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            if self.shortcut {
                let _ = UnregisterHotKey(Some(self.hwnd), TOGGLE);
            }
            icon(self.hwnd, NIM_DELETE);
            let _ = RemoveWindowSubclass(self.hwnd, Some(callback), 1);
        }
    }
}

pub fn reopen() -> bool {
    unsafe {
        let Ok(hwnd) = FindWindowW(w!("Zed::Window"), w!("RustFlicker")) else {
            return false;
        };
        PostMessageW(Some(hwnd), OPEN, WPARAM(0), LPARAM(0)).is_ok()
    }
}

fn icon(hwnd: HWND, message: NOTIFY_ICON_MESSAGE) -> bool {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            ..Default::default()
        };
        if message != NIM_DELETE {
            let Ok(module) = GetModuleHandleW(None) else {
                return false;
            };
            let resource = PCWSTR(std::ptr::without_provenance(1));
            let Ok(handle) = LoadIconW(Some(module.into()), resource) else {
                return false;
            };
            data.hIcon = handle;
            for (dst, ch) in data
                .szTip
                .iter_mut()
                .zip("RustFlicker   Alt+V".encode_utf16())
            {
                *dst = ch;
            }
        }
        Shell_NotifyIconW(message, &data).as_bool()
    }
}

fn emit(command: Command) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.try_send(command);
    }
}

fn tray_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(menu, MF_STRING, 1, w!("Открыть RustFlicker"));
        let _ = AppendMenuW(menu, MF_STRING, 2, w!("Выйти"));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        match choice.0 {
            1 => emit(Command::Show),
            2 => emit(Command::Quit),
            _ => {}
        }
    }
}

// Target only this window. Dispatch into GPUI after the native message has returned.
unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_HOTKEY if wp.0 == TOGGLE as usize => emit(Command::Toggle),
        OPEN => emit(Command::Show),
        TRAY => match lp.0 as u32 {
            WM_LBUTTONUP => emit(Command::Show),
            WM_RBUTTONUP => tray_menu(hwnd),
            _ => {}
        },
        m if m != 0 && Some(&m) == TASKBAR.get() => {
            icon(hwnd, NIM_ADD);
        }
        _ => return unsafe { DefSubclassProc(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
