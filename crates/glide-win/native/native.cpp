// Glide Windows input and clipboard bridge.
// Same C ABI as the macOS bridge, so the Rust runtime is shared.
// Wire keycodes are always macOS CGKeyCodes: this file translates both ways.

#include <windows.h>
#include <atomic>
#include <cstdint>
#include <cmath>
#include <cstring>
#include <cstdlib>
#include <cwchar>
#include <map>
#include <mutex>
#include <set>
#include <string>
#include <thread>
#include "keymap.h"
#include <vector>

enum GlideMode { GLIDE_MODE_LOCAL = 0, GLIDE_MODE_SENDING = 1, GLIDE_MODE_RECEIVING = 2 };
enum GlideEventKind {
    GLIDE_EV_EDGE = 1,
    GLIDE_EV_MOVE = 2,
    GLIDE_EV_BUTTON = 3,
    GLIDE_EV_SCROLL = 4,
    GLIDE_EV_KEY = 5,
    GLIDE_EV_EMERGENCY = 6,
    GLIDE_EV_RETURN = 7,
    GLIDE_EV_TAKEOVER = 8,
};
enum GlideGestureKind {
    GLIDE_GESTURE_ZOOM = 1,
    GLIDE_GESTURE_ROTATE = 2,
    GLIDE_GESTURE_DOCK = 3,
    GLIDE_GESTURE_SMART = 4,
    GLIDE_GESTURE_SWIPE = 5,
    GLIDE_GESTURE_SCROLL = 6,
};

static const int GLIDE_EDGE_LEFT = 0;
static const int GLIDE_EDGE_RIGHT = 1;
static const int GLIDE_EDGE_UP = 2;
static const int GLIDE_EDGE_DOWN = 3;
// Keep the tag representable even when a hook forwards only 32 bits.
static const ULONG_PTR GLIDE_MARKER = 0x4C494445UL;

typedef void (*GlideEventCallback)(int32_t kind, int64_t a, int64_t b, int64_t c, int64_t d);

static std::atomic<int> g_mode{GLIDE_MODE_LOCAL};
static std::atomic<int> g_edge_mask{0};
static std::atomic<int> g_width{1920};
static std::atomic<int> g_height{1080};
// Only accessed by the runtime actor, not the hook.
static double g_return_pressure = 0.0;
static double g_last_push = 0.0;
static std::atomic<int> g_return_edge{GLIDE_EDGE_LEFT};
static std::atomic<bool> g_return_latch{false};
static std::atomic<bool> g_takeover_sent{false};
static std::atomic<double> g_takeover_accum{0.0};
static std::atomic<bool> g_cursor_hidden{false};
static std::atomic<bool> g_emergency_latch{false};
static std::atomic<GlideEventCallback> g_callback{nullptr};
static std::atomic<bool> g_tap_ready{false};
static std::atomic<bool> g_stop_requested{false};
static std::atomic<bool> g_gestures_enabled{true};
static std::atomic<double> g_virtual_x{0.0};
static std::atomic<double> g_virtual_y{0.0};
static std::atomic<double> g_last_x{0.0};
static std::atomic<double> g_last_y{0.0};
static bool g_park_valid = false; // Runtime actor only.
static std::atomic<double> g_park_x{0.0};
static std::atomic<double> g_park_y{0.0};
static std::atomic<double> g_move_accum_x{0.0};
static std::atomic<double> g_move_accum_y{0.0};
static std::atomic<double> g_edge_accum{0.0};
static std::atomic<bool> g_edge_latch{false};
static std::atomic<bool> g_self_move{false};
static std::atomic<DWORD> g_tap_thread_id{0};
static std::thread g_tap_thread;
static HHOOK g_mouse_hook = nullptr;
static HHOOK g_keyboard_hook = nullptr;
static std::set<int> g_injected_keys;
static std::map<int, bool> g_injected_buttons;

static double now_seconds() {
    return (double)GetTickCount64() / 1000.0;
}

// ---------------------------------------------------------------------------
// Multi-monitor geometry
// Monitor rectangles live in the virtual desktop coordinate space (pixels,
// possibly negative on secondary displays). The remote cursor uses that same
// space, so it travels across every screen; only boundaries facing no other
// local monitor hand control back to a peer.
// ---------------------------------------------------------------------------

struct GlideMonitorRect {
    uint32_t id = 0;
    double x = 0.0;
    double y = 0.0;
    double w = 0.0;
    double h = 0.0;
    int pixel_w = 0;
    int pixel_h = 0;
    bool primary = false;
    double right() const { return x + w; }
    double bottom() const { return y + h; }
    bool contains(double px, double py) const {
        return px >= x && px < right() && py >= y && py < bottom();
    }
};

// C ABI mirror of RawMonitor in crates/glide-win/src/lib.rs.
typedef struct {
    uint32_t id;
    int32_t x;
    int32_t y;
    int32_t width;
    int32_t height;
    int32_t pixel_width;
    int32_t pixel_height;
    int32_t primary;
} GlideMonitorInfo;

static std::mutex g_monitors_mutex;
static std::vector<GlideMonitorRect> g_monitors;

static std::vector<GlideMonitorRect> monitors_snapshot() {
    std::lock_guard<std::mutex> lock(g_monitors_mutex);
    return g_monitors;
}

static bool is_vertical_edge(int edge) {
    return edge == GLIDE_EDGE_LEFT || edge == GLIDE_EDGE_RIGHT;
}

