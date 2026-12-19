"""Compile the native monitor calculations without GUI or system input calls."""
from pathlib import Path
import tempfile, subprocess

preamble = """
#include <cmath>
#include <vector>
#include <mutex>
#include <cstdint>
#include <cassert>
enum {GLIDE_EDGE_LEFT, GLIDE_EDGE_RIGHT, GLIDE_EDGE_UP, GLIDE_EDGE_DOWN};
"""
test = """
int main() {
    std::vector<GlideMonitorRect> from{{1,-1601,-901,1601,901}};
    std::vector<GlideMonitorRect> to{{2,0,0,2561,1441}};
    for (int edge=0; edge<4; ++edge) {
        const bool horizontal = edge >= 2;
        for (double f : {0., .25, .5, .75, 1.}) {
            auto ratio = ratio_at(from,edge,-1601+1600*f,-901+900*f);
            auto entry = point_on_edge(to,edge^1,ratio,4);
            assert((horizontal ? entry.x : entry.y)==(horizontal ? 2560 : 1440)*f);
            auto back = ratio_at(to,edge^1,entry.x,entry.y);
            auto restored = point_on_edge(from,edge,back,0);
            assert((horizontal ? restored.x : restored.y)==(horizontal ? -1601+1600*f : -901+900*f));
        }
    }
}
"""
for path in ('glide-mac/native/native.mm','glide-win/native/native.cpp'):
    src = (Path(__file__).resolve().parents[1]/'crates'/path).read_text()
    geom = src[src.index('struct GlideMonitorRect {'):src.index('static bool pushing_out(')]
    with tempfile.TemporaryDirectory() as d:
        binary=Path(d)/'check'
        subprocess.run(['c++','-std=c++17','-x','c++','-','-o',binary],input=preamble+geom+test,text=True,check=True)
        subprocess.run([binary],check=True)
        print(path, 'PASS: four edges, five fractions, both directions, different resolutions')
