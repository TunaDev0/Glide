// Key translation between macOS CGKeyCodes (the wire format) and Windows
// virtual-key codes. Header-only so the tables can be tested off Windows.
#pragma once
#include <cstdint>

#ifdef _WIN32
#include <windows.h>
#else
// Minimal VK constants so the mapping test compiles on macOS/Linux.
enum : uint32_t {
    VK_BACK = 0x08, VK_TAB = 0x09, VK_RETURN = 0x0D,
    VK_SHIFT = 0x10, VK_CONTROL = 0x11, VK_MENU = 0x12, VK_CAPITAL = 0x14,
    VK_ESCAPE = 0x1B, VK_SPACE = 0x20,
    VK_PRIOR = 0x21, VK_NEXT = 0x22, VK_END = 0x23, VK_HOME = 0x24,
    VK_LEFT = 0x25, VK_UP = 0x26, VK_RIGHT = 0x27, VK_DOWN = 0x28,
    VK_INSERT = 0x2D, VK_DELETE = 0x2E,
    VK_LWIN = 0x5B, VK_RWIN = 0x5C,
    VK_NUMPAD0 = 0x60, VK_NUMPAD1 = 0x61, VK_NUMPAD2 = 0x62, VK_NUMPAD3 = 0x63,
    VK_NUMPAD4 = 0x64, VK_NUMPAD5 = 0x65, VK_NUMPAD6 = 0x66, VK_NUMPAD7 = 0x67,
    VK_NUMPAD8 = 0x68, VK_NUMPAD9 = 0x69,
    VK_MULTIPLY = 0x6A, VK_ADD = 0x6B, VK_SUBTRACT = 0x6D, VK_DECIMAL = 0x6E, VK_DIVIDE = 0x6F,
    VK_F1 = 0x70, VK_F2 = 0x71, VK_F3 = 0x72, VK_F4 = 0x73, VK_F5 = 0x74, VK_F6 = 0x75,
    VK_F7 = 0x76, VK_F8 = 0x77, VK_F9 = 0x78, VK_F10 = 0x79, VK_F11 = 0x7A, VK_F12 = 0x7B,
    VK_LSHIFT = 0xA0, VK_RSHIFT = 0xA1, VK_LCONTROL = 0xA2, VK_RCONTROL = 0xA3,
    VK_LMENU = 0xA4, VK_RMENU = 0xA5,
    VK_OEM_1 = 0xBA, VK_OEM_PLUS = 0xBB, VK_OEM_COMMA = 0xBC, VK_OEM_MINUS = 0xBD,
    VK_OEM_PERIOD = 0xBE, VK_OEM_2 = 0xBF, VK_OEM_3 = 0xC0,
    VK_OEM_4 = 0xDB, VK_OEM_5 = 0xDC, VK_OEM_6 = 0xDD, VK_OEM_7 = 0xDE,
};
#endif

static const uint64_t MAC_FLAG_COMMAND = 0x00100000;
static const uint64_t MAC_FLAG_SHIFT = 0x00020000;
static const uint64_t MAC_FLAG_CONTROL = 0x00040000;
static const uint64_t MAC_FLAG_ALT = 0x00080000;

struct MacKey {
    uint16_t code;
    bool is_modifier;
};