static bool monitor_edge_exposed(const std::vector<GlideMonitorRect>& ms, const GlideMonitorRect& m, int edge) {
    double along = is_vertical_edge(edge) ? (m.y + m.bottom()) / 2.0 : (m.x + m.right()) / 2.0;
    double px = 0.0;
    double py = 0.0;
    switch (edge) {
        case GLIDE_EDGE_LEFT:  px = m.x - 1.0; py = along; break;
        case GLIDE_EDGE_RIGHT: px = m.right() + 1.0; py = along; break;
        case GLIDE_EDGE_UP:    px = along; py = m.y - 1.0; break;
        default:               px = along; py = m.bottom() + 1.0; break;
    }
    for (const auto& other : ms) {
        if (other.id == m.id) continue;
        if (other.contains(px, py)) return false;
    }
    return true;
}

struct GlideEdgeSpan {
    bool valid = false;
    double min = 0.0;
    double max = 0.0;
};

static GlideEdgeSpan exposed_span(const std::vector<GlideMonitorRect>& ms, int edge) {
    GlideEdgeSpan span;
    for (int pass = 0; pass < 2 && !span.valid; ++pass) {
        for (const auto& m : ms) {
            // Second pass: degenerate layouts with no exposed edge still get a
            // usable boundary instead of a dead pointer.
            if (pass == 0 && !monitor_edge_exposed(ms, m, edge)) continue;
            double lo = is_vertical_edge(edge) ? m.y : m.x;
            double hi = is_vertical_edge(edge) ? m.bottom() : m.right();
            if (!span.valid) {
                span.min = lo;
                span.max = hi;
                span.valid = true;
            } else {
                span.min = std::fmin(span.min, lo);
                span.max = std::fmax(span.max, hi);
            }
        }
    }
    return span;
}

static int64_t ratio_at(const std::vector<GlideMonitorRect>& ms, int edge, double x, double y) {
    GlideEdgeSpan span = exposed_span(ms, edge);
    // Display bounds are half-open. Normalize against the last real pixel.
    const double extent = span.max - span.min - 1.0;
    if (!span.valid || extent <= 0.0) return 0;
    double along = is_vertical_edge(edge) ? y : x;
    double clamped = std::fmax(span.min, std::fmin(span.max - 1.0, along));
    return (int64_t)std::llround((clamped - span.min) * 65535.0 / extent);
}

struct GlideDeskPoint {
    double x = 0.0;
    double y = 0.0;
};

static GlideDeskPoint point_on_edge(const std::vector<GlideMonitorRect>& ms, int edge, int64_t ratio, double inset) {
    GlideEdgeSpan span = exposed_span(ms, edge);
    double fraction = (double)std::fmax(0.0, std::fmin(65535.0, (double)ratio)) / 65535.0;
    double along = span.valid ? span.min + std::round(std::fmax(0.0, span.max - span.min - 1.0) * fraction) : 0.0;
    const GlideMonitorRect* best = nullptr;
    double best_distance = 0.0;
    for (const auto& m : ms) {
        if (!monitor_edge_exposed(ms, m, edge)) continue;
        double lo = is_vertical_edge(edge) ? m.y : m.x;
        double hi = is_vertical_edge(edge) ? m.bottom() : m.right();
        double distance = along < lo ? lo - along : (along > hi ? along - hi : 0.0);
        if (!best || distance < best_distance) {
            best = &m;
            best_distance = distance;
        }
    }
    if (!best && !ms.empty()) best = &ms.front();
    GlideDeskPoint point;
    if (!best) return point;
    const GlideMonitorRect& m = *best;
    double lo = is_vertical_edge(edge) ? m.y : m.x;
    double hi = is_vertical_edge(edge) ? m.bottom() : m.right();
    double clamped = std::fmax(lo, std::fmin(hi - 1.0, along));
    switch (edge) {
        case GLIDE_EDGE_LEFT:  point.x = m.x + inset; point.y = clamped; break;
        case GLIDE_EDGE_RIGHT: point.x = m.right() - 1.0 - inset; point.y = clamped; break;
        case GLIDE_EDGE_UP:    point.x = clamped; point.y = m.y + inset; break;
        default:               point.x = clamped; point.y = m.bottom() - 1.0 - inset; break;
    }
    return point;
}

static bool pushing_out(const std::vector<GlideMonitorRect>& ms, int edge, double old_x, double old_y, double raw_x, double raw_y) {
    for (const auto& m : ms) {
        if (!monitor_edge_exposed(ms, m, edge)) continue;
        switch (edge) {
            case GLIDE_EDGE_LEFT:
                if (std::fabs(old_x - m.x) <= 1.0 && raw_x < m.x && old_y >= m.y && old_y < m.bottom()) return true;
                break;
            case GLIDE_EDGE_RIGHT:
                if (std::fabs(old_x - (m.right() - 1.0)) <= 1.0 && raw_x > m.right() - 1.0 && old_y >= m.y && old_y < m.bottom()) return true;
                break;
            case GLIDE_EDGE_UP:
                if (std::fabs(old_y - m.y) <= 1.0 && raw_y < m.y && old_x >= m.x && old_x < m.right()) return true;
                break;
            default:
                if (std::fabs(old_y - (m.bottom() - 1.0)) <= 1.0 && raw_y > m.bottom() - 1.0 && old_x >= m.x && old_x < m.right()) return true;
                break;
        }
    }
    return false;
}

