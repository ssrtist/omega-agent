use tauri::{Theme, WebviewWindow};

/// DWM title-bar colours per 03 §10.5.
/// COLORREF is `0x00BBGGRR`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitlebarColors {
    pub caption: u32,
    pub text: u32,
    pub dark: bool,
}

pub fn colors_for_theme(theme: &str) -> TitlebarColors {
    match theme {
        "dark" => TitlebarColors {
            caption: rgb_to_colorref(0x16, 0x18, 0x1d),
            text: rgb_to_colorref(0xd9, 0xdd, 0xe5),
            dark: true,
        },
        "hc" => TitlebarColors {
            caption: rgb_to_colorref(0x00, 0x00, 0x00),
            text: rgb_to_colorref(0xff, 0xff, 0xff),
            dark: true,
        },
        // "light" and "classic" (default)
        _ => TitlebarColors {
            caption: rgb_to_colorref(0xf3, 0xf3, 0xf3),
            text: rgb_to_colorref(0x24, 0x24, 0x24),
            dark: false,
        },
    }
}

pub const fn rgb_to_colorref(r: u8, g: u8, b: u8) -> u32 {
    ((b as u32) << 16) | ((g as u32) << 8) | (r as u32)
}

/// Apply native Windows caption/text/border colours and dark-mode theme flag.
/// MUST be called on the main thread (03 §10.5).
pub fn apply(window: &WebviewWindow, theme: &str) -> Result<(), String> {
    let c = colors_for_theme(theme);
    let _ = window.set_theme(Some(if c.dark { Theme::Dark } else { Theme::Light }));

    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_CAPTION_COLOR: u32 = 35;
        const DWMWA_TEXT_COLOR: u32 = 36;

        let hwnd = window
            .hwnd()
            .map_err(|e| format!("hwnd error: {e}"))?
            .0 as HWND;
        unsafe {
            let caption = c.caption;
            let text = c.text;
            let sz = std::mem::size_of::<u32>() as u32;
            // Win10 rejects attributes 34-36 with E_INVALIDARG; ignore gracefully (dark flag above still applies).
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                (&caption as *const u32) as *const c_void,
                sz,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&caption as *const u32) as *const c_void,
                sz,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR,
                (&text as *const u32) as *const c_void,
                sz,
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thm_02_colorref_and_theme_mapping() {
        assert_eq!(colors_for_theme("classic").caption, 0x00f3f3f3);
        assert_eq!(colors_for_theme("classic").dark, false);
        assert_eq!(colors_for_theme("light").text, 0x00242424);
        assert_eq!(colors_for_theme("dark").caption, 0x001d1816);
        assert_eq!(colors_for_theme("dark").dark, true);
        assert_eq!(colors_for_theme("hc").caption, 0x00000000);
        assert_eq!(colors_for_theme("hc").text, 0x00ffffff);
        assert_eq!(colors_for_theme("hc").dark, true);
    }
}
