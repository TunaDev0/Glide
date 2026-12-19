// Glide macOS input and clipboard bridge.
// Plain C ABI, linked directly into the main Tauri binary so TCC attributes permissions
// to the Glide app bundle.

#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <Foundation/Foundation.h>

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <map>
#include <mutex>
#include <set>
#include <thread>
#include <unistd.h>
#include <vector>

// Event kinds passed to Rust. Keep in sync with crates/glide-mac/src/ffi.rs.
enum GlideEventKind {
    GLIDE_EV_EDGE = 1,       // a=edge(0 left,1 right), b=ratio
    GLIDE_EV_MOVE = 2,       // a=dx, b=dy
    GLIDE_EV_BUTTON = 3,     // a=button(0 left,1 right,2 center,other), b=down
    GLIDE_EV_SCROLL = 4,     // a=dx, b=dy
    GLIDE_EV_KEY = 5,        // a=keycode, b=action(0 down,1 up,2 repeat), c=flags, d=is_modifier
    GLIDE_EV_EMERGENCY = 6,  // Ctrl+Option+Esc consumed locally
    GLIDE_EV_RETURN = 7,     // a=ratio: remote cursor crossed the return edge
    GLIDE_EV_TAKEOVER = 8,   // physical local input while receiving
};

enum GlideMode {
    GLIDE_MODE_LOCAL = 0,
    GLIDE_MODE_SENDING = 1,
    GLIDE_MODE_RECEIVING = 2,
};

typedef void (*GlideEventCallback)(int32_t kind, int64_t a, int64_t b, int64_t c, int64_t d);
// Gesture/scroll channel: kind selects the payload (see GlideGestureKind).
typedef void (*GlideGestureCallback)(int32_t kind, int64_t a, int64_t b, double v1, double v2, double v3);

enum GlideGestureKind {
    GLIDE_GESTURE_ZOOM = 1,    // a=phase, v1=magnification
    GLIDE_GESTURE_ROTATE = 2,  // a=phase, v1=rotation degrees
    GLIDE_GESTURE_DOCK = 3,    // a=phase, b=motion, v1=progress, v2=exit velocity
    GLIDE_GESTURE_SMART = 4,   // double-tap with two fingers (no remote equivalent)
    GLIDE_GESTURE_SWIPE = 5,   // a=phase, v1=deltaX (back/forward)
    GLIDE_GESTURE_SCROLL = 6,  // a=phase, b=momentum, v1=dx, v2=dy, v3=continuous
};

static const uint64_t GLIDE_MARKER = 0x474C494445ULL; // "GLIDE"
static const int GLIDE_EDGE_LEFT = 0;
static const int GLIDE_EDGE_RIGHT = 1;
static const int GLIDE_EDGE_UP = 2;    // peer above this Mac
static const int GLIDE_EDGE_DOWN = 3;  // peer below this Mac

static std::atomic<int> g_mode{GLIDE_MODE_LOCAL};
static std::atomic<int> g_peer_side{GLIDE_EDGE_RIGHT};
static std::atomic<int> g_width{1920};
static std::atomic<int> g_height{1080};
static std::atomic<double> g_edge_accum{0.0};
static std::atomic<bool> g_edge_latch{false};
static std::atomic<double> g_move_accum_x{0.0};
static std::atomic<double> g_move_accum_y{0.0};
static std::atomic<double> g_virtual_x{0.0};
static std::atomic<double> g_virtual_y{0.0};
static std::atomic<int> g_return_edge{GLIDE_EDGE_LEFT};
static std::atomic<bool> g_return_latch{false};
static std::atomic<bool> g_takeover_sent{false};
static std::atomic<double> g_takeover_accum{0.0};
static std::atomic<bool> g_cursor_hidden{false};
// Serialize cursor corrections with handoff and release. Never wait on the HID thread.
static std::mutex g_park_lock;
static std::atomic<bool> g_park_pending{false};
static CGPoint g_parked = CGPointZero;
static bool g_have_parked = false;
static CGError g_detach_result = kCGErrorSuccess;
static CGError g_hide_result = kCGErrorSuccess;
static std::atomic<bool> g_emergency_latch{false};
static std::atomic<GlideEventCallback> g_callback{nullptr};
static std::atomic<GlideGestureCallback> g_gesture_callback{nullptr};
static std::atomic<bool> g_gestures_enabled{true};
static std::atomic<bool> g_tap_ready{false};
static std::atomic<CFMachPortRef> g_tap{nullptr};
static std::atomic<CFRunLoopRef> g_run_loop{nullptr};
static std::atomic<bool> g_thread_running{false};
static std::atomic<bool> g_stop_requested{false};
static std::thread g_tap_thread;

struct InjectedState {
    std::set<int> keys_down;
    std::map<int, bool> buttons_down;
    int click_count = 0;
    int last_click_button = -1;
    double last_click_time = 0.0;
    double last_click_x = 0.0;
    double last_click_y = 0.0;
};
static InjectedState g_injected;

static inline double now_seconds() {
    using namespace std::chrono;
    return duration<double>(steady_clock::now().time_since_epoch()).count();
}

// ---------------------------------------------------------------------------
// Multi-monitor geometry
// Every display keeps its own rectangle in the global desktop coordinate space
// (points, origin at the primary display's top-left corner, y downwards).
// The virtual cursor lives in that same space, so it can travel across every
// attached screen; only edges facing no other local monitor are "exits".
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

// C ABI mirror of RawMonitor in crates/glide-mac/src/lib.rs.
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

/// True when the middle of this monitor's edge faces empty desktop rather than
/// another local screen. Crossing there must hand over to a peer; crossing
/// between two local monitors stays a plain OS pointer move.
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