static void clamp_to_desktop(const std::vector<GlideMonitorRect>& ms, double& x, double& y) {
    for (const auto& m : ms) {
        if (m.contains(x, y)) return;
    }
    double best_distance = 0.0;
    double best_x = x;
    double best_y = y;
    bool found = false;
    for (const auto& m : ms) {
        double cx = std::fmax(m.x, std::fmin(m.right() - 1.0, x));
        double cy = std::fmax(m.y, std::fmin(m.bottom() - 1.0, y));
        double distance = std::hypot(cx - x, cy - y);
        if (!found || distance < best_distance) {
            found = true;
            best_distance = distance;
            best_x = cx;
            best_y = cy;
        }
    }
    x = best_x;
    y = best_y;
}

static BOOL CALLBACK monitor_enum_proc(HMONITOR handle, HDC, LPRECT, LPARAM data) {
    std::vector<GlideMonitorRect>* list = reinterpret_cast<std::vector<GlideMonitorRect>*>(data);
    MONITORINFOEXW info = {};
    info.cbSize = sizeof(info);
    if (!GetMonitorInfoW(handle, (MONITORINFO*)&info)) return TRUE;
    GlideMonitorRect rect;
    rect.id = (uint32_t)(uintptr_t)handle;
    rect.x = (double)info.rcMonitor.left;
    rect.y = (double)info.rcMonitor.top;
    rect.w = (double)(info.rcMonitor.right - info.rcMonitor.left);
    rect.h = (double)(info.rcMonitor.bottom - info.rcMonitor.top);
    rect.primary = (info.dwFlags & MONITORINFOF_PRIMARY) != 0;
    DEVMODEW mode = {};
    mode.dmSize = sizeof(mode);
    if (EnumDisplaySettingsW(info.szDevice, ENUM_CURRENT_SETTINGS, &mode)) {
        rect.pixel_w = (int)mode.dmPelsWidth;
        rect.pixel_h = (int)mode.dmPelsHeight;
    } else {
        rect.pixel_w = (int)rect.w;
        rect.pixel_h = (int)rect.h;
    }
    list->push_back(rect);
    return TRUE;
}

static void update_screen_metrics() {
    std::vector<GlideMonitorRect> list;
    EnumDisplayMonitors(NULL, NULL, monitor_enum_proc, (LPARAM)&list);
    if (list.empty()) {
        GlideMonitorRect rect;
        rect.w = (double)GetSystemMetrics(SM_CXSCREEN);
        rect.h = (double)GetSystemMetrics(SM_CYSCREEN);
        rect.pixel_w = (int)rect.w;
        rect.pixel_h = (int)rect.h;
        rect.primary = true;
        list.push_back(rect);
    }
    {
        std::lock_guard<std::mutex> lock(g_monitors_mutex);
        g_monitors = list;
    }
    for (const auto& rect : list) {
        if (rect.primary) {
            g_width.store((int)std::lround(rect.w));
            g_height.store((int)std::lround(rect.h));
        }
    }
}

static bool set_self_cursor(double x, double y) {
    g_self_move.store(true);
    const BOOL moved = SetCursorPos((int)std::lround(x), (int)std::lround(y));
    // A delayed move following SetCursorPos must be measured from the
    // remote position, not from where the physical mouse last moved.
    if (moved && g_mode.load() == GLIDE_MODE_RECEIVING) {
        g_last_x.store((double)std::lround(x));
        g_last_y.store((double)std::lround(y));
    }
    g_self_move.store(false);
    return moved != FALSE;
}

// ---------------------------------------------------------------------------
// Key translation (macOS CGKeyCode <-> Windows virtual key)
// ---------------------------------------------------------------------------

static uint64_t current_mac_flags() {
    uint64_t flags = 0;
    // Preserve the physical keyboard layout: Ctrl is Control, Win is Command.
    if (GetAsyncKeyState(VK_CONTROL) & 0x8000) flags |= MAC_FLAG_CONTROL;
    if ((GetAsyncKeyState(VK_LWIN) & 0x8000) || (GetAsyncKeyState(VK_RWIN) & 0x8000)) flags |= MAC_FLAG_COMMAND;
    if (GetAsyncKeyState(VK_SHIFT) & 0x8000) flags |= MAC_FLAG_SHIFT;
    if (GetAsyncKeyState(VK_MENU) & 0x8000) flags |= MAC_FLAG_ALT;
    return flags;
}

static void post_key(uint32_t vk, bool down, uint64_t extra_mac_flags = 0) {
    (void)extra_mac_flags;
    INPUT input = {};
    input.type = INPUT_KEYBOARD;
    input.ki.wVk = (WORD)vk;
    input.ki.dwFlags = (down ? 0 : KEYEVENTF_KEYUP) | (is_extended_vk(vk) ? KEYEVENTF_EXTENDEDKEY : 0);
    input.ki.dwExtraInfo = GLIDE_MARKER;
    SendInput(1, &input, sizeof(INPUT));
}

static void post_chord(const uint32_t* vks, int count) {
    for (int i = 0; i < count; ++i) post_key(vks[i], true);
    for (int i = count - 1; i >= 0; --i) post_key(vks[i], false);
}

