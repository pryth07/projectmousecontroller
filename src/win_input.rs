use crate::config::MouseButtonKind;

#[cfg(windows)]
use windows::Win32::Foundation::RECT;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSEINPUT, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN,
    MOUSEEVENTF_XUP, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9,
    VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorInfo, LoadCursorW, SystemParametersInfoW, CURSORINFO, IDC_HAND, SPI_GETWORKAREA,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

#[derive(Debug, Clone, Copy, Default)]
pub struct CursorHoverInfo {
    pub screen_pos: [i32; 2],
    pub is_link_hand: bool,
}

/// Returns current mouse cursor screen coordinates (physical pixels) and whether
/// Windows is displaying the standard Link Select / clickable hand cursor (`IDC_HAND`).
pub fn get_cursor_hover_info() -> CursorHoverInfo {
    #[cfg(windows)]
    unsafe {
        let mut ci = CURSORINFO {
            cbSize: std::mem::size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if GetCursorInfo(&mut ci).is_ok() {
            let is_link_hand = LoadCursorW(None, IDC_HAND)
                .map(|hand| !hand.is_invalid() && ci.hCursor == hand)
                .unwrap_or(false);
            return CursorHoverInfo {
                screen_pos: [ci.ptScreenPos.x, ci.ptScreenPos.y],
                is_link_hand,
            };
        }
    }
    CursorHoverInfo::default()
}

/// Returns the primary display work area `[left, top, width, height]` in physical pixels.
pub fn get_work_area() -> [i32; 4] {
    #[cfg(windows)]
    unsafe {
        let mut rect = RECT::default();
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            return [
                rect.left,
                rect.top,
                (rect.right - rect.left).max(640),
                (rect.bottom - rect.top).max(480),
            ];
        }
    }
    [0, 0, 1920, 1040]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeySpec {
    pub vk: u16,
    pub extended: bool,
}

/// Parse human-readable key names from `settings.json` into Windows Virtual Key codes.
pub fn parse_key_name(name: &str) -> Option<KeySpec> {
    let key = name.trim().to_ascii_lowercase();
    let (vk, extended) = match key.as_str() {
        "ctrl" | "control" | "lctrl" => (0x11u16, false), // VK_CONTROL
        "alt" | "menu" | "lalt" => (0x12u16, false),      // VK_MENU
        "shift" | "lshift" => (0x10u16, false),           // VK_SHIFT
        "win" | "lwin" | "super" | "meta" => (0x5Bu16, true), // VK_LWIN
        "tab" => (0x09u16, false),
        "esc" | "escape" => (0x1Bu16, false),
        "enter" | "return" => (0x0Du16, false),
        "space" | "spacebar" => (0x20u16, false),
        "backspace" | "bksp" => (0x08u16, false),
        "delete" | "del" => (0x2Eu16, true),
        "insert" | "ins" => (0x2Du16, true),
        "home" => (0x24u16, true),
        "end" => (0x23u16, true),
        "pageup" | "pgup" => (0x21u16, true),
        "pagedown" | "pgdn" => (0x22u16, true),
        "up" | "arrowup" => (0x26u16, true),
        "down" | "arrowdown" => (0x28u16, true),
        "left" | "arrowleft" => (0x25u16, true),
        "right" | "arrowright" => (0x27u16, true),
        "f1" => (0x70u16, false),
        "f2" => (0x71u16, false),
        "f3" => (0x72u16, false),
        "f4" => (0x73u16, false),
        "f5" => (0x74u16, false),
        "f6" => (0x75u16, false),
        "f7" => (0x76u16, false),
        "f8" => (0x77u16, false),
        "f9" => (0x78u16, false),
        "f10" => (0x79u16, false),
        "f11" => (0x7Au16, false),
        "f12" => (0x7Bu16, false),
        "plus" | "=" => (0xBBu16, false),
        "minus" | "-" => (0xBDu16, false),
        "[" => (0xDBu16, false),
        "]" => (0xDDu16, false),
        "\\" => (0xDCu16, false),
        ";" => (0xBAu16, false),
        "'" => (0xDEu16, false),
        "," => (0xBCu16, false),
        "." => (0xBEu16, false),
        "/" => (0xBFu16, false),
        "`" => (0xC0u16, false),
        s if s.len() == 1 => {
            let b = s.as_bytes()[0];
            if b.is_ascii_lowercase() {
                (b.to_ascii_uppercase() as u16, false)
            } else if b.is_ascii_digit() {
                (b as u16, false)
            } else {
                return None;
            }
        }
        _ => return None,
    };

    Some(KeySpec { vk, extended })
}

#[cfg(windows)]
fn send_inputs(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    unsafe {
        let _ = SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(windows)]
fn make_mouse_input(dx: i32, dy: i32, mouse_data: u32, flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(windows)]
fn make_key_input(spec: KeySpec, key_up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if spec.extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }

    // Also include hardware scan code for better compatibility with games/Alt+Tab/Win shortcuts.
    let _ = (
        VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_TAB, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_BACK,
        VK_DELETE, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_F1,
        VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_F10, VK_F11, VK_F12,
    );

    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(spec.vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Move Windows cursor relatively by `(dx, dy)` pixels.
pub fn move_mouse(dx: i32, dy: i32) {
    if dx == 0 && dy == 0 {
        return;
    }
    #[cfg(windows)]
    {
        let input = make_mouse_input(dx, dy, 0, MOUSEEVENTF_MOVE);
        send_inputs(&[input]);
    }
}

/// Scroll mouse wheel vertically (`vertical_delta` in wheel units; 120 = 1 notch)
/// and horizontally (`horizontal_delta` in wheel units; 120 = 1 notch).
pub fn scroll_mouse(vertical_delta: i32, horizontal_delta: i32) {
    #[cfg(windows)]
    {
        let mut inputs = Vec::with_capacity(2);
        if vertical_delta != 0 {
            inputs.push(make_mouse_input(
                0,
                0,
                vertical_delta as u32,
                MOUSEEVENTF_WHEEL,
            ));
        }
        if horizontal_delta != 0 {
            inputs.push(make_mouse_input(
                0,
                0,
                horizontal_delta as u32,
                MOUSEEVENTF_HWHEEL,
            ));
        }
        send_inputs(&inputs);
    }
}

pub fn set_mouse_button(button: MouseButtonKind, pressed: bool) {
    #[cfg(windows)]
    {
        let (flags, data) = match (button, pressed) {
            (MouseButtonKind::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
            (MouseButtonKind::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
            (MouseButtonKind::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
            (MouseButtonKind::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
            (MouseButtonKind::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            (MouseButtonKind::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
            (MouseButtonKind::Back, true) => (MOUSEEVENTF_XDOWN, 1), // XBUTTON1
            (MouseButtonKind::Back, false) => (MOUSEEVENTF_XUP, 1),
            (MouseButtonKind::Forward, true) => (MOUSEEVENTF_XDOWN, 2), // XBUTTON2
            (MouseButtonKind::Forward, false) => (MOUSEEVENTF_XUP, 2),
        };
        let input = make_mouse_input(0, 0, data, flags);
        send_inputs(&[input]);
    }
}

pub fn tap_mouse_button(button: MouseButtonKind) {
    set_mouse_button(button, true);
    set_mouse_button(button, false);
}

pub fn set_keys(specs: &[KeySpec], pressed: bool) {
    #[cfg(windows)]
    {
        let mut inputs = Vec::with_capacity(specs.len());
        if pressed {
            for &spec in specs {
                inputs.push(make_key_input(spec, false));
            }
        } else {
            for &spec in specs.iter().rev() {
                inputs.push(make_key_input(spec, true));
            }
        }
        send_inputs(&inputs);
    }
}

pub fn tap_keys(specs: &[KeySpec]) {
    #[cfg(windows)]
    {
        let mut inputs = Vec::with_capacity(specs.len() * 2);
        for &spec in specs {
            inputs.push(make_key_input(spec, false));
        }
        for &spec in specs.iter().rev() {
            inputs.push(make_key_input(spec, true));
        }
        send_inputs(&inputs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_keys() {
        assert_eq!(parse_key_name("Ctrl").map(|k| k.vk), Some(0x11));
        assert_eq!(parse_key_name("Alt").map(|k| k.vk), Some(0x12));
        assert_eq!(parse_key_name("Tab").map(|k| k.vk), Some(0x09));
        assert_eq!(parse_key_name("Win").map(|k| (k.vk, k.extended)), Some((0x5B, true)));
        assert_eq!(parse_key_name("F4").map(|k| k.vk), Some(0x73));
        assert_eq!(parse_key_name("w").map(|k| k.vk), Some(b'W' as u16));
    }
}
