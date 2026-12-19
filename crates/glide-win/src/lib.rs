//! Windows bridge for Glide: low-level hooks, SendInput injection and clipboard.
//! Mirrors the glide-mac API so the runtime is platform independent.

use glide_core::{KeyAction, Monitor, Side};
use std::sync::{Mutex, OnceLock};

pub const EV_EDGE: i32 = 1;
pub const EV_MOVE: i32 = 2;
pub const EV_BUTTON: i32 = 3;
pub const EV_SCROLL: i32 = 4;
pub const EV_KEY: i32 = 5;
pub const EV_EMERGENCY: i32 = 6;
pub const EV_RETURN: i32 = 7;
pub const EV_TAKEOVER: i32 = 8;

pub const GESTURE_ZOOM: i32 = 1;
pub const GESTURE_ROTATE: i32 = 2;
pub const GESTURE_DOCK: i32 = 3;
pub const GESTURE_SMART: i32 = 4;
pub const GESTURE_SWIPE: i32 = 5;
pub const GESTURE_SCROLL: i32 = 6;

type RawCallback = extern "C" fn(i32, i64, i64, i64, i64);

extern "C" {
    fn glide_native_permissions() -> u32;
    fn glide_native_request_permissions();
    fn glide_native_request_permission(kind: i32);
    fn glide_native_screen_info(
        width: *mut i32,
        height: *mut i32,
        pixel_width: *mut i32,
        pixel_height: *mut i32,
        scale: *mut f64,
    );
    fn glide_native_monitors(out: *mut RawMonitor, capacity: i32) -> i32;
    fn glide_native_install_tap(callback: RawCallback) -> i32;
    fn glide_native_tap_ready() -> i32;
    fn glide_native_shutdown();
    fn glide_native_arm_edges(edge_mask: i32);
    fn glide_native_begin_sending();
    fn glide_native_hold_cursor() -> i32;
    fn glide_native_begin_receiving(sender_edge: i32, ratio: u16);
    fn glide_native_restore_local_cursor(peer_side: i32, ratio: u16);
    fn glide_native_hide_cursor();
    fn glide_native_show_cursor();
    fn glide_native_inject_move(dx: i32, dy: i32);
    fn glide_native_inject_button(button: u8, down: bool);
    fn glide_native_inject_scroll_ex(dx: i32, dy: i32, continuous: i32, phase: i64, momentum: i64);
    fn glide_native_inject_gesture(kind: i32, a: i64, b: i64, v1: f64, v2: f64, v3: f64);
    fn glide_native_set_gestures_enabled(enabled: i32);
    fn glide_native_inject_key(keycode: u16, action: u8, flags: u64, is_modifier: bool);
    fn glide_native_force_release();
    fn glide_clipboard_change_count() -> i64;
    fn glide_clipboard_read_utf8() -> *mut u16;
    fn glide_clipboard_free(text: *mut u16);
    fn glide_clipboard_write_utf8(utf16: *const u16) -> i32;
    fn glide_native_open_path(utf16: *const u16);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    Edge { side: Side, ratio: u16 },
    Move { dx: i32, dy: i32 },
    Button { button: u8, down: bool },
    Scroll { dx: i32, dy: i32, continuous: bool, phase: i64, momentum: i64 },
    Key { keycode: u16, action: KeyAction, flags: u64, is_modifier: bool },
    Emergency,
    Return { ratio: u16 },
    Takeover { source: &'static str },
    // Windows has no trackpad gesture stream: these exist only to keep the API aligned.
    GestureZoom { magnification: f64, phase: i64 },
    GestureRotate { rotation: f64, phase: i64 },
    GestureDock { motion: i64, progress: f64, phase: i64, exit: f64 },
    GestureSmartZoom,
    GestureSwipe { delta_x: f64 },
}

type Callback = Box<dyn Fn(InputEvent) + Send + Sync + 'static>;
static CALLBACK: OnceLock<Mutex<Option<Callback>>> = OnceLock::new();

fn callback_slot() -> &'static Mutex<Option<Callback>> {
    CALLBACK.get_or_init(|| Mutex::new(None))
}

fn emit(event: InputEvent) {
    if let Ok(guard) = callback_slot().lock() {
        if let Some(cb) = guard.as_ref() {
            cb(event);
        }
    }
}

