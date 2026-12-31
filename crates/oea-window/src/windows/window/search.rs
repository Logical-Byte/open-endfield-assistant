use crate::{TitleMatch, Window, WindowQuery};
use ::windows::Win32::Foundation::{HWND, LPARAM};
use ::windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextW, IsWindowVisible,
};
use ::windows::core::BOOL;

pub(crate) fn search_all(query: WindowQuery<'_>) -> anyhow::Result<Vec<(Window, String)>> {
    let mut state = Search {
        query,
        found: Vec::new(),
    };
    let state_ptr = (&raw mut state) as isize;
    unsafe { EnumWindows(Some(enum_windows), LPARAM(state_ptr)) }?;
    Ok(state.found)
}
struct Search<'a> {
    query: WindowQuery<'a>,
    found: Vec<(Window, String)>,
}

unsafe extern "system" fn enum_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = unsafe { &mut *(lparam.0 as *mut Search<'_>) };
    let window = Window { raw: hwnd };
    if let Some(title) = matching_title(window, state.query) {
        state.found.push((window, title));
    }
    BOOL(1)
}

pub(crate) fn matching_title(window: Window, query: WindowQuery<'_>) -> Option<String> {
    super::super::validate(window).ok()?;
    let hwnd = window.raw;
    if !matches!(query.title, Some(TitleMatch::Exact(_)))
        && !unsafe { IsWindowVisible(hwnd) }.as_bool()
    {
        return None;
    }
    if let Some(expected) = query.class_name
        && !window_class(hwnd).eq_ignore_ascii_case(expected)
    {
        return None;
    }
    let title = window_title(hwnd);
    let matched = match query.title {
        None => true,
        Some(TitleMatch::Exact(expected)) => title.eq_ignore_ascii_case(expected),
        Some(TitleMatch::Contains(expected)) => title.contains(expected),
    };
    matched.then_some(title)
}

fn window_title(hwnd: HWND) -> String {
    let mut buffer = [0u16; 512];
    let length = unsafe { GetWindowTextW(hwnd, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
}

fn window_class(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
}
