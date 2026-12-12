//! Real OS-level window material (Windows 11 Acrylic system backdrop).
//!
//! Layer L0 of the design spec: the *only* true desktop blur comes from the OS.
//! We prefer the documented DWM `DWMWA_SYSTEMBACKDROP_TYPE =
//! DWMSBT_TRANSIENTWINDOW` (Windows 11 22H2+) and fall back to the legacy
//! composition acrylic path (window-vibrancy / SWCA) for older builds or when
//! DWM rejects the call. CSS never fakes desktop blur; it only tints the scrim.
use tauri::WebviewWindow;

use crate::state::MaterialState;

/// Apply the requested material and report what actually happened.
pub fn apply(window: &WebviewWindow, acrylic: bool) -> MaterialState {
    #[cfg(target_os = "windows")]
    {
        apply_windows(window, acrylic)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        let _ = acrylic;
        MaterialState {
            acrylic_supported: false,
            acrylic_effective: false,
            reason: Some("窗口亚克力仅支持 Windows 11".to_string()),
        }
    }
}

/// Toggle the DWM immersive dark mode flag (affects system-drawn chrome/shadow).
pub fn set_dark_mode(window: &WebviewWindow, dark: bool) {
    #[cfg(target_os = "windows")]
    {
        if let Err(error) = dwm_set_dark(window, dark) {
            eprintln!("[material] 设置暗色模式失败：{error}");
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, dark);
    }
}

#[cfg(target_os = "windows")]
fn apply_windows(window: &WebviewWindow, acrylic: bool) -> MaterialState {
    let mut material = MaterialState::default();

    // 1) Preferred: DWM system backdrop (true Windows 11 acrylic, focus-aware).
    match dwm_set_backdrop(window, acrylic) {
        Ok(()) => {
            material.acrylic_supported = true;
            material.acrylic_effective = acrylic;
            return material;
        }
        Err(error) => {
            material.reason = Some(format!("DWM 系统亚克力不可用：{error}"));
        }
    }

    // 2) Fallback: legacy acrylic composition (Windows 10 1903+ / SWCA path).
    if acrylic {
        match window_vibrancy::apply_acrylic(window, Some((22, 23, 28, 190))) {
            Ok(()) => {
                material.acrylic_supported = true;
                material.acrylic_effective = true;
                material.reason = Some("已回退为系统合成亚克力（legacy SWCA）".to_string());
            }
            Err(error) => {
                let message = format!("亚克力不可用：{error}；已使用不透明回退");
                let _ = window_vibrancy::clear_acrylic(window);
                material.reason = Some(message);
            }
        }
    } else {
        let _ = window_vibrancy::clear_acrylic(window);
        material.acrylic_supported = material.reason.is_none();
        material.acrylic_effective = false;
    }
    material
}

#[cfg(target_os = "windows")]
fn dwm_set_backdrop(window: &WebviewWindow, acrylic: bool) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_WINDOW_CORNER_PREFERENCE,
    };

    let hwnd: HWND = window
        .hwnd()
        .map_err(|error| format!("无法获取窗口句柄：{error}"))?;

    // DWMSBT_TRANSIENTWINDOW = 3 (desktop acrylic), DWMSBT_NONE = 1.
    let backdrop: u32 = if acrylic { 3 } else { 1 };
    // DWMWCP_ROUND = 2, DWMWA_COLOR_NONE = 0xFFFF_FFFE.
    let corner: u32 = 2;
    let border_none: u32 = 0xFFFF_FFFE;
    let backdrop_size = std::mem::size_of::<u32>() as u32;

    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const u32 as *const c_void,
            backdrop_size,
        )
        .map_err(|error| format!("DwmSetWindowAttribute(backdrop)：{error}"))?;
        // Cosmetic attributes: failures are not fatal.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const u32 as *const c_void,
            backdrop_size,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_none as *const u32 as *const c_void,
            backdrop_size,
        );
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn dwm_set_dark(window: &WebviewWindow, dark: bool) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};

    let hwnd: HWND = window
        .hwnd()
        .map_err(|error| format!("无法获取窗口句柄：{error}"))?;
    let value: u32 = u32::from(dark);
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .map_err(|error| format!("DwmSetWindowAttribute(dark mode)：{error}"))?;
    }
    Ok(())
}
