//! The window where the player signs in at Microsoft, in a program of its own: the browser's memory goes away with it.

use std::sync::mpsc::channel;

use webview2_com::Microsoft::Web::WebView2::Win32::{CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller};
use webview2_com::{CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler, Error, NavigationStartingEventHandler};
use windows::Win32::Foundation::{E_POINTER, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::core::{account, paths};

thread_local! {
    static BROWSER: std::cell::RefCell<Option<ICoreWebView2Controller>> = const { std::cell::RefCell::new(None) };
}

/// Shows the window until the player finishes. Prints the last address, which carries the code.
pub fn run() -> i32 {
    match open() {
        Ok(()) => 0,
        Err(error) => {
            println!("{error:?}");
            3
        }
    }
}

fn open() -> Result<(), Error> {
    // SAFETY: everything here runs on this one thread, which also runs the window's messages.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let window = create()?;
        let environment = {
            let (send, receive) = channel();
            let folder = HSTRING::from(paths::root().join("WebView2").as_os_str());
            CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
                Box::new(move |done| CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &done).map_err(Error::WindowsError)),
                Box::new(move |code, made| {
                    code?;
                    let _ = send.send(made);
                    Ok(())
                }),
            )?;
            receive.recv().ok().flatten().ok_or(windows::core::Error::from(E_POINTER))?
        };
        let controller = {
            let (send, receive) = channel();
            CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
                Box::new(move |done| environment.CreateCoreWebView2Controller(window, &done).map_err(Error::WindowsError)),
                Box::new(move |code, made| {
                    code?;
                    let _ = send.send(made);
                    Ok(())
                }),
            )?;
            receive.recv().ok().flatten().ok_or(windows::core::Error::from(E_POINTER))?
        };
        controller.SetIsVisible(true)?;
        let page = controller.CoreWebView2()?;
        BROWSER.with(|x| *x.borrow_mut() = Some(controller));
        fit(window);
        watch(&page)?;
        page.Navigate(&HSTRING::from(account::sign_in_page()))?;

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        if let Some(browser) = BROWSER.with(|x| x.borrow_mut().take()) {
            let _ = browser.Close();
        }
        Ok(())
    }
}

/// Ends as soon as Microsoft sends the browser back, before the empty page of that address opens.
unsafe fn watch(page: &ICoreWebView2) -> windows::core::Result<()> {
    let mut token = 0;
    unsafe {
        page.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, event| {
                let Some(event) = event else { return Ok(()) };
                let mut address = PWSTR::null();
                event.Uri(&mut address)?;
                let address = CoTaskMemPWSTR::from(address).to_string();
                if account::code_in(&address).is_some() {
                    event.SetCancel(true)?;
                    println!("{address}");
                    PostQuitMessage(0);
                }
                Ok(())
            })),
            &mut token,
        )
    }
}

unsafe fn create() -> windows::core::Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(answer),
            hInstance: module.into(),
            lpszClassName: w!("LuxLauncherSignIn"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            // The icon that build.rs puts in the program.
            hIcon: LoadIconW(Some(module.into()), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default(),
            hbrBackground: HBRUSH(std::ptr::without_provenance_mut(COLOR_WINDOW.0 as usize + 1)),
            ..Default::default()
        };
        RegisterClassW(&class);
        let size = |x: i32| x * GetDpiForSystem() as i32 / 96;
        let (width, height) = (size(520), size(680));
        let left = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
        let top = (GetSystemMetrics(SM_CYSCREEN) - height) / 2;
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), class.lpszClassName, w!("Entrar com a Microsoft"), WS_OVERLAPPEDWINDOW, left, top, width, height, None, None, Some(module.into()), None)?;
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        Ok(window)
    }
}

fn fit(window: HWND) {
    let mut area = RECT::default();
    // SAFETY: the window is this program's own.
    unsafe {
        let _ = GetClientRect(window, &mut area);
        BROWSER.with(|x| {
            // While the browser is being made there is nothing to fit.
            if let Ok(browser) = x.try_borrow()
                && let Some(browser) = &*browser
            {
                let _ = browser.SetBounds(area);
            }
        });
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    match message {
        WM_SIZE => fit(window),
        // SAFETY: called by Windows, on the window's thread.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(window, message, first, second) },
    }
    LRESULT(0)
}