static void post_button(int button, bool down, double x, double y) {
    INPUT input = {};
    input.type = INPUT_MOUSE;
    DWORD flag = 0;
    switch (button) {
        case 0: flag = down ? MOUSEEVENTF_LEFTDOWN : MOUSEEVENTF_LEFTUP; break;
        case 1: flag = down ? MOUSEEVENTF_RIGHTDOWN : MOUSEEVENTF_RIGHTUP; break;
        case 2: flag = down ? MOUSEEVENTF_MIDDLEDOWN : MOUSEEVENTF_MIDDLEUP; break;
        default:
            flag = down ? MOUSEEVENTF_XDOWN : MOUSEEVENTF_XUP;
            input.mi.mouseData = (button == 3) ? XBUTTON1 : XBUTTON2;
            break;
    }
    input.mi.dwFlags = flag;
    input.mi.dwExtraInfo = GLIDE_MARKER;
    input.mi.dx = (LONG)x;
    input.mi.dy = (LONG)y;
    SendInput(1, &input, sizeof(INPUT));
}

static void post_wheel(int32_t dx, int32_t dy) {
    if (dy != 0) {
        INPUT input = {};
        input.type = INPUT_MOUSE;
        input.mi.dwFlags = MOUSEEVENTF_WHEEL;
        input.mi.mouseData = (DWORD)dy;
        input.mi.dwExtraInfo = GLIDE_MARKER;
        SendInput(1, &input, sizeof(INPUT));
    }
    if (dx != 0) {
        INPUT input = {};
        input.type = INPUT_MOUSE;
        input.mi.dwFlags = MOUSEEVENTF_HWHEEL;
        input.mi.mouseData = (DWORD)dx;
        input.mi.dwExtraInfo = GLIDE_MARKER;
        SendInput(1, &input, sizeof(INPUT));
    }
}

extern "C" void glide_native_force_release(void) {
    for (int vk : g_injected_keys) post_key((uint32_t)vk, false);
    g_injected_keys.clear();
    for (const auto& entry : g_injected_buttons) {
        if (entry.second) post_button(entry.first, false, g_virtual_x.load(), g_virtual_y.load());
    }
    g_injected_buttons.clear();
}

extern "C" void glide_native_show_cursor(void) {
    if (g_cursor_hidden.exchange(false)) ShowCursor(TRUE);
}

extern "C" void glide_native_hide_cursor(void) {
    if (!g_cursor_hidden.exchange(true)) ShowCursor(FALSE);
}

static void fail_safe_to_local(void) {
    g_mode.store(GLIDE_MODE_LOCAL);
    glide_native_force_release();
    glide_native_show_cursor();
    g_edge_latch.store(false);
    g_edge_accum.store(0.0);
    g_move_accum_x.store(0.0);
    g_move_accum_y.store(0.0);
    g_return_latch.store(false);
    g_takeover_sent.store(false);
    g_takeover_accum.store(0.0);
    g_emergency_latch.store(false);
}

extern "C" void glide_native_arm_edges(int32_t edge_mask) {
    update_screen_metrics();
    fail_safe_to_local();
    g_edge_mask.store(edge_mask);
}

extern "C" void glide_native_begin_sending(void) {
    update_screen_metrics();
    POINT point = {};
    g_park_valid = GetCursorPos(&point) != FALSE;
    g_park_x.store((double)point.x);
    g_park_y.store((double)point.y);
    g_last_x.store((double)point.x);
    g_last_y.store((double)point.y);
    g_mode.store(GLIDE_MODE_SENDING);
    g_edge_latch.store(false);
    g_edge_accum.store(0.0);
    g_move_accum_x.store(0.0);
    g_move_accum_y.store(0.0);
    g_return_latch.store(false);
    g_takeover_sent.store(false);
    g_takeover_accum.store(0.0);
    g_emergency_latch.store(false);
    glide_native_hide_cursor();
}

// The hook consumes mouse motion. Correct any OS-side drift outside the
// hook, only while this PC is the controller and capture is active.
extern "C" int32_t glide_native_hold_cursor(void) {
    if (g_mode.load() != GLIDE_MODE_SENDING) return 0;
    POINT point = {};
    if (!GetCursorPos(&point)) return -1;
    if (!g_park_valid) {
        g_park_x.store(point.x);
        g_park_y.store(point.y);
        g_last_x.store(point.x);
        g_last_y.store(point.y);
        g_park_valid = true;
        return 0;
    }
    const double x = g_park_x.load(), y = g_park_y.load();
    if (point.x == x && point.y == y) return 0;
    return set_self_cursor(x, y) ? 1 : -2;
}

extern "C" void glide_native_begin_receiving(int32_t sender_edge, uint16_t ratio) {
    update_screen_metrics();
    fail_safe_to_local();
    std::vector<GlideMonitorRect> ms = monitors_snapshot();
    // Enter through the edge facing the sender, on whichever local display
    // owns that stretch of the exposed desktop boundary.
    int entry_edge = GLIDE_EDGE_LEFT;
    switch (sender_edge) {
        case GLIDE_EDGE_RIGHT: entry_edge = GLIDE_EDGE_LEFT; break;
        case GLIDE_EDGE_LEFT: entry_edge = GLIDE_EDGE_RIGHT; break;
        case GLIDE_EDGE_UP: entry_edge = GLIDE_EDGE_DOWN; break;
        case GLIDE_EDGE_DOWN: entry_edge = GLIDE_EDGE_UP; break;
    }
    GlideDeskPoint point = point_on_edge(ms, entry_edge, (int64_t)ratio, 4.0);
    g_virtual_x.store(point.x);
    g_virtual_y.store(point.y);
    g_return_pressure = 0.0;
    g_return_edge.store(entry_edge);
    g_return_latch.store(false);
    g_takeover_sent.store(false);
    g_takeover_accum.store(0.0);
    g_last_x.store(std::lround(point.x));
    g_last_y.store(std::lround(point.y));
    g_mode.store(GLIDE_MODE_RECEIVING);
    set_self_cursor(point.x, point.y);
}

