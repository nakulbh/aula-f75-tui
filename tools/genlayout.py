import sys, re
ini = open(sys.argv[1], 'rb').read().decode('latin-1').replace('\r','')
text_xml = open(sys.argv[2], 'rb').read().decode('utf-16')
names = dict(re.findall(r'<tc_kb_led(\d+)>([^<]*)</tc_kb_led\d+>', text_xml))
opt, keys, sec, last_comment = {}, [], None, None
for line in ini.split('\n'):
    s = line.strip()
    if s.startswith('['): sec = s; continue
    if sec == '[OPT]' and '=' in s and not s.startswith(';') and not s.startswith('//'):
        k, v = s.split('=', 1); opt[k.strip()] = v.strip()
    if sec == '[KEY]':
        if s.startswith(';'): last_comment = s[1:]; continue
        m = re.match(r'K(\d+)=(.*)', s)
        if m:
            f = [x.strip() for x in m.group(2).split(',')]
            x1, y1, x2, y2 = map(int, f[:4]); led = int(f[7])
            if x2 > 0: keys.append((last_comment, x1, y1, x2, y2, led))
def ints(k): return [int(x, 0) for x in opt[k].split(',') if x.strip()]
mask = int(opt['LedMask'], 0)
out = ["// @generated from AULA F75 driver v2.0 Dev/kb/1/KB.ini and Text/en/text.xml.",
       "// Regenerate rather than hand-edit. See docs/PROTOCOL.md.", "",
       "use crate::protocol::EffectSpec;", "",
       "/// A physical key: label, bounding box in the vendor's 640x270 canvas, and LED index.",
       "#[derive(Debug, Clone, Copy)]", "#[allow(dead_code)] // y2 kept for completeness of the vendor rectangle",
       "pub struct KeyDef { pub label: &'static str, pub x1: u16, pub y1: u16, pub x2: u16, pub y2: u16, pub led: u8 }", "",
       f"pub const KEYS: [KeyDef; {len(keys)}] = ["]
for (n, x1, y1, x2, y2, led) in keys:
    lab = n.replace('\\', '\\\\').replace('"', '\\"')
    out.append(f'    KeyDef {{ label: "{lab}", x1: {x1}, y1: {y1}, x2: {x2}, y2: {y2}, led: {led} }},')
out += ["];", ""]
effects = []
for i in range(1, 64):
    k = f'LedOpt{i}'
    if k not in opt: continue
    v = ints(k)
    if v == [0]*7 and names.get(str(i), '').upper() != 'OFF': continue
    effects.append((i, v))
out.append(f"pub const EFFECTS: [EffectSpec; {len(effects)}] = [")
for (i, v) in effects:
    # Field 1 is the firmware effect code written to LED block byte 0x0A and used to key
    # the per-effect tables (confirmed on hardware); 21 = self-define, 0 = off. Field 2 is
    # not used by the firmware's tables (kept out of the generated file).
    code, _other, speed, light, direct, rnd, color = v
    name = names.get(str(i), '') or ('Custom (per-key)' if i - 1 == int(opt['GaoshouIndex']) else f'Effect {i}')
    hidden = bool(mask & (1 << (i - 1)))
    if name == 'Self-define': name = 'Custom (per-key)'
    out.append(f'    EffectSpec {{ slot: {i}, name: "{name.replace("_", " ")}", code: {code}, has_speed: {str(bool(speed)).lower()}, '
               f'has_brightness: {str(bool(light)).lower()}, has_colorful: {str(bool(rnd)).lower()}, has_color: {str(bool(color)).lower()}, hidden: {str(hidden).lower()} }},')
out += ["];", ""]
def arr(name, ty, vals): out.append(f"pub const {name}: [{ty}; {len(vals)}] = [{', '.join(map(str, vals))}];")
arr("LIGHT_HW", "u8", ints('LightHW')); arr("SPEED_HW", "u8", ints('SpeedHW'))
arr("SLEEP_UI_SECS", "u16", ints('SleepUI')); arr("SLEEP_HW", "u8", ints('SleepHW'))
out.append(f"pub const CUSTOM_EFFECT_SLOT: u8 = {int(opt['GaoshouIndex']) + 1};")
out.append(f"pub const MATRIX_LEN: usize = {int(opt['MatrixLen'])};")
dbm = int(opt['ShowDebounce'], 0)
out.append(f"pub const DEBOUNCE_MAX: u8 = {(dbm >> 24) & 0xff};")
psd = [int(x, 16) for x in opt['Psd'].split(',')]
out.append(f"pub const PASSWORD_F75: [u8; 6] = [{', '.join(hex(x) for x in psd)}];")
print('\n'.join(out))