static MacKey mac_from_vk(uint32_t vk) {
    switch (vk) {
        case 'A': return {0, false}; case 'B': return {11, false}; case 'C': return {8, false};
        case 'D': return {2, false}; case 'E': return {14, false}; case 'F': return {3, false};
        case 'G': return {5, false}; case 'H': return {4, false}; case 'I': return {34, false};
        case 'J': return {38, false}; case 'K': return {40, false}; case 'L': return {37, false};
        case 'M': return {46, false}; case 'N': return {45, false}; case 'O': return {31, false};
        case 'P': return {35, false}; case 'Q': return {12, false}; case 'R': return {15, false};
        case 'S': return {1, false}; case 'T': return {17, false}; case 'U': return {32, false};
        case 'V': return {9, false}; case 'W': return {13, false}; case 'X': return {7, false};
        case 'Y': return {16, false}; case 'Z': return {6, false};
        case '1': return {18, false}; case '2': return {19, false}; case '3': return {20, false};
        case '4': return {21, false}; case '5': return {23, false}; case '6': return {22, false};
        case '7': return {26, false}; case '8': return {28, false}; case '9': return {25, false};
        case '0': return {29, false};
        case VK_OEM_MINUS: return {27, false};
        case VK_OEM_PLUS: return {24, false};
        case VK_OEM_4: return {33, false};
        case VK_OEM_6: return {30, false};
        case VK_OEM_5: return {42, false};
        case VK_OEM_1: return {41, false};
        case VK_OEM_7: return {39, false};
        case VK_OEM_COMMA: return {43, false};
        case VK_OEM_PERIOD: return {47, false};
        case VK_OEM_2: return {44, false};
        case VK_OEM_3: return {50, false};
        case VK_RETURN: return {36, false};
        case VK_TAB: return {48, false};
        case VK_SPACE: return {49, false};
        case VK_BACK: return {51, false};
        case VK_ESCAPE: return {53, false};
        case VK_LEFT: return {123, false};
        case VK_RIGHT: return {124, false};
        case VK_DOWN: return {125, false};
        case VK_UP: return {126, false};
        case VK_HOME: return {115, false};
        case VK_END: return {119, false};
        case VK_PRIOR: return {116, false};
        case VK_NEXT: return {121, false};
        case VK_DELETE: return {117, false};
        case VK_INSERT: return {114, false};
        case VK_F1: return {122, false}; case VK_F2: return {120, false};
        case VK_F3: return {99, false}; case VK_F4: return {118, false};
        case VK_F5: return {96, false}; case VK_F6: return {97, false};
        case VK_F7: return {98, false}; case VK_F8: return {100, false};
        case VK_F9: return {101, false}; case VK_F10: return {109, false};
        case VK_F11: return {103, false}; case VK_F12: return {111, false};
        case VK_LCONTROL: return {59, true};
        case VK_LWIN: return {55, true};
        case VK_RCONTROL: return {62, true};
        case VK_RWIN: return {54, true};
        case VK_CONTROL: return {55, true};
        case VK_LSHIFT: return {56, true};
        case VK_RSHIFT: return {60, true};
        case VK_SHIFT: return {56, true};
        case VK_LMENU: return {58, true};
        case VK_RMENU: return {61, true};
        case VK_MENU: return {58, true};
        case VK_CAPITAL: return {57, true};
        case VK_NUMPAD0: return {82, false}; case VK_NUMPAD1: return {83, false};
        case VK_NUMPAD2: return {84, false}; case VK_NUMPAD3: return {85, false};
        case VK_NUMPAD4: return {86, false}; case VK_NUMPAD5: return {87, false};
        case VK_NUMPAD6: return {88, false}; case VK_NUMPAD7: return {89, false};
        case VK_NUMPAD8: return {91, false}; case VK_NUMPAD9: return {92, false};
        case VK_DECIMAL: return {65, false};
        case VK_MULTIPLY: return {67, false};
        case VK_ADD: return {69, false};
        case VK_SUBTRACT: return {78, false};
        case VK_DIVIDE: return {75, false};
        default: return {0xFFFF, false};
    }
}