extern "C" void glide_native_restore_local_cursor(int32_t peer_side, uint16_t ratio) {
    update_screen_metrics();
    glide_native_show_cursor();
    std::vector<GlideMonitorRect> ms = monitors_snapshot();
    GlideDeskPoint point = point_on_edge(ms, peer_side, (int64_t)ratio, 0.0);
    g_virtual_x.store(point.x);
    g_virtual_y.store(point.y);
    set_self_cursor(point.x, point.y);
    fail_safe_to_local();
    set_self_cursor(point.x, point.y);
    g_edge_mask.store(0);
    update_screen_metrics();
}

extern "C" int32_t glide_native_monitors(GlideMonitorInfo* out, int32_t capacity) {
    update_screen_metrics();
    std::vector<GlideMonitorRect> ms = monitors_snapshot();
    if (!out || capacity <= 0) return (int32_t)ms.size();
    int32_t count = (int32_t)ms.size();
    if (count > capacity) count = capacity;
    for (int32_t i = 0; i < count; ++i) {
        const GlideMonitorRect& m = ms[(size_t)i];
        out[i].id = m.id;
        out[i].x = (int32_t)std::lround(m.x);
        out[i].y = (int32_t)std::lround(m.y);
        out[i].width = (int32_t)std::lround(m.w);
        out[i].height = (int32_t)std::lround(m.h);
        out[i].pixel_width = m.pixel_w;
        out[i].pixel_height = m.pixel_h;
        out[i].primary = m.primary ? 1 : 0;
    }
    return count;
}

extern "C" uint32_t glide_native_permissions(void) { return 7u; }
extern "C" void glide_native_request_permissions(void) {}
extern "C" void glide_native_request_permission(int32_t) {}

extern "C" void glide_native_set_gestures_enabled(int32_t enabled) {
    g_gestures_enabled.store(enabled != 0);
}

extern "C" void glide_native_screen_info(int32_t* width, int32_t* height, int32_t* pixel_width, int32_t* pixel_height, double* scale) {
    update_screen_metrics();
    int w = g_width.load();
    int h = g_height.load();
    if (width) *width = w;
    if (height) *height = h;
    if (pixel_width) *pixel_width = w;
    if (pixel_height) *pixel_height = h;
    if (scale) {
        HDC dc = GetDC(NULL);
        int dpi = dc ? GetDeviceCaps(dc, LOGPIXELSX) : 96;
        if (dc) ReleaseDC(NULL, dc);
        *scale = dpi > 0 ? (double)dpi / 96.0 : 1.0;
    }
}

extern "C" void glide_native_inject_move(int32_t dx, int32_t dy) {
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    std::vector<GlideMonitorRect> ms = monitors_snapshot();
    double old_x = g_virtual_x.load();
    double old_y = g_virtual_y.load();
    double raw_x = old_x + (double)dx;
    double raw_y = old_y + (double)dy;

    int return_edge = g_return_edge.load();
    bool outward = (return_edge == GLIDE_EDGE_LEFT && dx < 0) ||
                   (return_edge == GLIDE_EDGE_RIGHT && dx > 0) ||
                   (return_edge == GLIDE_EDGE_UP && dy < 0) ||
                   (return_edge == GLIDE_EDGE_DOWN && dy > 0);
    const bool pushing = outward && pushing_out(ms, return_edge, old_x, old_y, raw_x, raw_y);
    const double now = now_seconds();
    if (!pushing || now - g_last_push > 0.15) g_return_pressure = 0.0;
    if (pushing) {
        g_last_push = now;
        const double travel = return_edge == GLIDE_EDGE_LEFT || return_edge == GLIDE_EDGE_RIGHT
            ? std::fabs((double)dx) : std::fabs((double)dy);
        // Require at least two outward samples. A single touchpad twitch
        // during click or scroll must not return to the controlling Mac.
        g_return_pressure += std::fmin(6.0, travel);
    }
    if (g_return_pressure >= 8.0) {
        g_return_latch.store(true);
        GlideEventCallback cb = g_callback.load();
        if (cb) cb(GLIDE_EV_RETURN, ratio_at(ms, return_edge, old_x, old_y), 0, 0, 0);
        return;
    }

    double nx = raw_x;
    double ny = raw_y;
    clamp_to_desktop(ms, nx, ny);
    g_virtual_x.store(nx);
    g_virtual_y.store(ny);
    set_self_cursor(nx, ny);
}

extern "C" void glide_native_inject_button(uint8_t button, bool down) {
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    post_button(button, down != 0, g_virtual_x.load(), g_virtual_y.load());
    g_injected_buttons[(int)button] = down != 0;
}

extern "C" void glide_native_inject_scroll_ex(int32_t dx, int32_t dy, int32_t continuous, int64_t phase, int64_t momentum) {
    (void)phase;
    (void)momentum;
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    // macOS sends pixel deltas (trackpad) or notches (wheel). Windows wants
    // wheel units: 120 per notch, and roughly 40 px of scrolling per notch.
    int scale = continuous ? 3 : 120;
    int64_t scaled_x = (int64_t)dx * (int64_t)scale;
    int64_t scaled_y = (int64_t)dy * (int64_t)scale;
    if (scaled_x > INT32_MAX) scaled_x = INT32_MAX;
    if (scaled_x < INT32_MIN) scaled_x = INT32_MIN;
    if (scaled_y > INT32_MAX) scaled_y = INT32_MAX;
    if (scaled_y < INT32_MIN) scaled_y = INT32_MIN;
    post_wheel((int32_t)scaled_x, (int32_t)scaled_y);
}