/// Extent of the exposed boundary on one side, along the edge axis. Ratios on
/// the wire always refer to this span, on both ends of a handoff.
static GlideEdgeSpan exposed_span(const std::vector<GlideMonitorRect>& ms, int edge) {
    GlideEdgeSpan span;
    for (const auto& m : ms) {
        if (!monitor_edge_exposed(ms, m, edge)) continue;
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
    if (!span.valid) {
        for (const auto& m : ms) {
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

/// Absolute desktop point on the exposed boundary of `edge`, at `ratio` of its
/// span and `inset` logical units inside the monitor that owns that stretch.
static GlideDeskPoint point_on_edge(const std::vector<GlideMonitorRect>& ms, int edge, int64_t ratio, double inset) {
    GlideEdgeSpan span = exposed_span(ms, edge);
    double fraction = (double)std::fmax(0, std::fmin(65535, ratio)) / 65535.0;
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
        case GLIDE_EDGE_LEFT:
            point.x = m.x + inset;
            point.y = clamped;
            break;
        case GLIDE_EDGE_RIGHT:
            point.x = m.right() - 1.0 - inset;
            point.y = clamped;
            break;
        case GLIDE_EDGE_UP:
            point.x = clamped;
            point.y = m.y + inset;
            break;
        default:
            point.x = clamped;
            point.y = m.bottom() - 1.0 - inset;
            break;
    }
    return point;
}

/// True when a move from (old) to (raw) pushes out of the desktop through the
/// exposed boundary of `edge`. Internal boundaries between local monitors never
/// qualify, so the pointer can cross them freely while being controlled.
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

/// Keeps the virtual cursor on a real display: free inside the union of every
/// monitor, snapped to the nearest screen when a delta aims at empty desktop.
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

static void update_screen_metrics() {
    uint32_t count = 0;
    CGGetActiveDisplayList(0, nullptr, &count);
    std::vector<CGDirectDisplayID> ids(count);
    if (count > 0) CGGetActiveDisplayList(count, ids.data(), &count);
    std::vector<GlideMonitorRect> list;
    CGDirectDisplayID main_display = CGMainDisplayID();
    for (uint32_t i = 0; i < count; ++i) {
        CGDirectDisplayID display = ids[i];
        CGRect bounds = CGDisplayBounds(display);
        if (bounds.size.width <= 0 || bounds.size.height <= 0) continue;
        GlideMonitorRect rect;
        rect.id = display;
        rect.x = bounds.origin.x;
        rect.y = bounds.origin.y;
        rect.w = bounds.size.width;
        rect.h = bounds.size.height;
        rect.pixel_w = (int)CGDisplayPixelsWide(display);
        rect.pixel_h = (int)CGDisplayPixelsHigh(display);
        rect.primary = display == main_display;
        list.push_back(rect);
    }
    if (list.empty()) {
        // Permissions or a headless session: keep a usable primary rectangle.
        CGRect bounds = CGDisplayBounds(main_display);
        GlideMonitorRect rect;
        rect.id = main_display;
        rect.w = bounds.size.width > 0 ? bounds.size.width : 1920;
        rect.h = bounds.size.height > 0 ? bounds.size.height : 1080;
        rect.pixel_w = (int)CGDisplayPixelsWide(main_display);
        rect.pixel_h = (int)CGDisplayPixelsHigh(main_display);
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

static bool create_marked_source(CGEventSourceRef* out_source) {
    CGEventSourceRef source = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    if (!source) return false;
    CGEventSourceSetUserData(source, (int64_t)GLIDE_MARKER);
    CGEventSourceSetLocalEventsSuppressionInterval(source, 0.0);
    *out_source = source;
    return true;
}

extern "C" void glide_native_force_release(void) {
    // Release injected keys first, then mouse buttons, at the last virtual cursor position.
    CGPoint point = CGPointMake(g_virtual_x.load(), g_virtual_y.load());
    CGEventSourceRef source = nullptr;
    if (create_marked_source(&source)) {
        for (int keycode : g_injected.keys_down) {
            CGEventRef up = CGEventCreateKeyboardEvent(source, (CGKeyCode)keycode, false);
            if (up) {
                CGEventSetFlags(up, (CGEventFlags)0);
                CGEventPost(kCGHIDEventTap, up);
                CFRelease(up);
            }
        }
        for (const auto& entry : g_injected.buttons_down) {
            if (!entry.second) continue;
            int button = entry.first;
            CGEventType type = kCGEventOtherMouseUp;
            CGMouseButton cgButton = (CGMouseButton)kCGMouseButtonCenter;
            if (button == 0) { type = kCGEventLeftMouseUp; cgButton = kCGMouseButtonLeft; }
            else if (button == 1) { type = kCGEventRightMouseUp; cgButton = kCGMouseButtonRight; }
            CGEventRef up = CGEventCreateMouseEvent(source, type, point, cgButton);
            if (up) {
                CGEventSetIntegerValueField(up, kCGMouseEventButtonNumber, button);
                CGEventPost(kCGHIDEventTap, up);
                CFRelease(up);
            }
        }
        CFRelease(source);
    }
    g_injected.keys_down.clear();
    g_injected.buttons_down.clear();
    g_injected.click_count = 0;
    g_injected.last_click_button = -1;
}

extern "C" void glide_native_show_cursor(void) {
    if (g_cursor_hidden.exchange(false)) {
        CGDisplayShowCursor(CGMainDisplayID());
    }
}

extern "C" void glide_native_hide_cursor(void) {
    if (!g_cursor_hidden.load()) {
        g_hide_result = CGDisplayHideCursor(CGMainDisplayID());
        g_cursor_hidden.store(g_hide_result == kCGErrorSuccess);
    }
}

static void fail_safe_to_local(void) {
    g_mode.store(GLIDE_MODE_LOCAL);
    {
        std::lock_guard<std::mutex> guard(g_park_lock);
        g_have_parked = false;
    }
    // Re-link the hardware mouse to the on-screen cursor (see begin_sending).
    CGAssociateMouseAndMouseCursorPosition(true);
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

static void post_mouse_event(CGEventSourceRef source, CGEventType type, CGPoint point, CGMouseButton button, int button_number, double dx, double dy) {
    CGEventRef event = CGEventCreateMouseEvent(source, type, point, button);
    if (!event) return;
    CGEventSetIntegerValueField(event, kCGMouseEventButtonNumber, button_number);
    CGEventSetIntegerValueField(event, kCGMouseEventDeltaX, (int64_t)std::llround(dx));
    CGEventSetIntegerValueField(event, kCGMouseEventDeltaY, (int64_t)std::llround(dy));
    CGEventPost(kCGHIDEventTap, event);
    CFRelease(event);
}

// A Tokio worker can execute many consecutive moves. Reuse its marked
// source without ever sharing a mutable event source across threads.
struct MotionSource {
    CGEventSourceRef value = nullptr;
    ~MotionSource() { if (value) CFRelease(value); }
};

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
    if (outward && pushing_out(ms, return_edge, old_x, old_y, raw_x, raw_y)) {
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

    static thread_local MotionSource motion;
    if (!motion.value && !create_marked_source(&motion.value)) return;

    CGEventType move_type = kCGEventMouseMoved;
    CGMouseButton move_button = kCGMouseButtonLeft;
    int move_number = 0;
    if (g_injected.buttons_down[0]) { move_type = kCGEventLeftMouseDragged; }
    else if (g_injected.buttons_down[1]) { move_type = kCGEventRightMouseDragged; move_button = kCGMouseButtonRight; move_number = 1; }
    else {
        for (const auto& entry : g_injected.buttons_down) {
            if (entry.second && entry.first >= 2) {
                move_type = kCGEventOtherMouseDragged;
                move_number = entry.first;
                move_button = (CGMouseButton)kCGMouseButtonCenter;
                break;
            }
        }
    }
    double applied_x = nx - old_x;
    double applied_y = ny - old_y;
    post_mouse_event(motion.value, move_type, CGPointMake(nx, ny), move_button, move_number, applied_x, applied_y);
}

extern "C" void glide_native_inject_button(uint8_t button, bool down) {
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    CGPoint point = CGPointMake(g_virtual_x.load(), g_virtual_y.load());
    CGEventSourceRef source = nullptr;
    if (!create_marked_source(&source)) return;

    CGEventType type;
    CGMouseButton cgButton;
    int button_number = (int)button;
    if (button == 0) { type = down ? kCGEventLeftMouseDown : kCGEventLeftMouseUp; cgButton = kCGMouseButtonLeft; }
    else if (button == 1) { type = down ? kCGEventRightMouseDown : kCGEventRightMouseUp; cgButton = kCGMouseButtonRight; }
    else { type = down ? kCGEventOtherMouseDown : kCGEventOtherMouseUp; cgButton = (CGMouseButton)kCGMouseButtonCenter; }

    if (down) {
        double now = now_seconds();
        double distance = std::hypot(point.x - g_injected.last_click_x, point.y - g_injected.last_click_y);
        if (g_injected.last_click_button == (int)button && now - g_injected.last_click_time < 0.5 && distance < 4.0) {
            g_injected.click_count += 1;
        } else {
            g_injected.click_count = 1;
        }
        g_injected.last_click_button = (int)button;
        g_injected.last_click_time = now;
        g_injected.last_click_x = point.x;
        g_injected.last_click_y = point.y;
    }

    CGEventRef event = CGEventCreateMouseEvent(source, type, point, cgButton);
    if (event) {
        CGEventSetIntegerValueField(event, kCGMouseEventButtonNumber, button_number);
        CGEventSetIntegerValueField(event, kCGMouseEventClickState, g_injected.click_count > 0 ? g_injected.click_count : 1);
        CGEventPost(kCGHIDEventTap, event);
        CFRelease(event);
    }
    CFRelease(source);
    g_injected.buttons_down[(int)button] = down;
    if (down && button >= 2) {
        // Keep drag events well-formed even when center/extra buttons overlap.
        g_injected.buttons_down[(int)button] = true;
    }
}

extern "C" void glide_native_inject_scroll_ex(int32_t dx, int32_t dy, int32_t continuous, int64_t phase, int64_t momentum) {
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    CGEventSourceRef source = nullptr;
    if (!create_marked_source(&source)) return;
    CGEventRef event = CGEventCreateScrollWheelEvent2(
        source, continuous ? kCGScrollEventUnitPixel : kCGScrollEventUnitLine, 2, dy, dx, 0);
    if (event) {
        CGEventSetIntegerValueField(event, kCGScrollWheelEventIsContinuous, continuous ? 1 : 0);
        if (phase) CGEventSetIntegerValueField(event, kCGScrollWheelEventScrollPhase, phase);
        if (momentum) CGEventSetIntegerValueField(event, kCGScrollWheelEventMomentumPhase, momentum);
        CGEventPost(kCGHIDEventTap, event);
        CFRelease(event);
    }
    CFRelease(source);
}

static uint64_t modifier_mask_for_keycode(uint16_t keycode) {
    switch (keycode) {
        case 55: case 54: return kCGEventFlagMaskCommand;
        case 56: case 60: return kCGEventFlagMaskShift;
        case 58: case 61: return kCGEventFlagMaskAlternate;
        case 59: case 62: return kCGEventFlagMaskControl;
        case 57: return kCGEventFlagMaskAlphaShift;
        default: return 0;
    }
}

extern "C" void glide_native_inject_key(uint16_t keycode, uint8_t action, uint64_t flags, bool is_modifier) {
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    CGEventSourceRef source = nullptr;
    if (!create_marked_source(&source)) return;

    bool key_down;
    if (is_modifier) {
        uint64_t mask = modifier_mask_for_keycode(keycode);
        if (keycode == 57) {
            // Caps Lock toggles: infer state from whether the key was already held.
            key_down = g_injected.keys_down.find((int)keycode) == g_injected.keys_down.end();
        } else if (mask != 0) {
            key_down = (flags & mask) != 0;
        } else {
            key_down = action != 1;
        }
    } else {
        key_down = action != 1;
    }

    CGEventRef event = CGEventCreateKeyboardEvent(source, (CGKeyCode)keycode, key_down);
    if (event) {
        CGEventSetFlags(event, (CGEventFlags)flags);
        if (!is_modifier && action == 2) {
            CGEventSetIntegerValueField(event, kCGKeyboardEventAutorepeat, 1);
        }
        CGEventPost(kCGHIDEventTap, event);
        CFRelease(event);
    }
    CFRelease(source);

    if (key_down) {
        g_injected.keys_down.insert((int)keycode);
    } else {
        g_injected.keys_down.erase((int)keycode);
    }
}

// Replays a trackpad gesture on this Mac using the same private event fields the
// WindowServer uses. Posted at the session tap, like real gestures.
extern "C" void glide_native_inject_gesture(int32_t kind, int64_t a, int64_t b, double v1, double v2, double v3) {
    (void)v3;
    if (g_mode.load() != GLIDE_MODE_RECEIVING) return;
    if (g_return_latch.load()) return;
    switch (kind) {
        case GLIDE_GESTURE_ZOOM:
        case GLIDE_GESTURE_ROTATE: {
            CGEventRef event = CGEventCreate(NULL);
            if (!event) return;
            CGEventSetIntegerValueField(event, (CGEventField)55, 29);
            CGEventSetIntegerValueField(event, (CGEventField)110, kind == GLIDE_GESTURE_ZOOM ? 8 : 5);
            CGEventSetIntegerValueField(event, (CGEventField)132, a);
            CGEventSetDoubleValueField(event, (CGEventField)(kind == GLIDE_GESTURE_ZOOM ? 113 : 114), v1);
            CGEventSetIntegerValueField(event, kCGEventSourceUserData, (int64_t)GLIDE_MARKER);
            CGEventPost(kCGSessionEventTap, event);
            CFRelease(event);
            break;
        }
        case GLIDE_GESTURE_DOCK: {
            CGEventRef dock = CGEventCreate(NULL);
            CGEventRef companion = CGEventCreate(NULL);
            if (!dock || !companion) {
                if (dock) CFRelease(dock);
                if (companion) CFRelease(companion);
                return;
            }
            CGEventSetIntegerValueField(dock, (CGEventField)55, 30);
            CGEventSetIntegerValueField(dock, (CGEventField)110, 23);
            CGEventSetIntegerValueField(dock, (CGEventField)132, a);
            CGEventSetIntegerValueField(dock, (CGEventField)134, a);
            CGEventSetDoubleValueField(dock, (CGEventField)124, v1);
            float progress = (float)v1;
            uint32_t bits = 0;
            std::memcpy(&bits, &progress, sizeof(bits));
            CGEventSetIntegerValueField(dock, (CGEventField)135, (int64_t)bits);
            CGEventSetIntegerValueField(dock, (CGEventField)41, 33231);
            CGEventSetDoubleValueField(dock, (CGEventField)123, (double)b);
            CGEventSetDoubleValueField(dock, (CGEventField)165, (double)b);
            if (a == 4 || a == 8) {
                CGEventSetDoubleValueField(dock, (CGEventField)129, v2);
                CGEventSetDoubleValueField(dock, (CGEventField)130, v2);
            }
            CGEventSetIntegerValueField(companion, (CGEventField)55, 29);
            CGEventSetIntegerValueField(companion, (CGEventField)41, 33231);
            CGEventSetIntegerValueField(dock, kCGEventSourceUserData, (int64_t)GLIDE_MARKER);
            CGEventSetIntegerValueField(companion, kCGEventSourceUserData, (int64_t)GLIDE_MARKER);
            CGEventPost(kCGSessionEventTap, dock);
            CGEventPost(kCGSessionEventTap, companion);
            CFRelease(dock);
            CFRelease(companion);
            break;
        }
        case GLIDE_GESTURE_SWIPE: {
            // No public API for navigation swipes: use the equivalent shortcut.
            CGEventSourceRef source = nullptr;
            if (!create_marked_source(&source)) return;
            // deltaX > 0 means "back", deltaX < 0 means "forward".
            CGKeyCode keycode = v1 < 0 ? (CGKeyCode)30 : (CGKeyCode)33; // ] and [
            for (int down = 1; down >= 0; --down) {
                CGEventRef key = CGEventCreateKeyboardEvent(source, keycode, down != 0);
                if (!key) continue;
                CGEventSetFlags(key, kCGEventFlagMaskCommand);
                CGEventPost(kCGHIDEventTap, key);
                CFRelease(key);
            }
            CFRelease(source);
            break;
        }
        default:
            break;
    }
}

extern "C" void glide_native_arm_edges(int32_t edge_mask) {
    update_screen_metrics();
    fail_safe_to_local();
    // Bit i set means: crossing edge i (0 left, 1 right, 2 up, 3 down) leaves this Mac.
    g_peer_side.store(edge_mask);
}

extern "C" void glide_native_begin_sending(void) {
    update_screen_metrics();
    std::lock_guard<std::mutex> guard(g_park_lock);
    g_park_pending.store(false);
    g_mode.store(GLIDE_MODE_SENDING);
    g_edge_latch.store(false);
    g_edge_accum.store(0.0);
    g_move_accum_x.store(0.0);
    g_move_accum_y.store(0.0);
    g_return_latch.store(false);
    g_takeover_sent.store(false);
    g_takeover_accum.store(0.0);
    g_emergency_latch.store(false);
    // Swallowing mouse events is not enough on modern macOS: detach the cursor
    // from the hardware so it stays parked while we drive the other Mac.
    CGEventRef snapshot = CGEventCreate(nullptr);
    g_have_parked = snapshot != nullptr;
    if (snapshot) {
        g_parked = CGEventGetLocation(snapshot);
        CFRelease(snapshot);
    }
    g_detach_result = CGAssociateMouseAndMouseCursorPosition(false);
    glide_native_hide_cursor();
}

extern "C" void glide_native_cursor_status(int32_t *detach, int32_t *hide) {
    *detach = g_detach_result;
    *hide = g_hide_result;
}

// Do not synchronously call WindowServer from the HID callback. The
// cursor guard handles all motion observed since the last check at once.
static void pin_captured_motion(CGPoint location) {
    std::unique_lock<std::mutex> guard(g_park_lock, std::try_to_lock);
    if (!guard.owns_lock() || !g_have_parked || g_mode.load() != GLIDE_MODE_SENDING) return;
    if (std::fabs(location.x - g_parked.x) >= 0.5 ||
        std::fabs(location.y - g_parked.y) >= 0.5) g_park_pending.store(true);
}

// CoreGraphics association can change when Glide loses foreground status.
// Inspect the actual pointer outside the HID callback. Warping does not emit
// mouse events, so the remote computer still receives only hardware deltas.
extern "C" int32_t glide_native_hold_cursor(void) {
    std::lock_guard<std::mutex> guard(g_park_lock);
    if (g_mode.load() != GLIDE_MODE_SENDING) return 0;
    if (g_have_parked && g_park_pending.exchange(false)) {
        return CGWarpMouseCursorPosition(g_parked) == kCGErrorSuccess ? 1 : -2;
    }
    CGEventRef snapshot = CGEventCreate(nullptr);
    if (!snapshot) return -1;
    CGPoint actual = CGEventGetLocation(snapshot);
    CFRelease(snapshot);
    if (!g_have_parked) {
        g_parked = actual;
        g_have_parked = true;
        return 0;
    }
    if (std::fabs(actual.x - g_parked.x) < 0.5 &&
        std::fabs(actual.y - g_parked.y) < 0.5) return 0;
    return CGWarpMouseCursorPosition(g_parked) == kCGErrorSuccess ? 1 : -2;
}

extern "C" void glide_native_begin_receiving(int32_t sender_edge, uint16_t ratio) {
    update_screen_metrics();
    fail_safe_to_local();
    g_mode.store(GLIDE_MODE_RECEIVING);
    std::vector<GlideMonitorRect> ms = monitors_snapshot();
    // The pointer enters through the edge facing the sender and goes back out
    // through that same exposed boundary, on any of this Mac's displays.
    int entry_edge = GLIDE_EDGE_LEFT;
    switch (sender_edge) {
        case GLIDE_EDGE_RIGHT: entry_edge = GLIDE_EDGE_LEFT; break;
        case GLIDE_EDGE_LEFT: entry_edge = GLIDE_EDGE_RIGHT; break;
        case GLIDE_EDGE_UP: entry_edge = GLIDE_EDGE_DOWN; break;
        case GLIDE_EDGE_DOWN: entry_edge = GLIDE_EDGE_UP; break;
    }
    GlideDeskPoint point = point_on_edge(ms, entry_edge, (int64_t)ratio, 4.0);
    double x = point.x;
    double y = point.y;
    g_virtual_x.store(x);
    g_virtual_y.store(y);
    g_return_edge.store(entry_edge);
    g_return_latch.store(false);
    g_takeover_sent.store(false);
    g_takeover_accum.store(0.0);

    // Position the real cursor at the entry point without treating it as user activity.
    CGWarpMouseCursorPosition(CGPointMake(x, y));
    CGEventSourceRef source = nullptr;
    if (create_marked_source(&source)) {
        post_mouse_event(source, kCGEventMouseMoved, CGPointMake(x, y), kCGMouseButtonLeft, 0, 0.0, 0.0);
        CFRelease(source);
    }
}

extern "C" void glide_native_restore_local_cursor(int32_t peer_side, uint16_t ratio) {
    update_screen_metrics();
    glide_native_show_cursor();
    std::vector<GlideMonitorRect> ms = monitors_snapshot();
    GlideDeskPoint point = point_on_edge(ms, peer_side, (int64_t)ratio, 0.0);
    double x = point.x;
    double y = point.y;
    g_virtual_x.store(x);
    g_virtual_y.store(y);
    CGWarpMouseCursorPosition(CGPointMake(x, y));
    fail_safe_to_local();
    // Warp again after re-associating mouse and cursor, so the pointer really
    // lands on the edge where it re-entered this Mac.
    CGWarpMouseCursorPosition(CGPointMake(x, y));
    g_peer_side.store(0);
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

extern "C" uint32_t glide_native_permissions(void) {
    uint32_t bits = 0;
    if (AXIsProcessTrusted()) bits |= 1u;
    if (CGPreflightListenEventAccess()) bits |= 2u;
    if (CGPreflightPostEventAccess()) bits |= 4u;
    return bits;
}

extern "C" void glide_native_request_permissions(void) {
    @autoreleasepool {
        NSDictionary* options = @{ (__bridge NSString*)kAXTrustedCheckOptionPrompt : @YES };
        AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
        CGRequestListenEventAccess();
        CGRequestPostEventAccess();
    }
}

extern "C" void glide_native_request_permission(int32_t kind) {
    @autoreleasepool {
        switch (kind) {
            case 0: {
                NSDictionary* options = @{ (__bridge NSString*)kAXTrustedCheckOptionPrompt : @YES };
                AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
                break;
            }
            case 1:
                CGRequestListenEventAccess();
                break;
            case 2:
                CGRequestPostEventAccess();
                break;
            default:
                break;
        }
    }
}

extern "C" void glide_native_screen_info(int32_t* width, int32_t* height, int32_t* pixel_width, int32_t* pixel_height, double* scale) {
    update_screen_metrics();
    CGDirectDisplayID display = CGMainDisplayID();
    CGRect bounds = CGDisplayBounds(display);
    size_t pw = CGDisplayPixelsWide(display);
    size_t ph = CGDisplayPixelsHigh(display);
    if (width) *width = (int32_t)std::lround(bounds.size.width);
    if (height) *height = (int32_t)std::lround(bounds.size.height);
    if (pixel_width) *pixel_width = (int32_t)pw;
    if (pixel_height) *pixel_height = (int32_t)ph;
    if (scale) *scale = bounds.size.width > 0 ? (double)pw / bounds.size.width : 1.0;
}

static bool is_modifier_keycode(int64_t keycode) {
    return keycode == 54 || keycode == 55 || keycode == 56 || keycode == 57 ||
           keycode == 58 || keycode == 59 || keycode == 60 || keycode == 61 ||
           keycode == 62 || keycode == 63;
}

extern "C" void glide_native_set_gesture_callback(GlideGestureCallback callback) {
    g_gesture_callback.store(callback);
}

extern "C" void glide_native_set_gestures_enabled(int32_t enabled) {
    g_gestures_enabled.store(enabled != 0);
}

// Gesture CGEvent types sit outside the public CGEventType enum:
// 18 rotate, 19/20 begin/end, 29 gesture, 30 dock control, 31 swipe, 32 smart zoom.
static bool is_gesture_type(CGEventType type) {
    uint32_t t = (uint32_t)type;
    return t == 18 || t == 19 || t == 20 || t == 29 || t == 30 || t == 31 || t == 32;
}

static int64_t cgs_phase_from_nsevent(NSEventPhase phase) {
    if (phase & NSEventPhaseBegan) return 1;
    if (phase & NSEventPhaseEnded) return 4;
    if (phase & NSEventPhaseCancelled) return 8;
    return 2;
}

// While capturing, translates gestures into messages for the peer and swallows
// them locally. Returning nullptr consumes the event, `event` lets it through.
static CGEventRef capture_gesture(CGEventRef event, CGEventType type) {
    if (!g_gestures_enabled.load()) return event;
    GlideGestureCallback cb = g_gesture_callback.load();
    if (!cb) return nullptr;
    if (CGEventGetIntegerValueField(event, (CGEventField)110) == 23) {
        // Dock swipe: Mission Control, Spaces, App Exposé, Launchpad, Show Desktop.
        cb(GLIDE_GESTURE_DOCK,
           CGEventGetIntegerValueField(event, (CGEventField)132),
           CGEventGetIntegerValueField(event, (CGEventField)123),
           CGEventGetDoubleValueField(event, (CGEventField)124),
           CGEventGetDoubleValueField(event, (CGEventField)129),
           0.0);
        return nullptr;
    }
    @autoreleasepool {
        NSEvent* nsevent = [NSEvent eventWithCGEvent:event];
        if (!nsevent) return nullptr;
        int64_t phase = cgs_phase_from_nsevent(nsevent.phase);
        switch ((uint32_t)type) {
            case 30: // NSEventTypeMagnify
                cb(GLIDE_GESTURE_ZOOM, phase, 0, nsevent.magnification, 0.0, 0.0);
                break;
            case 18: // NSEventTypeRotate
                cb(GLIDE_GESTURE_ROTATE, phase, 0, nsevent.rotation, 0.0, 0.0);
                break;
            case 31: // NSEventTypeSwipe (two-finger back/forward)
                if (nsevent.deltaX != 0.0) cb(GLIDE_GESTURE_SWIPE, phase, 0, nsevent.deltaX, 0.0, 0.0);
                break;
            case 32: // NSEventTypeSmartMagnify
                cb(GLIDE_GESTURE_SMART, phase, 0, 0.0, 0.0, 0.0);
                break;
            default:
                break;
        }
    }
    return nullptr;
}

static void capture_scroll(CGEventRef event) {
    GlideGestureCallback cb = g_gesture_callback.load();
    if (!cb) return;
    int64_t continuous = CGEventGetIntegerValueField(event, kCGScrollWheelEventIsContinuous);
    int64_t phase = CGEventGetIntegerValueField(event, kCGScrollWheelEventScrollPhase);
    int64_t momentum = CGEventGetIntegerValueField(event, kCGScrollWheelEventMomentumPhase);
    // Trackpads report pixel deltas; wheel mice report line deltas.
    int64_t dy = CGEventGetIntegerValueField(event, continuous ? kCGScrollWheelEventPointDeltaAxis1 : kCGScrollWheelEventDeltaAxis1);
    int64_t dx = CGEventGetIntegerValueField(event, continuous ? kCGScrollWheelEventPointDeltaAxis2 : kCGScrollWheelEventDeltaAxis2);
    if (dx == 0 && dy == 0 && phase == 0 && momentum == 0) return;
    cb(GLIDE_GESTURE_SCROLL, phase, momentum, (double)dx, (double)dy, (double)continuous);
}

// Emit whole pixels immediately. The writer merges only queued moves.
// Waiting for another event can strand the final delta indefinitely.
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

static CGEventRef tap_callback(CGEventTapProxy proxy, CGEventType type, CGEventRef event, void* refcon) {
    (void)proxy;
    (void)refcon;
    if (type == kCGEventTapDisabledByTimeout || type == kCGEventTapDisabledByUserInput) {
        CFMachPortRef tap = g_tap.load();
        if (tap) CGEventTapEnable(tap, true);
        return event;
    }
    if (!event) return event;
    uint64_t marker = (uint64_t)CGEventGetIntegerValueField(event, kCGEventSourceUserData);
    if (marker == GLIDE_MARKER) {
        // Synthetic events posted by Glide itself must never trigger capture or takeover.
        return event;
    }
    GlideEventCallback cb = g_callback.load();
    if (!cb) return event;

    int mode = g_mode.load();
    if (mode == GLIDE_MODE_LOCAL) {
        if (type == kCGEventMouseMoved && !g_edge_latch.load()) {
            int edge_mask = g_peer_side.load();
            if (edge_mask != 0) {
                CGPoint loc = CGEventGetLocation(event);
                double dx = CGEventGetDoubleValueField(event, kCGMouseEventDeltaX);
                double dy = CGEventGetDoubleValueField(event, kCGMouseEventDeltaY);
                bool left_down = CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonLeft);
                bool right_down = CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonRight);
                bool center_down = CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonCenter);
                uint64_t flags = CGEventSourceFlagsState(kCGEventSourceStateCombinedSessionState);
                uint64_t mods = flags & (kCGEventFlagMaskCommand | kCGEventFlagMaskAlternate | kCGEventFlagMaskControl | kCGEventFlagMaskShift);
                std::vector<GlideMonitorRect> ms = monitors_snapshot();
                const GlideMonitorRect* current = nullptr;
                for (const auto& m : ms) {
                    if (m.contains(loc.x, loc.y)) {
                        current = &m;
                        break;
                    }
                }
                int pushing_side = -1;
                double travel = 0.0;
                if (current) {
                    const GlideMonitorRect& m = *current;
                    struct EdgeCheck { int edge; bool at_boundary; double travel; };
                    EdgeCheck checks[4] = {
                        {GLIDE_EDGE_RIGHT, loc.x >= m.right() - 1.0 && dx > 0.0, dx},
                        {GLIDE_EDGE_LEFT, loc.x <= m.x && dx < 0.0, -dx},
                        {GLIDE_EDGE_UP, loc.y <= m.y && dy < 0.0, -dy},
                        {GLIDE_EDGE_DOWN, loc.y >= m.bottom() - 1.0 && dy > 0.0, dy},
                    };
                    for (const auto& check : checks) {
                        if (!(edge_mask & (1 << check.edge))) continue;
                        if (!check.at_boundary || check.travel <= 0.0) continue;
                        // Only the outside of the whole desktop counts: moving
                        // from one local display to another stays local.
                        if (!monitor_edge_exposed(ms, m, check.edge)) continue;
                        pushing_side = check.edge;
                        travel = check.travel;
                        break;
                    }
                }
                if (pushing_side >= 0 && !left_down && !right_down && !center_down && mods == 0) {
                    double accum = g_edge_accum.load() + travel;
                    if (accum >= 2.0) {
                        g_edge_latch.store(true);
                        g_edge_accum.store(0.0);
                        cb(GLIDE_EV_EDGE, pushing_side, ratio_at(ms, pushing_side, loc.x, loc.y), 0, 0);
                    } else {
                        g_edge_accum.store(accum);
                    }
                } else {
                    g_edge_accum.store(0.0);
                }
            }
        } else if (type == kCGEventLeftMouseDragged || type == kCGEventRightMouseDragged || type == kCGEventOtherMouseDragged) {
            // Local drags never cross: reset any accumulated exit intent.
            g_edge_accum.store(0.0);
        }
        return event;
    }

    if (mode == GLIDE_MODE_SENDING) {
        if (is_gesture_type(type)) {
            flush_captured_move();
            return capture_gesture(event, type);
        }
        switch (type) {
            case kCGEventMouseMoved:
            case kCGEventLeftMouseDragged:
            case kCGEventRightMouseDragged:
            case kCGEventOtherMouseDragged: {
                double dx = CGEventGetDoubleValueField(event, kCGMouseEventDeltaX);
                double dy = CGEventGetDoubleValueField(event, kCGMouseEventDeltaY);
                g_move_accum_x.store(g_move_accum_x.load() + dx);
                g_move_accum_y.store(g_move_accum_y.load() + dy);
                flush_captured_move();
                pin_captured_motion(CGEventGetLocation(event));
                return nullptr;
            }
            case kCGEventLeftMouseDown:
                flush_captured_move();
                cb(GLIDE_EV_BUTTON, 0, 1, 0, 0);
                return nullptr;
            case kCGEventLeftMouseUp:
                flush_captured_move();
                cb(GLIDE_EV_BUTTON, 0, 0, 0, 0);
                return nullptr;
            case kCGEventRightMouseDown:
                flush_captured_move();
                cb(GLIDE_EV_BUTTON, 1, 1, 0, 0);
                return nullptr;
            case kCGEventRightMouseUp:
                flush_captured_move();
                cb(GLIDE_EV_BUTTON, 1, 0, 0, 0);
                return nullptr;
            case kCGEventOtherMouseDown: {
                flush_captured_move();
                int64_t number = CGEventGetIntegerValueField(event, kCGMouseEventButtonNumber);
                cb(GLIDE_EV_BUTTON, number, 1, 0, 0);
                return nullptr;
            }
            case kCGEventOtherMouseUp: {
                flush_captured_move();
                int64_t number = CGEventGetIntegerValueField(event, kCGMouseEventButtonNumber);
                cb(GLIDE_EV_BUTTON, number, 0, 0, 0);
                return nullptr;
            }
            case kCGEventScrollWheel: {
                flush_captured_move();
                capture_scroll(event);
                return nullptr;
            }
            case kCGEventKeyDown: {
                flush_captured_move();
                int64_t keycode = CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode);
                uint64_t flags = (uint64_t)CGEventGetFlags(event);
                uint64_t required = kCGEventFlagMaskControl | kCGEventFlagMaskAlternate;
                if (keycode == 53 && (flags & required) == required) {
                    if (!g_emergency_latch.exchange(true)) cb(GLIDE_EV_EMERGENCY, 0, 0, 0, 0);
                    return nullptr;
                }
                int64_t repeat = CGEventGetIntegerValueField(event, kCGKeyboardEventAutorepeat);
                cb(GLIDE_EV_KEY, keycode, repeat ? 2 : 0, (int64_t)flags, 0);
                return nullptr;
            }
            case kCGEventKeyUp: {
                flush_captured_move();
                int64_t keycode = CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode);
                uint64_t flags = (uint64_t)CGEventGetFlags(event);
                uint64_t required = kCGEventFlagMaskControl | kCGEventFlagMaskAlternate;
                if (keycode == 53 && (flags & required) == required) return nullptr;
                cb(GLIDE_EV_KEY, keycode, 1, (int64_t)flags, 0);
                return nullptr;
            }
            case kCGEventFlagsChanged: {
                flush_captured_move();
                int64_t keycode = CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode);
                uint64_t flags = (uint64_t)CGEventGetFlags(event);
                cb(GLIDE_EV_KEY, keycode, 0, (int64_t)flags, is_modifier_keycode(keycode) ? 1 : 0);
                return nullptr;
            }
            default:
                return nullptr;
        }
    }

    if (mode == GLIDE_MODE_RECEIVING) {
        // Gestures keep working locally and never steal control back.
        if (is_gesture_type(type)) return event;
        // Any physical input on the receiving computer takes control back immediately.
        if (g_return_latch.load()) return event;
        bool takeover = false;
        switch (type) {
            case kCGEventMouseMoved:
            case kCGEventLeftMouseDragged:
            case kCGEventRightMouseDragged:
            case kCGEventOtherMouseDragged: {
                double dx = CGEventGetDoubleValueField(event, kCGMouseEventDeltaX);
                double dy = CGEventGetDoubleValueField(event, kCGMouseEventDeltaY);
                double accum = g_takeover_accum.load() + std::fabs(dx) + std::fabs(dy);
                if (accum >= 8.0) takeover = true;
                else g_takeover_accum.store(accum);
                break;
            }
            case kCGEventLeftMouseDown:
            case kCGEventRightMouseDown:
            case kCGEventOtherMouseDown:
            case kCGEventScrollWheel:
            case kCGEventKeyDown:
            case kCGEventFlagsChanged:
                takeover = true;
                break;
            default:
                break;
        }
        if (takeover && !g_takeover_sent.exchange(true)) {
            cb(GLIDE_EV_TAKEOVER, type, 0, 0, 0);
        }
        return event;
    }
    return event;
}

static void tap_thread_main() {
    g_thread_running.store(true);
    while (!g_stop_requested.load()) {
        CGEventMask mask =
            CGEventMaskBit(kCGEventMouseMoved) |
            CGEventMaskBit(kCGEventLeftMouseDown) | CGEventMaskBit(kCGEventLeftMouseUp) | CGEventMaskBit(kCGEventLeftMouseDragged) |
            CGEventMaskBit(kCGEventRightMouseDown) | CGEventMaskBit(kCGEventRightMouseUp) | CGEventMaskBit(kCGEventRightMouseDragged) |
            CGEventMaskBit(kCGEventOtherMouseDown) | CGEventMaskBit(kCGEventOtherMouseUp) | CGEventMaskBit(kCGEventOtherMouseDragged) |
            CGEventMaskBit(kCGEventScrollWheel) |
            CGEventMaskBit(kCGEventKeyDown) | CGEventMaskBit(kCGEventKeyUp) | CGEventMaskBit(kCGEventFlagsChanged);
        for (uint32_t raw : {18u, 19u, 20u, 29u, 30u, 31u, 32u}) {
            mask |= (CGEventMask(1) << raw); // trackpad gestures
        }

        CFMachPortRef tap = CGEventTapCreate(kCGHIDEventTap, kCGHeadInsertEventTap, kCGEventTapOptionDefault, mask, tap_callback, nullptr);
        if (!tap) {
            g_tap_ready.store(false);
            for (int i = 0; i < 10 && !g_stop_requested.load(); ++i) usleep(100000);
            continue;
        }
        CFRunLoopSourceRef source = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, tap, 0);
        if (!source) {
            CFRelease(tap);
            g_tap_ready.store(false);
            usleep(500000);
            continue;
        }
        g_tap.store(tap);
        CFRunLoopRef run_loop = CFRunLoopGetCurrent();
        g_run_loop.store(run_loop);
        CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
        CGEventTapEnable(tap, true);
        g_tap_ready.store(true);
        CFRunLoopRun();
        g_run_loop.store(nullptr);
        g_tap_ready.store(false);
        g_tap.store(nullptr);
        CFMachPortInvalidate(tap);
        CFRunLoopRemoveSource(run_loop, source, kCFRunLoopCommonModes);
        CFRelease(source);
        CFRelease(tap);
        if (!g_stop_requested.load()) usleep(500000);
    }
    g_thread_running.store(false);
}

