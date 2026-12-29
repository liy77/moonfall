//! Windows notification-area host. Window operations remain on the UI thread.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NOTIFYICONDATAW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CALLBACK: u32 = WM_APP + 31;
const OPEN: usize = 1001;
const HIDE: usize = 1002;
const RESTART: usize = 1003;
const QUIT: usize = 1004;
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static ICON: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static AVAILABLE: AtomicBool = AtomicBool::new(false);
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(std::iter::once(0)).collect()}
unsafe fn notify(hwnd:HWND, operation:u32)->bool {
    let mut data=NOTIFYICONDATAW::default();
    data.cbSize=std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd=hwnd; data.uID=1; data.uFlags=NIF_MESSAGE|NIF_ICON|NIF_TIP;
    data.uCallbackMessage=CALLBACK; data.hIcon=ICON.load(Ordering::SeqCst) as _;
    let tip=wide("MoonFall â€” clique para abrir");
    data.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(operation,&data)!=0
}
unsafe fn menu(hwnd:HWND) {
    let menu=CreatePopupMenu(); if menu.is_null(){return;}
    for (id,label) in [(OPEN,"Abrir MoonFall"),(HIDE,"Esconder janela"),(RESTART,"Reiniciar brain"),(QUIT,"Sair")] {
        let label=wide(label); AppendMenuW(menu,MF_STRING,id,label.as_ptr());
    }
    let mut point=POINT{x:0,y:0}; GetCursorPos(&mut point); SetForegroundWindow(hwnd);
    let choice=TrackPopupMenu(menu,TPM_RETURNCMD|TPM_RIGHTBUTTON,point.x,point.y,0,hwnd,std::ptr::null()) as usize;
    DestroyMenu(menu);
    match choice { OPEN=>crate::tray_host::on_toggle(1), HIDE=>crate::tray_host::HIDE_REQUEST.store(true,Ordering::SeqCst), RESTART=>crate::tray_host::on_restart(), QUIT=>crate::tray_host::on_quit(), _=>{} }
}
unsafe extern "system" fn wndproc(hwnd:HWND,msg:u32,w:WPARAM,l:LPARAM)->LRESULT {
    if msg == TASKBAR_CREATED.load(Ordering::SeqCst) && msg != 0 { AVAILABLE.store(notify(hwnd,NIM_ADD),Ordering::SeqCst); return 0; }
    match msg {
        CALLBACK => { match l as u32 { WM_LBUTTONUP|WM_LBUTTONDBLCLK => crate::tray_host::on_toggle(1), WM_RBUTTONUP|WM_CONTEXTMENU => menu(hwnd), _=>{} }; 0 }
        WM_CLOSE => { DestroyWindow(hwnd); 0 }
        WM_DESTROY => { notify(hwnd,NIM_DELETE); AVAILABLE.store(false,Ordering::SeqCst); WINDOW.store(0,Ordering::SeqCst); PostQuitMessage(0); 0 }
        _ => DefWindowProcW(hwnd,msg,w,l),
    }
}
pub fn available()->bool { AVAILABLE.load(Ordering::SeqCst) }
pub fn start(icon_path:PathBuf) {
    if available(){return;}
    let (tx,rx)=mpsc::sync_channel(1);
    std::thread::spawn(move || unsafe {
        let class=wide("MoonFallTrayWindow"); let module=GetModuleHandleW(std::ptr::null());
        let wc=WNDCLASSW { lpfnWndProc:Some(wndproc),hInstance:module,lpszClassName:class.as_ptr(),..Default::default() };
        RegisterClassW(&wc);
        let hwnd=CreateWindowExW(0,class.as_ptr(),class.as_ptr(),0,0,0,0,0,std::ptr::null_mut(),std::ptr::null_mut(),module,std::ptr::null());
        if hwnd.is_null(){let _=tx.send(false);return;}
        use std::os::windows::ffi::OsStrExt;
        let path:Vec<u16>=icon_path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut icon=LoadImageW(std::ptr::null_mut(),path.as_ptr(),IMAGE_ICON,0,0,LR_LOADFROMFILE|LR_DEFAULTSIZE) as HICON;
        if icon.is_null(){icon=LoadIconW(std::ptr::null_mut(),IDI_APPLICATION);}
        ICON.store(icon as isize,Ordering::SeqCst); WINDOW.store(hwnd as isize,Ordering::SeqCst);
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),Ordering::SeqCst);
        let ok=notify(hwnd,NIM_ADD); AVAILABLE.store(ok,Ordering::SeqCst); let _=tx.send(ok);
        if !ok {DestroyWindow(hwnd);return;}
        let mut msg=MSG::default(); while GetMessageW(&mut msg,std::ptr::null_mut(),0,0)>0 {TranslateMessage(&msg); DispatchMessageW(&msg);}
    });
    if !rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or(false) { eprintln!("MoonFall: Ã­cone da bandeja indisponÃ­vel"); }
}
pub fn stop(){let hwnd=WINDOW.load(Ordering::SeqCst) as HWND;if !hwnd.is_null(){unsafe{PostMessageW(hwnd,WM_CLOSE,0,0);}}}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn left_click_requests_open() {
        let _ = crate::tray_host::take_toggle();
        unsafe { wndproc(std::ptr::null_mut(), CALLBACK, 0, WM_LBUTTONUP as isize); }
        assert_eq!(crate::tray_host::take_toggle(), Some(true));
    }
}