extern "C" fn dispatch(kind: i32, a: i64, b: i64, c: i64, d: i64) {
    let event = match kind {
        EV_EDGE => InputEvent::Edge {
            side: Side::from_code(a as i32).unwrap_or(Side::Right),
            ratio: b.clamp(0, 65_535) as u16,
        },
        EV_MOVE => InputEvent::Move {
            dx: a as i32,
            dy: b as i32,
        },
        EV_BUTTON => InputEvent::Button {
            button: a as u8,
            down: b != 0,
        },
        EV_SCROLL => InputEvent::Scroll {
            dx: a as i32,
            dy: b as i32,
            continuous: false,
            phase: 0,
            momentum: 0,
        },
        EV_KEY => InputEvent::Key {
            keycode: a as u16,
            action: match b {
                0 => KeyAction::Down,
                1 => KeyAction::Up,
                _ => KeyAction::Repeat,
            },
            flags: c as u64,
            is_modifier: d != 0,
        },
        EV_EMERGENCY => InputEvent::Emergency,
        // EV_EDGE carries (side, ratio); EV_RETURN carries only (ratio).
        EV_RETURN => InputEvent::Return {
            ratio: a.clamp(0, 65_535) as u16,
        },
        EV_TAKEOVER => InputEvent::Takeover {
            source: match a {
                0x0200 => "move",
                0x020A | 0x020E => "wheel",
                0x0100 | 0x0104 => "keyboard",
                _ => "button",
            },
        },
        _ => return,
    };
    emit(event);
}

pub fn set_callback(callback: impl Fn(InputEvent) + Send + Sync + 'static) {
    if let Ok(mut guard) = callback_slot().lock() {
        *guard = Some(Box::new(callback));
    }
}

pub fn install_tap() {
    unsafe {
        glide_native_install_tap(dispatch);
    }
}

/// No trackpad gestures on Windows: the flag only affects capture there.
pub fn set_gestures_enabled(enabled: bool) {
    unsafe { glide_native_set_gestures_enabled(if enabled { 1 } else { 0 }) }
}