extern "C" void glide_native_inject_key(uint16_t keycode, uint8_t action, uint64_t flags, bool is_modifier) {
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    uint32_t vk = vk_from_mac(keycode);
    if (!vk) return;
    // macOS FlagsChanged carries the state in flags, not in action. Honour it
    // so Command, Option, Shift and Control are released on the Windows peer.
    const bool down = mac_key_down(
        keycode, action, flags, is_modifier,
        g_injected_keys.find((int)vk) != g_injected_keys.end());
    post_key(vk, down);
    if (down) g_injected_keys.insert((int)vk);
    else g_injected_keys.erase((int)vk);
}

extern "C" void glide_native_inject_gesture(int32_t kind, int64_t a, int64_t b, double v1, double v2, double v3) {
    (void)a;
    (void)v2;
    (void)v3;
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    switch (kind) {
        case GLIDE_GESTURE_ZOOM: {
            const uint32_t plus[] = {VK_CONTROL, VK_OEM_PLUS};
            const uint32_t minus[] = {VK_CONTROL, VK_OEM_MINUS};
            if (v1 > 0.001) post_chord(plus, 2);
            else if (v1 < -0.001) post_chord(minus, 2);
            break;
        }
        case GLIDE_GESTURE_DOCK: {
            if (b == 1) {
                // Horizontal: switch virtual desktop.
                const uint32_t left[] = {VK_LWIN, VK_CONTROL, VK_LEFT};
                const uint32_t right[] = {VK_LWIN, VK_CONTROL, VK_RIGHT};
                if (v1 < 0) post_chord(left, 3);
                else post_chord(right, 3);
            } else if (b == 2) {
                const uint32_t task_view[] = {VK_LWIN, VK_TAB};
                const uint32_t desktop[] = {VK_LWIN, 'D'};
                if (v1 < 0) post_chord(task_view, 2);
                else post_chord(desktop, 2);
            } else {
                const uint32_t desktop[] = {VK_LWIN, 'D'};
                post_chord(desktop, 2);
            }
            break;
        }
        case GLIDE_GESTURE_SWIPE: {
            const uint32_t back[] = {VK_MENU, VK_LEFT};
            const uint32_t forward[] = {VK_MENU, VK_RIGHT};
            if (v1 < 0) post_chord(forward, 2);
            else post_chord(back, 2);
            break;
        }
        default:
            break;
    }
}

// ---------------------------------------------------------------------------
// Low-level hooks
// ---------------------------------------------------------------------------

static void flush_captured_move() {
    GlideEventCallback cb = g_callback.load();
    if (!cb) return;
    double ax = g_move_accum_x.load();
    double ay = g_move_accum_y.load();
    int64_t ix = (int64_t)ax;
    int64_t iy = (int64_t)ay;
    g_move_accum_x.store(ax - (double)ix);
    g_move_accum_y.store(ay - (double)iy);
    if (ix != 0 || iy != 0) {
        cb(GLIDE_EV_MOVE, ix, iy, 0, 0);
    }
}

