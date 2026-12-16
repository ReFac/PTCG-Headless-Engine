//! Native desktop integration, independent of the headless and server binaries.
use gpui::{Bounds, Pixels, Size, WindowBounds, px, size};

#[cfg(windows)]
pub(super) fn error_dialog(message: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            owner: *mut std::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            flags: u32,
        ) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let title = wide("PTCG Headless Engine · 对战室");
    let text = wide(message);
    const MB_ICONERROR: u32 = 0x10;
    // SAFETY: MessageBoxW is synchronous. Both NUL-terminated UTF-16 buffers
    // remain live for the entire call. An owner is optional before startup.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_ICONERROR,
        );
    }
}

// GPUI already subtracts the taskbar and accounts for per-monitor DPI. Its
// client rectangle excludes the Windows title bar and resize borders.
pub(super) fn fit_window(
    bounds: Bounds<Pixels>,
    minimum: Size<Pixels>,
    work_area: Size<Pixels>,
) -> (WindowBounds, Size<Pixels>) {
    let available = size(
        (work_area.width - px(20.)).max(px(1.)),
        (work_area.height - px(48.)).max(px(1.)),
    );
    let fitted = bounds.size.min(&available);
    let placement = if fitted == bounds.size {
        WindowBounds::Windowed(bounds)
    } else {
        WindowBounds::Maximized(Bounds::centered_at(bounds.center(), fitted))
    };
    (placement, minimum.min(&available))
}

#[test]
fn scaled_windows_open_in_the_work_area() {
    let preferred = size(px(1280.), px(820.));
    let minimum = size(px(1080.), px(680.));
    let bounds = Bounds::new(Default::default(), preferred);
    let (large, min) = fit_window(bounds, minimum, size(px(1920.), px(1040.)));
    assert!(matches!(large, WindowBounds::Windowed(b) if b == bounds));
    assert_eq!(min, minimum);
    let (compact, min) = fit_window(bounds, minimum, size(px(1280.), px(675.)));
    assert!(
        matches!(compact, WindowBounds::Maximized(b) if b.size.height < px(675.) && b.center() == bounds.center())
    );
    assert!(min.height < px(675.));
}

// DirectWrite returns localized family names. Prefer a font covering both
// writing systems, then let the user's system font handle glyph fallback.
pub(super) fn font(installed: &[String]) -> &'static str {
    [
        "Microsoft YaHei UI",
        "微软雅黑 UI",
        "Microsoft YaHei",
        "微软雅黑",
        "Noto Sans CJK SC",
        "Source Han Sans SC",
        "思源黑体 CN",
        "SimSun",
        "宋体",
    ]
    .into_iter()
    .find(|candidate| installed.iter().any(|f| f.eq_ignore_ascii_case(candidate)))
    .unwrap_or(".SystemUIFont")
}

#[test]
fn windows_prefers_a_localized_cjk_family_with_system_fallback() {
    assert_eq!(font(&["宋体".into(), "微软雅黑".into()]), "微软雅黑");
    assert_eq!(
        font(&["Microsoft YaHei".into(), "Microsoft YaHei UI".into()]),
        "Microsoft YaHei UI"
    );
    assert_eq!(font(&["Segoe UI".into()]), ".SystemUIFont");
}
