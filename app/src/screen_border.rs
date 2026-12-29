//! Thin, click-through indicator surrounding the primary display while MoonFall runs.
#[cfg(windows)]
mod windows {
    use std::sync::{atomic::{AtomicIsize, Ordering}, mpsc};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
    fn color(t: f32) -> (f32,f32,f32) {
        let stops=[(0.24,0.86,0.98),(0.24,0.48,0.98),(0.60,0.36,0.96),(0.94,0.31,0.60),(0.98,0.55,0.78)];
        let v=t.rem_euclid(1.0)*5.0; let i=v.floor() as usize; let f=v-i as f32;
        let a=stops[i]; let b=stops[(i+1)%5];
        (a.0+(b.0-a.0)*f,a.1+(b.1-a.1)*f,a.2+(b.2-a.2)*f)
    }
    unsafe fn draw(hwnd:HWND,index:usize,width:i32,height:i32,thickness:i32,phase:f32) -> bool {
        let (x,y,w,h)=match index {0=>(0,0,width,thickness),1=>(width-thickness,0,thickness,height),2=>(0,height-thickness,width,thickness),_=>(0,0,thickness,height)};
        let mut info=BITMAPINFO::default();
        info.bmiHeader.biSize=std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth=w; info.bmiHeader.biHeight=-h; info.bmiHeader.biPlanes=1; info.bmiHeader.biBitCount=32; info.bmiHeader.biCompression=BI_RGB;
        let screen=GetDC(std::ptr::null_mut()); let dc=CreateCompatibleDC(screen); let mut bits=std::ptr::null_mut();
        let bitmap=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut bits,std::ptr::null_mut(),0);
        if bitmap.is_null() || bits.is_null() { if !bitmap.is_null(){DeleteObject(bitmap as _);} DeleteDC(dc); ReleaseDC(std::ptr::null_mut(),screen); return false; }
        let old=SelectObject(dc,bitmap as _);
        let pixels=std::slice::from_raw_parts_mut(bits as *mut u32,(w*h) as usize);
        let perimeter=(2*(width+height)) as f32;
        for py in 0..h { for px in 0..w {
            let (distance,pos)=match index {
                0=>(py,px as f32),
                1=>(w-1-px,(width+py) as f32),
                2=>(h-1-py,(width+height+width-1-px) as f32),
                _=>(px,(2*width+height+height-1-py) as f32),
            };
            let fade=1.0-distance as f32 / thickness as f32;
            let alpha=(fade*fade*180.0) as u32;
            let (r,g,b)=color(phase+pos/perimeter);
            pixels[(py*w+px) as usize]=(alpha<<24)|(((r*alpha as f32) as u32)<<16)|(((g*alpha as f32) as u32)<<8)|((b*alpha as f32) as u32);
        }}
        let dest=POINT{x,y}; let size=SIZE{cx:w,cy:h}; let origin=POINT{x:0,y:0};
        let blend=BLENDFUNCTION{BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as u8};
        let ok=UpdateLayeredWindow(hwnd,screen,&dest,&size,dc,&origin,0,&blend,ULW_ALPHA)!=0;
        SelectObject(dc,old); DeleteObject(bitmap as _); DeleteDC(dc); ReleaseDC(std::ptr::null_mut(),screen);
        ok
    }
    unsafe extern "system" fn proc(hwnd: HWND, msg:u32, w:WPARAM, l:LPARAM)->LRESULT {
        match msg {
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            WM_CLOSE => { DestroyWindow(hwnd); 0 },
            WM_DESTROY => { PostQuitMessage(0); 0 },
            _ => DefWindowProcW(hwnd,msg,w,l),
        }
    }
    pub fn start() {
        let (tx,rx)=mpsc::channel();
        std::thread::spawn(move || unsafe {
            let class=wide("MoonFallScreenBorder");
            let instance=GetModuleHandleW(std::ptr::null());
            let wc=WNDCLASSW { lpfnWndProc:Some(proc), hInstance:instance, lpszClassName:class.as_ptr(), ..Default::default() };
            if RegisterClassW(&wc)==0 { let _=tx.send(false); return; }
            let width=GetSystemMetrics(SM_CXSCREEN); let height=GetSystemMetrics(SM_CYSCREEN);
            let thickness=18;
            let bounds=[(0,0,width,thickness),(width-thickness,0,thickness,height),(0,height-thickness,width,thickness),(0,0,thickness,height)];
            let mut windows=Vec::new();
            for (i,(x,y,w,h)) in bounds.into_iter().enumerate() {
                let hwnd=CreateWindowExW(WS_EX_TOPMOST|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE|WS_EX_TRANSPARENT|WS_EX_LAYERED,
                    class.as_ptr(),class.as_ptr(),WS_POPUP,x,y,w,h,std::ptr::null_mut(),std::ptr::null_mut(),instance,std::ptr::null());
                if hwnd.is_null() { continue; }
                SetWindowLongPtrW(hwnd,GWLP_USERDATA,i as isize);
                SetWindowDisplayAffinity(hwnd,0x11);
                windows.push(hwnd);
            }
            if windows.len()!=4 { for hwnd in windows { DestroyWindow(hwnd); } let _=tx.send(false); return; }
            for (i,hwnd) in windows.iter().enumerate() { if !draw(*hwnd,i,width,height,thickness,0.0) { for hwnd in windows { DestroyWindow(hwnd); } let _=tx.send(false); return; } ShowWindow(*hwnd,SW_SHOWNOACTIVATE); }
            SetTimer(windows[0],1,50,None);
            WINDOW.store(windows[0] as isize,Ordering::SeqCst); let _=tx.send(true);
            let started=std::time::Instant::now();
            let mut msg=MSG::default(); while GetMessageW(&mut msg,std::ptr::null_mut(),0,0)>0 {
                if msg.message==WM_TIMER { let phase=started.elapsed().as_secs_f32()*0.035; for (i,hwnd) in windows.iter().enumerate() { draw(*hwnd,i,width,height,thickness,phase); } }
                else { TranslateMessage(&msg); DispatchMessageW(&msg); }
            }
            for hwnd in windows.into_iter().skip(1) { DestroyWindow(hwnd); }
            WINDOW.store(0,Ordering::SeqCst);
        });
        if !rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or(false) { eprintln!("MoonFall: borda de tela indisponível"); }
    }
    pub fn stop() { let hwnd=WINDOW.swap(0,Ordering::SeqCst) as HWND; if !hwnd.is_null() { unsafe { PostMessageW(hwnd,WM_CLOSE,0,0); } } }
    #[cfg(test)]
    mod tests {
        #[test]
        fn spectrum_wraps() { assert_eq!(super::color(0.0),super::color(1.0)); assert_ne!(super::color(0.0),super::color(0.5)); }
        #[test]
        fn overlay_is_click_through_and_closes() {
            use super::*;
            start();
            let hwnd=WINDOW.load(Ordering::SeqCst) as HWND;
            assert!(!hwnd.is_null());
            let style=unsafe { GetWindowLongPtrW(hwnd,GWL_EXSTYLE) } as u32;
            assert_ne!(style & WS_EX_TRANSPARENT,0);
            assert_ne!(style & WS_EX_NOACTIVATE,0);
            stop();
            for _ in 0..40 {
                if unsafe { IsWindow(hwnd) } == 0 { return; }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            panic!("screen border did not close");
        }
    }
}
#[cfg(windows)] pub use windows::{start,stop};
#[cfg(not(windows))] pub fn start() {}
#[cfg(not(windows))] pub fn stop() {}