pub fn shutdown() {
    unsafe { glide_native_shutdown() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Permissions {
    pub accessibility: bool,
    pub input_monitoring: bool,
    pub post_events: bool,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct ScreenInfo {
    pub width: i32,
    pub height: i32,
    pub pixel_width: i32,
    pub pixel_height: i32,
    pub scale: f64,
}

/// Windows has no TCC: everything Glide needs is available to a desktop app.
pub fn permissions() -> Permissions {
    let _ = unsafe { glide_native_permissions() };
    Permissions {
        accessibility: true,
        input_monitoring: true,
        post_events: true,
    }
}

pub fn request_permissions() {
    unsafe { glide_native_request_permissions() }
}

pub fn request_permission(kind: &str) {
    let code = match kind {
        "accessibility" => 0,
        "input" => 1,
        "post" => 2,
        _ => return,
    };
    unsafe { glide_native_request_permission(code) }
}

pub fn screen_info() -> ScreenInfo {
    let (mut w, mut h, mut pw, mut ph, mut scale) = (0, 0, 0, 0, 1.0);
    unsafe {
        glide_native_screen_info(&mut w, &mut h, &mut pw, &mut ph, &mut scale);
    }
    ScreenInfo {
        width: w.max(1),
        height: h.max(1),
        pixel_width: pw.max(1),
        pixel_height: ph.max(1),
        scale,
    }
}

pub fn tap_ready() -> bool {
    unsafe { glide_native_tap_ready() != 0 }
}

/// C ABI mirror of the native monitor record. Logical desktop coordinates.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct RawMonitor {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub pixel_width: i32,
    pub pixel_height: i32,
    pub primary: i32,
}

/// Every attached display, in logical desktop coordinates (may be negative).
pub fn monitors() -> Vec<Monitor> {
    let mut raw = [RawMonitor::default(); glide_core::MAX_MONITORS];
    let count = unsafe { glide_native_monitors(raw.as_mut_ptr(), raw.len() as i32) };
    raw.iter()
        .take(count.clamp(0, raw.len() as i32) as usize)
        .filter(|monitor| monitor.width > 0 && monitor.height > 0)
        .map(|monitor| Monitor {
            id: monitor.id,
            x: monitor.x,
            y: monitor.y,
            width: monitor.width as u32,
            height: monitor.height as u32,
            pixel_width: monitor.pixel_width.max(0) as u32,
            pixel_height: monitor.pixel_height.max(0) as u32,
            primary: monitor.primary != 0,
        })
        .collect()
}

/// Local mode: arms the edges that lead to another computer, as a bitmask
/// (1 left, 2 right, 4 up, 8 down). Zero means "no way out".
pub fn arm_edges(mask: u32) {
    unsafe { glide_native_arm_edges(mask as i32) }
}

pub fn hold_cursor() -> i32 {
    unsafe { glide_native_hold_cursor() }
}

pub fn begin_sending() {
    unsafe { glide_native_begin_sending() }
}

pub fn begin_receiving(sender_edge: Side, ratio: u16) {
    unsafe { glide_native_begin_receiving(sender_edge.code(), ratio) }
}

pub fn restore_local_cursor(peer_side: Side, ratio: u16) {
    unsafe { glide_native_restore_local_cursor(peer_side.code(), ratio) }
}

pub fn show_cursor() {
    unsafe { glide_native_show_cursor() }
}

pub fn hide_cursor() {
    unsafe { glide_native_hide_cursor() }
}

pub fn inject_move(dx: i32, dy: i32) {
    unsafe { glide_native_inject_move(dx, dy) }
}

pub fn inject_button(button: u8, down: bool) {
    unsafe { glide_native_inject_button(button, down) }
}

pub fn inject_scroll(dx: i32, dy: i32, continuous: bool, phase: i64, momentum: i64) {
    unsafe {
        glide_native_inject_scroll_ex(dx, dy, if continuous { 1 } else { 0 }, phase, momentum)
    }
}

pub fn inject_gesture_zoom(magnification: f64, phase: i64) {
    unsafe { glide_native_inject_gesture(GESTURE_ZOOM, phase, 0, magnification, 0.0, 0.0) }
}

pub fn inject_gesture_rotate(rotation: f64, phase: i64) {
    unsafe { glide_native_inject_gesture(GESTURE_ROTATE, phase, 0, rotation, 0.0, 0.0) }
}

pub fn inject_gesture_dock(motion: i64, progress: f64, phase: i64, exit: f64) {
    unsafe { glide_native_inject_gesture(GESTURE_DOCK, phase, motion, progress, exit, 0.0) }
}

pub fn inject_gesture_swipe(delta_x: f64) {
    unsafe { glide_native_inject_gesture(GESTURE_SWIPE, 0, 0, delta_x, 0.0, 0.0) }
}

pub fn inject_key(keycode: u16, action: KeyAction, flags: u64, is_modifier: bool) {
    let action = match action {
        KeyAction::Down => 0,
        KeyAction::Up => 1,
        KeyAction::Repeat => 2,
    };
    unsafe { glide_native_inject_key(keycode, action, flags, is_modifier) }
}

pub fn force_release() {
    unsafe { glide_native_force_release() }
}

pub fn clipboard_change_count() -> i64 {
    unsafe { glide_clipboard_change_count() }
}

pub fn clipboard_read_text() -> Option<String> {
    unsafe {
        let ptr = glide_clipboard_read_utf8();
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let text = String::from_utf16_lossy(slice);
        glide_clipboard_free(ptr);
        Some(text)
    }
}

pub fn clipboard_write_text(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { glide_clipboard_write_utf8(wide.as_ptr()) != 0 }
}

/// Windows needs no privacy pane: kept as a no-op for API parity.
pub fn open_privacy_settings(_which: &str) {}

pub fn open_path(path: &std::path::Path) -> bool {
    let wide: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        glide_native_open_path(wide.as_ptr());
    }
    true
}

#[allow(dead_code)]
pub fn open_url(url: &str) {
    open_path(std::path::Path::new(url));
}

#[test]
fn edge_and_return_preserve_the_same_fraction() {
    let (tx, rx) = std::sync::mpsc::channel();
    set_callback(move |event| { tx.send(event).unwrap(); });
    for side in [Side::Left, Side::Right, Side::Up, Side::Down] {
        for ratio in [0u16, 16384, 32768, 49151, 65535] {
            dispatch(EV_EDGE, side.code().into(), ratio.into(), 0, 0);
            assert_eq!(rx.try_recv().unwrap(), InputEvent::Edge { side, ratio });
            dispatch(EV_RETURN, ratio.into(), 0, 0, 0);
            assert_eq!(rx.try_recv().unwrap(), InputEvent::Return { ratio });
        }
    }
    *callback_slot().lock().unwrap() = None;
}