static uint32_t vk_from_mac(uint16_t code) {
    switch (code) {
        case 0: return 'A'; case 1: return 'S'; case 2: return 'D'; case 3: return 'F';
        case 4: return 'H'; case 5: return 'G'; case 6: return 'Z'; case 7: return 'X';
        case 8: return 'C'; case 9: return 'V'; case 11: return 'B'; case 12: return 'Q';
        case 13: return 'W'; case 14: return 'E'; case 15: return 'R'; case 16: return 'Y';
        case 17: return 'T'; case 18: return '1'; case 19: return '2'; case 20: return '3';
        case 21: return '4'; case 22: return '6'; case 23: return '5';
        case 24: return VK_OEM_PLUS; case 25: return '9'; case 26: return '7';
        case 27: return VK_OEM_MINUS; case 28: return '8'; case 29: return '0';
        case 30: return VK_OEM_6; case 31: return 'O'; case 32: return 'U';
        case 33: return VK_OEM_4; case 34: return 'I'; case 35: return 'P';
        case 36: return VK_RETURN; case 37: return 'L'; case 38: return 'J';
        case 39: return VK_OEM_7; case 40: return 'K'; case 41: return VK_OEM_1;
        case 42: return VK_OEM_5; case 43: return VK_OEM_COMMA; case 44: return VK_OEM_2;
        case 45: return 'N'; case 46: return 'M'; case 47: return VK_OEM_PERIOD;
        case 48: return VK_TAB; case 49: return VK_SPACE; case 50: return VK_OEM_3;
        case 51: return VK_BACK; case 53: return VK_ESCAPE;
        case 55: return VK_LWIN; case 54: return VK_RWIN;
        case 56: return VK_LSHIFT; case 60: return VK_RSHIFT;
        case 58: return VK_LMENU; case 61: return VK_RMENU;
        case 59: return VK_LCONTROL; case 62: return VK_RCONTROL;
        case 57: return VK_CAPITAL;
        case 115: return VK_HOME; case 119: return VK_END;
        case 116: return VK_PRIOR; case 121: return VK_NEXT;
        case 117: return VK_DELETE; case 114: return VK_INSERT;
        case 123: return VK_LEFT; case 124: return VK_RIGHT;
        case 125: return VK_DOWN; case 126: return VK_UP;
        case 122: return VK_F1; case 120: return VK_F2; case 99: return VK_F3;
        case 118: return VK_F4; case 96: return VK_F5; case 97: return VK_F6;
        case 98: return VK_F7; case 100: return VK_F8; case 101: return VK_F9;
        case 109: return VK_F10; case 103: return VK_F11; case 111: return VK_F12;
        case 65: return VK_DECIMAL; case 67: return VK_MULTIPLY; case 69: return VK_ADD;
        case 75: return VK_DIVIDE; case 76: return VK_RETURN; case 78: return VK_SUBTRACT;
        case 82: return VK_NUMPAD0; case 83: return VK_NUMPAD1; case 84: return VK_NUMPAD2;
        case 85: return VK_NUMPAD3; case 86: return VK_NUMPAD4; case 87: return VK_NUMPAD5;
        case 88: return VK_NUMPAD6; case 89: return VK_NUMPAD7; case 91: return VK_NUMPAD8;
        case 92: return VK_NUMPAD9;
        default: break;
    }
    return 0;
}

static uint64_t mac_modifier_mask(uint16_t keycode) {
    switch (keycode) {
        case 55: case 54: return MAC_FLAG_COMMAND;
        case 56: case 60: return MAC_FLAG_SHIFT;
        case 58: case 61: return MAC_FLAG_ALT;
        case 59: case 62: return MAC_FLAG_CONTROL;
        default: return 0;
    }
}

static bool mac_key_down(uint16_t keycode, uint8_t action, uint64_t flags, bool is_modifier, bool already_down) {
    if (!is_modifier) return action != 1;
    if (keycode == 57) {
        // Caps Lock is a toggle, not a hold. `already_down` is the receiver's
        // current injected Caps Lock state (on macOS and Windows alike).
        return !already_down;
    }
    const uint64_t mask = mac_modifier_mask(keycode);
    if (mask != 0) return (flags & mask) != 0;
    return action != 1;
}

static bool is_extended_vk(uint32_t vk) {
    switch (vk) {
        case VK_LEFT: case VK_RIGHT: case VK_UP: case VK_DOWN:
        case VK_HOME: case VK_END: case VK_PRIOR: case VK_NEXT:
        case VK_DELETE: case VK_INSERT: case VK_RCONTROL: case VK_RMENU:
        case VK_LWIN: case VK_RWIN: case VK_DIVIDE:
            return true;
        default:
            return false;
    }
}
