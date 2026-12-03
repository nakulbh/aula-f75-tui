// @generated from AULA F75 driver v2.0 Dev/kb/1/KB.ini and Text/en/text.xml.
// Regenerate rather than hand-edit. See docs/PROTOCOL.md.

use crate::protocol::EffectSpec;

/// A physical key: label, bounding box in the vendor's 640x270 canvas, and LED index.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)] // y2 kept for completeness of the vendor rectangle
pub struct KeyDef { pub label: &'static str, pub x1: u16, pub y1: u16, pub x2: u16, pub y2: u16, pub led: u8 }

pub const KEYS: [KeyDef; 80] = [
    KeyDef { label: "Esc", x1: 30, y1: 30, x2: 55, y2: 57, led: 0 },
    KeyDef { label: "F1", x1: 107, y1: 30, x2: 132, y2: 57, led: 12 },
    KeyDef { label: "F2", x1: 144, y1: 30, x2: 169, y2: 57, led: 18 },
    KeyDef { label: "F3", x1: 183, y1: 30, x2: 208, y2: 57, led: 24 },
    KeyDef { label: "F4", x1: 222, y1: 30, x2: 247, y2: 57, led: 30 },
    KeyDef { label: "F5", x1: 269, y1: 30, x2: 294, y2: 57, led: 36 },
    KeyDef { label: "F6", x1: 305, y1: 30, x2: 330, y2: 57, led: 42 },
    KeyDef { label: "F7", x1: 343, y1: 30, x2: 368, y2: 57, led: 48 },
    KeyDef { label: "F8", x1: 388, y1: 30, x2: 413, y2: 57, led: 54 },
    KeyDef { label: "F9", x1: 439, y1: 30, x2: 464, y2: 57, led: 60 },
    KeyDef { label: "F10", x1: 477, y1: 30, x2: 502, y2: 57, led: 66 },
    KeyDef { label: "F11", x1: 516, y1: 30, x2: 541, y2: 57, led: 72 },
    KeyDef { label: "F12", x1: 555, y1: 30, x2: 580, y2: 57, led: 78 },
    KeyDef { label: "End", x1: 605, y1: 195, x2: 630, y2: 222, led: 88 },
    KeyDef { label: "`", x1: 31, y1: 81, x2: 56, y2: 108, led: 1 },
    KeyDef { label: "1", x1: 70, y1: 81, x2: 95, y2: 108, led: 7 },
    KeyDef { label: "2", x1: 108, y1: 81, x2: 133, y2: 108, led: 13 },
    KeyDef { label: "3", x1: 147, y1: 81, x2: 172, y2: 108, led: 19 },
    KeyDef { label: "4", x1: 184, y1: 81, x2: 209, y2: 108, led: 25 },
    KeyDef { label: "5", x1: 223, y1: 81, x2: 248, y2: 108, led: 31 },
    KeyDef { label: "6", x1: 262, y1: 81, x2: 287, y2: 108, led: 37 },
    KeyDef { label: "7", x1: 300, y1: 80, x2: 325, y2: 107, led: 43 },
    KeyDef { label: "8", x1: 338, y1: 81, x2: 363, y2: 108, led: 49 },
    KeyDef { label: "9", x1: 377, y1: 81, x2: 402, y2: 108, led: 55 },
    KeyDef { label: "0", x1: 416, y1: 81, x2: 441, y2: 108, led: 61 },
    KeyDef { label: "-", x1: 453, y1: 81, x2: 478, y2: 108, led: 67 },
    KeyDef { label: "=", x1: 491, y1: 81, x2: 516, y2: 108, led: 73 },
    KeyDef { label: "Backspace", x1: 531, y1: 81, x2: 591, y2: 108, led: 79 },
    KeyDef { label: "Delete", x1: 604, y1: 81, x2: 629, y2: 108, led: 85 },
    KeyDef { label: "Tab", x1: 34, y1: 120, x2: 78, y2: 147, led: 2 },
    KeyDef { label: "Q", x1: 89, y1: 119, x2: 114, y2: 146, led: 8 },
    KeyDef { label: "W", x1: 127, y1: 119, x2: 152, y2: 146, led: 14 },
    KeyDef { label: "E", x1: 165, y1: 119, x2: 190, y2: 146, led: 20 },
    KeyDef { label: "R", x1: 204, y1: 119, x2: 229, y2: 146, led: 26 },
    KeyDef { label: "T", x1: 242, y1: 119, x2: 267, y2: 146, led: 32 },
    KeyDef { label: "Y", x1: 280, y1: 119, x2: 305, y2: 146, led: 38 },
    KeyDef { label: "U", x1: 318, y1: 119, x2: 343, y2: 146, led: 44 },
    KeyDef { label: "I", x1: 356, y1: 119, x2: 381, y2: 146, led: 50 },
    KeyDef { label: "O", x1: 395, y1: 119, x2: 420, y2: 146, led: 56 },
    KeyDef { label: "P", x1: 433, y1: 119, x2: 458, y2: 146, led: 62 },
    KeyDef { label: "[", x1: 471, y1: 120, x2: 496, y2: 147, led: 68 },
    KeyDef { label: "]", x1: 509, y1: 119, x2: 534, y2: 146, led: 74 },
    KeyDef { label: "\\", x1: 549, y1: 119, x2: 593, y2: 146, led: 80 },
    KeyDef { label: "PgUp", x1: 605, y1: 120, x2: 630, y2: 147, led: 86 },
    KeyDef { label: "CapsLock", x1: 33, y1: 158, x2: 85, y2: 185, led: 3 },
    KeyDef { label: "A", x1: 98, y1: 158, x2: 123, y2: 185, led: 9 },
    KeyDef { label: "S", x1: 136, y1: 158, x2: 161, y2: 185, led: 15 },
    KeyDef { label: "D", x1: 174, y1: 158, x2: 199, y2: 185, led: 21 },
    KeyDef { label: "F", x1: 213, y1: 158, x2: 238, y2: 185, led: 27 },
    KeyDef { label: "G", x1: 252, y1: 158, x2: 277, y2: 185, led: 33 },
    KeyDef { label: "H", x1: 290, y1: 158, x2: 315, y2: 185, led: 39 },
    KeyDef { label: "J", x1: 327, y1: 158, x2: 352, y2: 185, led: 45 },
    KeyDef { label: "K", x1: 366, y1: 158, x2: 391, y2: 185, led: 51 },
    KeyDef { label: "L", x1: 405, y1: 158, x2: 430, y2: 185, led: 57 },
    KeyDef { label: ";", x1: 443, y1: 158, x2: 468, y2: 185, led: 63 },
    KeyDef { label: "'", x1: 481, y1: 158, x2: 506, y2: 185, led: 69 },
    KeyDef { label: "Enter", x1: 521, y1: 158, x2: 591, y2: 185, led: 81 },
    KeyDef { label: "LShift", x1: 33, y1: 195, x2: 105, y2: 222, led: 4 },
    KeyDef { label: "Z", x1: 116, y1: 195, x2: 141, y2: 222, led: 10 },
    KeyDef { label: "X", x1: 155, y1: 195, x2: 180, y2: 222, led: 16 },
    KeyDef { label: "C", x1: 193, y1: 195, x2: 218, y2: 222, led: 22 },
    KeyDef { label: "V", x1: 232, y1: 195, x2: 257, y2: 222, led: 28 },
    KeyDef { label: "B", x1: 270, y1: 196, x2: 295, y2: 223, led: 34 },
    KeyDef { label: "N", x1: 309, y1: 195, x2: 334, y2: 222, led: 40 },
    KeyDef { label: "M", x1: 347, y1: 195, x2: 372, y2: 222, led: 46 },
    KeyDef { label: ",", x1: 384, y1: 195, x2: 409, y2: 222, led: 52 },
    KeyDef { label: ".", x1: 424, y1: 195, x2: 449, y2: 222, led: 58 },
    KeyDef { label: "/", x1: 463, y1: 195, x2: 488, y2: 222, led: 64 },
    KeyDef { label: "RShift", x1: 502, y1: 195, x2: 558, y2: 222, led: 70 },
    KeyDef { label: "Up", x1: 567, y1: 195, x2: 592, y2: 222, led: 82 },
    KeyDef { label: "LCtrl", x1: 34, y1: 234, x2: 69, y2: 261, led: 5 },
    KeyDef { label: "LWin", x1: 79, y1: 234, x2: 114, y2: 261, led: 11 },
    KeyDef { label: "LAlt", x1: 122, y1: 235, x2: 157, y2: 262, led: 17 },
    KeyDef { label: "Space", x1: 174, y1: 235, x2: 400, y2: 262, led: 35 },
    KeyDef { label: "RCtrl", x1: 463, y1: 236, x2: 497, y2: 263, led: 59 },
    KeyDef { label: "FN", x1: 414, y1: 235, x2: 449, y2: 262, led: 53 },
    KeyDef { label: "Left", x1: 529, y1: 234, x2: 554, y2: 261, led: 77 },
    KeyDef { label: "Down", x1: 568, y1: 234, x2: 593, y2: 261, led: 83 },
    KeyDef { label: "Right", x1: 605, y1: 234, x2: 630, y2: 261, led: 89 },
    KeyDef { label: "PgDn", x1: 604, y1: 159, x2: 629, y2: 186, led: 87 },
];

pub const EFFECTS: [EffectSpec; 20] = [
    EffectSpec { slot: 1, name: "Fixed on", code: 1, has_speed: false, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 2, name: "Respire", code: 2, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 3, name: "Rainbow", code: 3, has_speed: true, has_brightness: true, has_colorful: false, has_color: false, hidden: false },
    EffectSpec { slot: 4, name: "Flash away", code: 4, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 5, name: "Raindrops", code: 5, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 6, name: "Rainbow wheel", code: 6, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: true },
    EffectSpec { slot: 7, name: "Ripples shining", code: 7, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 8, name: "Stars twinkle", code: 8, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 9, name: "Shadow disappear", code: 9, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: true },
    EffectSpec { slot: 10, name: "Retro snake", code: 10, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 11, name: "Neon stream", code: 11, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 12, name: "Reaction", code: 12, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 13, name: "Sine wave", code: 13, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: false },
    EffectSpec { slot: 14, name: "Retinue scanning", code: 14, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: true },
    EffectSpec { slot: 15, name: "Rotating windmill", code: 15, has_speed: true, has_brightness: true, has_colorful: false, has_color: false, hidden: false },
    EffectSpec { slot: 16, name: "Colorful waterfall", code: 16, has_speed: true, has_brightness: true, has_colorful: false, has_color: false, hidden: false },
    EffectSpec { slot: 17, name: "Blossoming", code: 17, has_speed: true, has_brightness: true, has_colorful: false, has_color: false, hidden: false },
    EffectSpec { slot: 18, name: "Rotating storm", code: 18, has_speed: true, has_brightness: true, has_colorful: true, has_color: true, hidden: true },
    EffectSpec { slot: 19, name: "Custom (per-key)", code: 21, has_speed: false, has_brightness: false, has_colorful: false, has_color: false, hidden: false },
    EffectSpec { slot: 20, name: "OFF", code: 0, has_speed: false, has_brightness: false, has_colorful: false, has_color: false, hidden: false },
];

pub const LIGHT_HW: [u8; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
pub const SPEED_HW: [u8; 5] = [0, 1, 2, 3, 4];
pub const SLEEP_UI_SECS: [u16; 9] = [60, 90, 120, 180, 240, 300, 600, 900, 1200];
pub const SLEEP_HW: [u8; 9] = [2, 3, 4, 6, 8, 10, 20, 30, 40];
pub const CUSTOM_EFFECT_SLOT: u8 = 19;
pub const MATRIX_LEN: usize = 128;
pub const DEBOUNCE_MAX: u8 = 4;
pub const PASSWORD_F75: [u8; 6] = [0x3, 0x0, 0x0, 0x0, 0x0, 0xcd];