static LRESULT CALLBACK mouse_proc(int code, WPARAM wParam, LPARAM lParam) {
    if (code >= 0) {
        MSLLHOOKSTRUCT* info = (MSLLHOOKSTRUCT*)lParam;
        if (info->dwExtraInfo != GLIDE_MARKER && !g_self_move.load()) {
            int mode = g_mode.load();
            if (mode == GLIDE_MODE_SENDING) {
                switch (wParam) {
                    case WM_MOUSEMOVE: {
                        double dx = info->pt.x - g_last_x.load();
                        double dy = info->pt.y - g_last_y.load();
                        g_move_accum_x.store(g_move_accum_x.load() + dx);
                        g_move_accum_y.store(g_move_accum_y.load() + dy);
                        flush_captured_move();
                        return 1;
                    }
                    case WM_LBUTTONDOWN: flush_captured_move(); if (g_callback.load()) g_callback.load()(GLIDE_EV_BUTTON, 0, 1, 0, 0); return 1;
                    case WM_LBUTTONUP: flush_captured_move(); if (g_callback.load()) g_callback.load()(GLIDE_EV_BUTTON, 0, 0, 0, 0); return 1;
                    case WM_RBUTTONDOWN: flush_captured_move(); if (g_callback.load()) g_callback.load()(GLIDE_EV_BUTTON, 1, 1, 0, 0); return 1;
                    case WM_RBUTTONUP: flush_captured_move(); if (g_callback.load()) g_callback.load()(GLIDE_EV_BUTTON, 1, 0, 0, 0); return 1;
                    case WM_MBUTTONDOWN: flush_captured_move(); if (g_callback.load()) g_callback.load()(GLIDE_EV_BUTTON, 2, 1, 0, 0); return 1;
                    case WM_MBUTTONUP: flush_captured_move(); if (g_callback.load()) g_callback.load()(GLIDE_EV_BUTTON, 2, 0, 0, 0); return 1;
                    case WM_XBUTTONDOWN:
                    case WM_XBUTTONUP: {
                        flush_captured_move();
                        int button = (HIWORD(info->mouseData) == XBUTTON1) ? 3 : 4;
                        if (g_callback.load()) g_callback.load()(GLIDE_EV_BUTTON, button, wParam == WM_XBUTTONDOWN ? 1 : 0, 0, 0);
                        return 1;
                    }
                    case WM_MOUSEWHEEL: {
                        flush_captured_move();
                        int64_t dy = (int64_t)(int16_t)HIWORD(info->mouseData);
                        if (g_callback.load()) g_callback.load()(GLIDE_EV_SCROLL, 0, dy, 0, 0);
                        return 1;
                    }
                    case WM_MOUSEHWHEEL: {
                        flush_captured_move();
                        int64_t dx = (int64_t)(int16_t)HIWORD(info->mouseData);
                        if (g_callback.load()) g_callback.load()(GLIDE_EV_SCROLL, dx, 0, 0, 0);
                        return 1;
                    }
                    default:
                        break;
                }
            } else if (mode == GLIDE_MODE_LOCAL) {
                if (wParam == WM_MOUSEMOVE && !g_edge_latch.load()) {
                    int mask = g_edge_mask.load();
                    if (mask != 0) {
                        double x = info->pt.x;
                        double y = info->pt.y;
                        double dx = x - g_last_x.load();
                        double dy = y - g_last_y.load();
                        g_last_x.store(x);
                        g_last_y.store(y);
                        std::vector<GlideMonitorRect> ms = monitors_snapshot();
                        const GlideMonitorRect* current = nullptr;
                        for (const auto& m : ms) {
                            if (m.contains(x, y)) {
                                current = &m;
                                break;
                            }
                        }
                        int pushing = -1;
                        double travel = 0.0;
                        if (current) {
                            const GlideMonitorRect& m = *current;
                            struct EdgeCheck { int edge; bool at_boundary; double travel; };
                            EdgeCheck checks[4] = {
                                {GLIDE_EDGE_RIGHT, x >= m.right() - 1.0 && dx > 0.0, dx},
                                {GLIDE_EDGE_LEFT, x <= m.x && dx < 0.0, -dx},
                                {GLIDE_EDGE_UP, y <= m.y && dy < 0.0, -dy},
                                {GLIDE_EDGE_DOWN, y >= m.bottom() - 1.0 && dy > 0.0, dy},
                            };
                            for (const auto& check : checks) {
                                if (!(mask & (1 << check.edge))) continue;
                                if (!check.at_boundary || check.travel <= 0.0) continue;
                                // Between two local monitors the OS keeps the
                                // pointer: only the outer desktop exits.
                                if (!monitor_edge_exposed(ms, m, check.edge)) continue;
                                pushing = check.edge;
                                travel = check.travel;
                                break;
                            }
                        }
                        if (pushing >= 0) {
                            double accum = g_edge_accum.load() + travel;
                            if (accum >= 4.0) {
                                g_edge_latch.store(true);
                                g_edge_accum.store(0.0);
                                GlideEventCallback cb = g_callback.load();
                                if (cb) cb(GLIDE_EV_EDGE, pushing, ratio_at(ms, pushing, x, y), 0, 0);
                            } else {
                                g_edge_accum.store(accum);
                            }
                        } else {
                            g_edge_accum.store(0.0);
                        }
                    }
                }
            } else if (mode == GLIDE_MODE_RECEIVING) {
                // SendInput may come back without our tag. Pass injected
                // events to the target window without claiming local control.
                if (!(info->flags & LLMHF_INJECTED) && !g_return_latch.load()) {
                    bool takeover = false;
                    if (wParam == WM_MOUSEMOVE) {
                        double dx = info->pt.x - g_last_x.load();
                        double dy = info->pt.y - g_last_y.load();
                        g_last_x.store((double)info->pt.x);
                        g_last_y.store((double)info->pt.y);
                        double accum = g_takeover_accum.load() + std::fabs(dx) + std::fabs(dy);
                        if (accum >= 12.0) takeover = true;
                        else g_takeover_accum.store(accum);
                    } else if (wParam == WM_LBUTTONDOWN || wParam == WM_RBUTTONDOWN || wParam == WM_MBUTTONDOWN ||
                               wParam == WM_XBUTTONDOWN || wParam == WM_MOUSEWHEEL || wParam == WM_MOUSEHWHEEL) {
                        takeover = true;
                    }
                    if (takeover && !g_takeover_sent.exchange(true)) {
                        GlideEventCallback cb = g_callback.load();
                        if (cb) cb(GLIDE_EV_TAKEOVER, (int64_t)wParam, 0, 0, 0);
                    }
                }
            }
        }
    }
    return CallNextHookEx(g_mouse_hook, code, wParam, lParam);
}

