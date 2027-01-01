#![allow(non_snake_case)]

//! 托盘图标（Win32，独立线程 + 隐藏消息窗口）。点击事件通过 mpsc 送给 cpui 的 App::update。

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::sys::to_wide;

const WM_TRAY: u32 = WM_APP + 1;
static HWND_TRAY: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy, Debug)]
pub enum TrayMsg {
    Show,
    OpenLog,
    Quit,
}

thread_local! {
    static TX: RefCell<Option<Sender<TrayMsg>>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: RefCell<u32> = const { RefCell::new(0) };
}

pub fn spawn(tx: Sender<TrayMsg>) {
    std::thread::Builder::new()
        .name("tray".into())
        .spawn(move || run(tx))
        .ok();
}

/// 退出时移除图标并结束托盘线程
pub fn request_quit() {
    let h = HWND_TRAY.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(HWND(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

fn add_icon(hwnd: HWND) {
    unsafe {
        let icon = crate::icon::load_tray_icon(&crate::app::app().data_dir.join("app.ico"));
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            ..Default::default()
        };
        nid.hIcon = icon.unwrap_or_default();
        let tip = to_wide("Family Next");
        let n = tip.len().min(128);
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn send(m: TrayMsg) {
    TX.with(|t| {
        if let Some(tx) = t.borrow().as_ref() {
            let _ = tx.send(m);
        }
    });
    crate::ui::wake();
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let created = TASKBAR_CREATED.with(|c| *c.borrow());
    if created != 0 && msg == created {
        add_icon(hwnd); // explorer 重启后图标会丢，重新添加
        return LRESULT(0);
    }
    match msg {
        WM_TRAY => {
            match lp.0 as u32 & 0xFFFF {
                WM_LBUTTONDBLCLK | WM_LBUTTONUP => send(TrayMsg::Show),
                WM_RBUTTONUP => {
                    if let Ok(m) = CreatePopupMenu() {
                        let show = to_wide(crate::tr!("显示主界面", "Show main window"));
                        let open_log = to_wide(crate::tr!("打开日志", "Open log"));
                        let exit = to_wide(crate::tr!("退出程序", "Exit"));
                        let sep = to_wide("");
                        let _ = AppendMenuW(m, MF_STRING, 1, PCWSTR(show.as_ptr()));
                        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR(sep.as_ptr()));
                        let _ = AppendMenuW(m, MF_STRING, 3, PCWSTR(open_log.as_ptr()));
                        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR(sep.as_ptr()));
                        let _ = AppendMenuW(m, MF_STRING, 4, PCWSTR(exit.as_ptr()));
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = SetForegroundWindow(hwnd);
                        let cmd = TrackPopupMenu(
                            m,
                            TPM_RETURNCMD | TPM_RIGHTBUTTON,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            None,
                        )
                        .0;
                        let _ = DestroyMenu(m);
                        match cmd {
                            1 => send(TrayMsg::Show),
                            3 => send(TrayMsg::OpenLog),
                            4 => send(TrayMsg::Quit),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn run(tx: Sender<TrayMsg>) {
    unsafe {
        let hinst = HINSTANCE(GetModuleHandleW(None).unwrap().0);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: w!("FamilyNextTrayWnd"),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("FamilyNextTrayWnd"),
            w!(""),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        );
        HWND_TRAY.store(hwnd.0 as isize, Ordering::SeqCst);
        TX.with(|t| *t.borrow_mut() = Some(tx));
        TASKBAR_CREATED.with(|c| *c.borrow_mut() = RegisterWindowMessageW(w!("TaskbarCreated")));
        add_icon(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
