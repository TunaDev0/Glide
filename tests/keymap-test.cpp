// Native test for the shared macOS <-> Windows key tables.
// Runs on any platform: clang++ -std=c++17 -Wall -Wextra tests/keymap-test.cpp
#include <cstdint>
#include <cstdio>

#include "../crates/glide-win/native/keymap.h"

static int g_failures = 0;

static void expect_vk(uint16_t code, uint32_t vk, const char* what) {
    const uint32_t got = vk_from_mac(code);
    if (got != vk) {
        std::printf("FAIL %s: mac keycode %u -> VK 0x%02X, want 0x%02X\n", what, code, got, vk);
        ++g_failures;
    }
}

static void expect_mac(uint32_t vk, uint16_t code, const char* what) {
    const MacKey got = mac_from_vk(vk);
    if (got.code != code) {
        std::printf("FAIL %s: VK 0x%02X -> mac keycode %u, want %u\n", what, vk, got.code, code);
        ++g_failures;
    }
}

int main() {
    // Physical anchors: macOS keycode and the Windows virtual key of the same key.
    const struct {
        uint16_t code;
        uint32_t vk;
        const char* name;
    } anchors[] = {
        {0, 'A', "A"}, {11, 'B', "B"}, {8, 'C', "C"}, {2, 'D', "D"}, {14, 'E', "E"},
        {3, 'F', "F"}, {5, 'G', "G"}, {4, 'H', "H"}, {34, 'I', "I"}, {38, 'J', "J"},
        {40, 'K', "K"}, {37, 'L', "L"}, {46, 'M', "M"}, {45, 'N', "N"}, {31, 'O', "O"},
        {35, 'P', "P"}, {12, 'Q', "Q"}, {15, 'R', "R"}, {1, 'S', "S"}, {17, 'T', "T"},
        {32, 'U', "U"}, {9, 'V', "V"}, {13, 'W', "W"}, {7, 'X', "X"}, {16, 'Y', "Y"},
        {6, 'Z', "Z"},
        {18, '1', "1"}, {19, '2', "2"}, {20, '3', "3"}, {21, '4', "4"}, {23, '5', "5"},
        {22, '6', "6"}, {26, '7', "7"}, {28, '8', "8"}, {25, '9', "9"}, {29, '0', "0"},
        {24, VK_OEM_PLUS, "="}, {27, VK_OEM_MINUS, "-"}, {30, VK_OEM_6, "]"}, {33, VK_OEM_4, "["},
        {50, VK_OEM_3, "`"}, {41, VK_OEM_1, ";"}, {39, VK_OEM_7, "'"}, {43, VK_OEM_COMMA, ","},
        {47, VK_OEM_PERIOD, "."}, {44, VK_OEM_2, "/"}, {42, VK_OEM_5, "\\"},
        {36, VK_RETURN, "return"}, {48, VK_TAB, "tab"}, {49, VK_SPACE, "space"},
        {51, VK_BACK, "backspace"}, {53, VK_ESCAPE, "escape"},
        {123, VK_LEFT, "left"}, {126, VK_UP, "up"}, {124, VK_RIGHT, "right"}, {125, VK_DOWN, "down"},
        {115, VK_HOME, "home"}, {119, VK_END, "end"}, {116, VK_PRIOR, "page up"}, {121, VK_NEXT, "page down"},
        {117, VK_DELETE, "delete"}, {114, VK_INSERT, "insert"},
        {122, VK_F1, "F1"}, {120, VK_F2, "F2"}, {99, VK_F3, "F3"}, {118, VK_F4, "F4"},
        {96, VK_F5, "F5"}, {97, VK_F6, "F6"}, {98, VK_F7, "F7"}, {100, VK_F8, "F8"},
        {101, VK_F9, "F9"}, {109, VK_F10, "F10"}, {103, VK_F11, "F11"}, {111, VK_F12, "F12"},
        {82, VK_NUMPAD0, "numpad 0"}, {83, VK_NUMPAD1, "numpad 1"}, {84, VK_NUMPAD2, "numpad 2"},
        {85, VK_NUMPAD3, "numpad 3"}, {86, VK_NUMPAD4, "numpad 4"}, {87, VK_NUMPAD5, "numpad 5"},
        {88, VK_NUMPAD6, "numpad 6"}, {89, VK_NUMPAD7, "numpad 7"}, {91, VK_NUMPAD8, "numpad 8"},
        {92, VK_NUMPAD9, "numpad 9"}, {65, VK_DECIMAL, "numpad ."}, {67, VK_MULTIPLY, "numpad *"},
        {69, VK_ADD, "numpad +"}, {78, VK_SUBTRACT, "numpad -"}, {75, VK_DIVIDE, "numpad /"},
    };
    for (const auto& anchor : anchors) {
        expect_vk(anchor.code, anchor.vk, anchor.name);
        expect_mac(anchor.vk, anchor.code, anchor.name);
    }

    // Every letter must survive a full round trip, in both directions, exactly once.
    for (uint32_t vk = 'A'; vk <= 'Z'; ++vk) {
        const MacKey mac = mac_from_vk(vk);
        const uint32_t back = vk_from_mac(mac.code);
        if (back != vk) {
            std::printf("FAIL round trip: VK %c -> mac %u -> VK 0x%02X\n", (char)vk, mac.code, back);
            ++g_failures;
        }
    }
    for (uint16_t code = 0; code <= 50; ++code) {
        const uint32_t vk = vk_from_mac(code);
        if (vk == 0) continue;
        const uint32_t back = mac_from_vk(vk).code;
        if (back != code) {
            std::printf("FAIL reverse round trip: mac %u -> VK 0x%02X -> mac %u\n", code, vk, back);
            ++g_failures;
        }
    }

    if (!is_extended_vk(VK_RIGHT) || is_extended_vk('A')) {
        std::printf("FAIL extended-key classification\n");
        ++g_failures;
    }

    if (g_failures == 0) {
        std::printf("keymap: all %zu anchors and round trips pass\n", sizeof(anchors) / sizeof(anchors[0]));
        return 0;
    }
    std::printf("keymap: %d failure(s)\n", g_failures);
    return 1;
}
