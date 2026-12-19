// Compile with clang++ -std=c++17 -fobjc-arc -framework AppKit -framework ApplicationServices.
// Exercise the native capture path without moving the test machine's pointer.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#include <cassert>
#include <cstdio>

static CGPoint pointer = {101, 202};
static bool attached = true, hidden = false, rejectWarp = false;
static int warps = 0;
static CGError testWarp(CGPoint next) {
    if (rejectWarp) return kCGErrorFailure;
    pointer = next;
    ++warps;
    return kCGErrorSuccess;
}
#define CGGetActiveDisplayList(cap,ids,count) (*(count)=0)
#define CGDisplayPixelsWide(id) 1440
#define CGDisplayPixelsHigh(id) 900
#define CGMainDisplayID() 1
#define CGDisplayBounds(id) CGRectMake(0,0,1440,900)
#define CGEventCreate(source) ((CGEventRef)CFRetain(CFSTR("snapshot")))
#define CGEventGetLocation(event) pointer
#define CGEventGetIntegerValueField(event, field) 0
#define CGEventGetDoubleValueField(event, field) ((field)==kCGMouseEventDeltaX ? 17.0 : -9.0)
#define CGEventSourceCreate(state) nullptr
#define CGWarpMouseCursorPosition(pos) testWarp(pos)
#define CGAssociateMouseAndMouseCursorPosition(value) (attached=(value), attached ? kCGErrorSuccess : kCGErrorFailure)
#define CGDisplayHideCursor(display) (hidden=true,kCGErrorSuccess)
#define CGDisplayShowCursor(display) (hidden=false,kCGErrorSuccess)
#include "../crates/glide-mac/native/native.mm"

int main() {
    static int moves = 0;
    g_callback.store([](int32_t kind,int64_t dx,int64_t dy,int64_t,int64_t) {
        assert(kind==GLIDE_EV_MOVE && dx==17 && dy==-9);
        moves++;
    });
    glide_native_begin_sending();
    assert(hidden && glide_native_hold_cursor()==0);
    int32_t detach, hide;
    glide_native_cursor_status(&detach,&hide);
    assert(detach==kCGErrorFailure && hide==kCGErrorSuccess);
    pointer = CGPointMake(118,193);
    auto event = (CGEventRef)CFSTR("hardware");
    assert(tap_callback(nullptr,kCGEventMouseMoved,event,nullptr)==nullptr);
    assert(pointer.x==101 && pointer.y==202 && warps==1);
    assert(moves==1 && glide_native_hold_cursor()==1);
    assert(pointer.x==101 && pointer.y==202 && warps==1);
    assert(glide_native_hold_cursor()==0 && warps==1);
    rejectWarp=true;
    pointer.x=119;
    assert(glide_native_hold_cursor()==-2);
    rejectWarp=false;
    glide_native_restore_local_cursor(GLIDE_EDGE_LEFT,32000);
    assert(!hidden && attached && pointer.x==0);
    pointer.x=44;
    assert(glide_native_hold_cursor()==0 && pointer.x==44);
    std::puts("PASS: capture, drift, warp failure, return, local movement");
}
