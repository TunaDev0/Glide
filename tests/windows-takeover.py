"""Simulate the native receiving branch on hosts without Win32 headers."""
from pathlib import Path
import tempfile, subprocess

src = (Path(__file__).resolve().parents[1] / 'crates/glide-win/native/native.cpp').read_text()
hook = src.split('} else if (mode == GLIDE_MODE_RECEIVING) {',1)[1].split('\n            }\n        }\n    }\n    return CallNextHookEx',1)[0]
warp = src[src.index('static bool set_self_cursor'):].split('\n}',1)[0]+'\n}'
pressure = src[src.index('    const double now = now_seconds();',src.index('void glide_native_inject_move')):].split('    if (g_return_pressure >=',1)[0]
test = r"""
#include <atomic>
#include <cassert>
#include <cmath>
#include <cstdint>
using BOOL=int;
constexpr int FALSE=0,GLIDE_MODE_RECEIVING=2,GLIDE_EV_TAKEOVER=8,LLMHF_INJECTED=1;
enum {WM_MOUSEMOVE,WM_LBUTTONDOWN,WM_RBUTTONDOWN,WM_MBUTTONDOWN,WM_XBUTTONDOWN,WM_MOUSEWHEEL,WM_MOUSEHWHEEL};
enum {GLIDE_EDGE_LEFT,GLIDE_EDGE_RIGHT,GLIDE_EDGE_UP,GLIDE_EDGE_DOWN};
struct Info {int flags;struct {long x,y;} pt;};
std::atomic<int> g_mode{2};
std::atomic<bool> g_return_latch{false},g_takeover_sent{false},g_self_move{false};
std::atomic<double> g_last_x{0},g_last_y{0},g_takeover_accum{0};
using GlideEventCallback=void(*)(int,int64_t,int64_t,int64_t,int64_t);
int takeovers=0;
std::atomic<GlideEventCallback> g_callback{[](int,int64_t,int64_t,int64_t,int64_t){takeovers++;}};
BOOL SetCursorPos(int,int){return true;}
double g_return_pressure=0,g_last_push=0,clock_now=1;
double now_seconds(){return clock_now;}
""" + warp + """
void receive(int wParam,Info* info){
""" + hook + """
}
bool pushed(int dy,bool pushing=true){
    int dx=0,return_edge=GLIDE_EDGE_DOWN;
""" + pressure + """
    return g_return_pressure>=8;
}
int main(){
    Info input{LLMHF_INJECTED,{650,450}};
    for(int msg:{WM_LBUTTONDOWN,WM_RBUTTONDOWN,WM_MOUSEWHEEL,WM_MOUSEHWHEEL,WM_MOUSEMOVE})
        receive(msg,&input);
    assert(takeovers==0);
    set_self_cursor(650,450);
    input.flags=0;
    receive(WM_MOUSEMOVE,&input);
    assert(takeovers==0);
    input.pt.x+=15;receive(WM_MOUSEMOVE,&input);
    assert(takeovers==1);
    g_takeover_sent=false;receive(WM_LBUTTONDOWN,&input);
    assert(takeovers==2);
    g_takeover_sent=false;receive(WM_MOUSEWHEEL,&input);
    assert(takeovers==3);
    assert(!pushed(20));
    clock_now+=0.3;
    assert(!pushed(4));
    assert(!pushed(-1,false));
    assert(!pushed(5));
    assert(pushed(4));
}
"""
with tempfile.TemporaryDirectory() as d:
    binary=Path(d)/'check'
    subprocess.run(['c++','-std=c++17','-include','initializer_list','-x','c++','-','-o',binary],input=test,text=True,check=True)
    subprocess.run([binary],check=True)
    print('PASS: injected clicks, wheel, motion, delayed cursor events, physical takeover and edge threshold')