static void stop_tap_thread();

extern "C" int32_t glide_native_install_tap(GlideEventCallback callback) {
    g_callback.store(callback);
    if (g_thread_running.load()) return 0;
    if (g_stop_requested.load()) {
        // previous thread is stopping; wait for it briefly
        stop_tap_thread();
    }
    g_stop_requested.store(false);
    g_tap_thread = std::thread(tap_thread_main);
    return 0;
}

extern "C" int32_t glide_native_tap_ready(void) {
    return g_tap_ready.load() ? 1 : 0;
}

static void stop_tap_thread() {
    g_stop_requested.store(true);
    CFRunLoopRef run_loop = g_run_loop.load();
    if (run_loop) CFRunLoopStop(run_loop);
    if (g_tap_thread.joinable()) g_tap_thread.join();
}

extern "C" void glide_native_shutdown(void) {
    stop_tap_thread();
    fail_safe_to_local();
}

// ---------------------------------------------------------------------------
// Clipboard (main thread not required for NSPasteboard reads/writes)
// ---------------------------------------------------------------------------

extern "C" int64_t glide_clipboard_change_count(void) {
    @autoreleasepool {
        return (int64_t)[[NSPasteboard generalPasteboard] changeCount];
    }
}

extern "C" char* glide_clipboard_read_utf8(void) {
    @autoreleasepool {
        NSPasteboard* pasteboard = [NSPasteboard generalPasteboard];
        NSString* text = [pasteboard stringForType:NSPasteboardTypeString];
        if (text == nil) return nullptr;
        const char* utf8 = text.UTF8String;
        if (utf8 == nullptr) return nullptr;
        if (strlen(utf8) > 256 * 1024) return nullptr;
        return strdup(utf8);
    }
}

extern "C" void glide_clipboard_free(char* text) {
    free(text);
}

extern "C" int32_t glide_clipboard_write_utf8(const char* utf8) {
    if (utf8 == nullptr) return 0;
    @autoreleasepool {
        NSString* text = [NSString stringWithUTF8String:utf8];
        if (text == nil) return 0;
        NSPasteboard* pasteboard = [NSPasteboard generalPasteboard];
        [pasteboard clearContents];
        BOOL ok = [pasteboard setString:text forType:NSPasteboardTypeString];
        return ok ? 1 : 0;
    }
}