static LRESULT CALLBACK keyboard_proc(int code, WPARAM wParam, LPARAM lParam) {
    if (code >= 0) {
        KBDLLHOOKSTRUCT* info = (KBDLLHOOKSTRUCT*)lParam;
        if (info->dwExtraInfo != GLIDE_MARKER) {
            int mode = g_mode.load();
            bool down = wParam == WM_KEYDOWN || wParam == WM_SYSKEYDOWN;
            bool up = wParam == WM_KEYUP || wParam == WM_SYSKEYUP;
            if ((down || up) && mode == GLIDE_MODE_SENDING) {
                uint32_t vk = info->vkCode;
                bool ctrl = (GetAsyncKeyState(VK_CONTROL) & 0x8000) != 0;
                bool alt = (GetAsyncKeyState(VK_MENU) & 0x8000) != 0;
                if (vk == VK_ESCAPE && ctrl && alt) {
                    if (down && !g_emergency_latch.exchange(true)) {
                        GlideEventCallback cb = g_callback.load();
                        if (cb) cb(GLIDE_EV_EMERGENCY, 0, 0, 0, 0);
                    }
                    return 1;
                }
                MacKey mapped = mac_from_vk(vk);
                if (mapped.code != 0xFFFF) {
                    GlideEventCallback cb = g_callback.load();
                    if (cb) cb(GLIDE_EV_KEY, mapped.code, down ? 0 : 1, (int64_t)current_mac_flags(), mapped.is_modifier ? 1 : 0);
                }
                return 1;
            }
            if (down && mode == GLIDE_MODE_RECEIVING && !(info->flags & LLKHF_INJECTED) && !g_return_latch.load()) {
                if (!g_takeover_sent.exchange(true)) {
                    GlideEventCallback cb = g_callback.load();
                    if (cb) cb(GLIDE_EV_TAKEOVER, (int64_t)wParam, 0, 0, 0);
                }
            }
        }
    }
    return CallNextHookEx(g_keyboard_hook, code, wParam, lParam);
}

static void tap_thread_main() {
    g_tap_thread_id.store(GetCurrentThreadId());
    update_screen_metrics();
    g_mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, mouse_proc, GetModuleHandleW(NULL), 0);
    g_keyboard_hook = SetWindowsHookExW(WH_KEYBOARD_LL, keyboard_proc, GetModuleHandleW(NULL), 0);
    g_tap_ready.store(g_mouse_hook != nullptr && g_keyboard_hook != nullptr);
    MSG msg = {};
    while (!g_stop_requested.load() && GetMessage(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessage(&msg);
    }
    if (g_mouse_hook) UnhookWindowsHookEx(g_mouse_hook);
    if (g_keyboard_hook) UnhookWindowsHookEx(g_keyboard_hook);
    g_mouse_hook = nullptr;
    g_keyboard_hook = nullptr;
    g_tap_ready.store(false);
    g_tap_thread_id.store(0);
}

extern "C" int32_t glide_native_install_tap(GlideEventCallback callback) {
    g_callback.store(callback);
    if (g_tap_ready.load()) return 0;
    g_stop_requested.store(false);
    g_tap_thread = std::thread(tap_thread_main);
    return 0;
}

extern "C" int32_t glide_native_tap_ready(void) {
    return g_tap_ready.load() ? 1 : 0;
}

extern "C" void glide_native_shutdown(void) {
    g_stop_requested.store(true);
    DWORD thread_id = g_tap_thread_id.load();
    if (thread_id) PostThreadMessageW(thread_id, WM_QUIT, 0, 0);
    if (g_tap_thread.joinable()) g_tap_thread.join();
    fail_safe_to_local();
}

// ---------------------------------------------------------------------------
// Clipboard (CF_UNICODETEXT, sequence number as the change counter)
// ---------------------------------------------------------------------------

extern "C" int64_t glide_clipboard_change_count(void) {
    return (int64_t)GetClipboardSequenceNumber();
}

static bool open_clipboard_with_retry() {
    for (int i = 0; i < 8; ++i) {
        if (OpenClipboard(NULL)) return true;
        Sleep(10);
    }
    return false;
}

extern "C" uint16_t* glide_clipboard_read_utf8(void) {
    if (!open_clipboard_with_retry()) return nullptr;
    HANDLE handle = GetClipboardData(CF_UNICODETEXT);
    if (!handle) {
        CloseClipboard();
        return nullptr;
    }
    wchar_t* data = (wchar_t*)GlobalLock(handle);
    if (!data) {
        CloseClipboard();
        return nullptr;
    }
    const size_t capacity = GlobalSize(handle) / sizeof(wchar_t);
    const size_t limit = capacity < 256 * 1024 + 1 ? capacity : 256 * 1024 + 1;
    const wchar_t* end = std::wmemchr(data, L'\0', limit);
    if (!end) {
        GlobalUnlock(handle);
        CloseClipboard();
        return nullptr;
    }
    const size_t len = end - data;
    uint16_t* out = (uint16_t*)std::malloc((len + 1) * sizeof(uint16_t));
    if (out) std::memcpy(out, data, (len + 1) * sizeof(wchar_t));
    GlobalUnlock(handle);
    CloseClipboard();
    return out;
}

extern "C" void glide_clipboard_free(uint16_t* text) {
    std::free(text);
}

extern "C" int32_t glide_clipboard_write_utf8(const uint16_t* utf16) {
    if (!utf16) return 0;
    if (!open_clipboard_with_retry()) return 0;
    EmptyClipboard();
    size_t len = wcslen((const wchar_t*)utf16);
    HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, (len + 1) * sizeof(wchar_t));
    if (!mem) {
        CloseClipboard();
        return 0;
    }
    wchar_t* dst = (wchar_t*)GlobalLock(mem);
    if (!dst) {
        GlobalFree(mem);
        CloseClipboard();
        return 0;
    }
    std::memcpy(dst, utf16, (len + 1) * sizeof(wchar_t));
    GlobalUnlock(mem);
    SetClipboardData(CF_UNICODETEXT, mem);
    CloseClipboard();
    return 1;
}

extern "C" void glide_native_open_path(const uint16_t* utf16) {
    if (!utf16) return;
    ShellExecuteW(NULL, L"open", (const wchar_t*)utf16, NULL, NULL, SW_SHOWNORMAL);
}
