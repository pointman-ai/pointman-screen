//! Control on Hyprland (EXT-218): the [`Act`]s that [`crate::control`] works out, as a wlroots virtual pointer
//! (`zwlr_virtual_pointer_v1`) and virtual keyboard (`zwp_virtual_keyboard_v1`) on the Wayland socket the
//! capture already finds. No root, no uinput, no daemon, and no clipboard: typed text goes in as key events.
//!
//! - **Where:** a place is in layout pixels (what `hyprctl` gives), and the pointer is moved with
//!   `motion_absolute` over the box all the monitors cover together.
//! - **Keys:** macOS key codes become evdev codes ([`evdev`]). The keyboard's keymap is written here, a
//!   US layout of those keys, so a code means the same key whatever layout the desktop has.
//! - **Modifiers:** an event's `mods` are set as the keyboard's modifiers around it. cmd is Ctrl (cmd+c and
//!   cmd+v copy and paste in apps; in a terminal cmd+c interrupts) and opt is Alt. Super is never sent, so the
//!   one controlling can't reach the desktop's own bindings with it; the desktop's other bindings still see
//!   these keys.
//! - **Typed text:** a US keyboard's characters are keys; any other character gets a spare key in the keymap,
//!   which is sent again with it.
//!
//! [`Plan`] is the maths, in plain functions that any OS tests; the connection is Linux's.

use crate::control::{Act, Button};
use crate::geom::Rect;

/// Shift, Control and Alt as xkb numbers its modifier masks.
const SHIFT: u32 = 1;
const CTRL: u32 = 4;
const ALT: u32 = 8;
/// CGEventFlags, as [`crate::control`] makes them.
const F_SHIFT: u64 = 0x0002_0000;
const F_CTRL: u64 = 0x0004_0000;
const F_ALT: u64 = 0x0008_0000;
const F_CMD: u64 = 0x0010_0000;

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const KEY_RETURN: u32 = 28;
const KEY_TAB: u32 = 15;
/// Spare keys for characters the US layout hasn't: evdev 200 up, at most this many in a keymap.
const SPARE: u32 = 200;
const SPARE_MAX: usize = 40;

/// (macOS key code, evdev code, keysym, keysym with shift). A one-character keysym is that character.
type Key = (u16, u32, &'static str, &'static str);

#[rustfmt::skip]
const KEYS: &[Key] = &[
    (0, 30, "a", "A"), (11, 48, "b", "B"), (8, 46, "c", "C"), (2, 32, "d", "D"), (14, 18, "e", "E"),
    (3, 33, "f", "F"), (5, 34, "g", "G"), (4, 35, "h", "H"), (34, 23, "i", "I"), (38, 36, "j", "J"),
    (40, 37, "k", "K"), (37, 38, "l", "L"), (46, 50, "m", "M"), (45, 49, "n", "N"), (31, 24, "o", "O"),
    (35, 25, "p", "P"), (12, 16, "q", "Q"), (15, 19, "r", "R"), (1, 31, "s", "S"), (17, 20, "t", "T"),
    (32, 22, "u", "U"), (9, 47, "v", "V"), (13, 17, "w", "W"), (7, 45, "x", "X"), (16, 21, "y", "Y"),
    (6, 44, "z", "Z"),
    (18, 2, "1", "!"), (19, 3, "2", "@"), (20, 4, "3", "#"), (21, 5, "4", "$"), (23, 6, "5", "%"),
    (22, 7, "6", "^"), (26, 8, "7", "&"), (28, 9, "8", "*"), (25, 10, "9", "("), (29, 11, "0", ")"),
    (27, 12, "-", "_"), (24, 13, "=", "+"), (33, 26, "[", "{"), (30, 27, "]", "}"), (42, 43, "\\", "|"),
    (41, 39, ";", ":"), (39, 40, "'", "\""), (50, 41, "`", "~"), (43, 51, ",", "<"), (47, 52, ".", ">"),
    (44, 53, "/", "?"), (10, 86, "<", ">"),
    (49, 57, " ", ""), (36, 28, "Return", ""), (48, 15, "Tab", ""), (51, 14, "BackSpace", ""),
    (53, 1, "Escape", ""), (57, 58, "Caps_Lock", ""), (117, 111, "Delete", ""),
    (123, 105, "Left", ""), (124, 106, "Right", ""), (125, 108, "Down", ""), (126, 103, "Up", ""),
    (115, 102, "Home", ""), (119, 107, "End", ""), (116, 104, "Prior", ""), (121, 109, "Next", ""),
    (114, 110, "Insert", ""),
    (122, 59, "F1", ""), (120, 60, "F2", ""), (99, 61, "F3", ""), (118, 62, "F4", ""), (96, 63, "F5", ""),
    (97, 64, "F6", ""), (98, 65, "F7", ""), (100, 66, "F8", ""), (101, 67, "F9", ""), (109, 68, "F10", ""),
    (103, 87, "F11", ""), (111, 88, "F12", ""), (105, 183, "F13", ""), (107, 184, "F14", ""),
    (113, 185, "F15", ""), (106, 186, "F16", ""), (64, 187, "F17", ""), (79, 188, "F18", ""), (80, 189, "F19", ""),
    (82, 82, "KP_0", ""), (83, 79, "KP_1", ""), (84, 80, "KP_2", ""), (85, 81, "KP_3", ""),
    (86, 75, "KP_4", ""), (87, 76, "KP_5", ""), (88, 77, "KP_6", ""), (89, 71, "KP_7", ""),
    (91, 72, "KP_8", ""), (92, 73, "KP_9", ""), (65, 83, "KP_Decimal", ""), (67, 55, "KP_Multiply", ""),
    (69, 78, "KP_Add", ""), (78, 74, "KP_Subtract", ""), (75, 98, "KP_Divide", ""), (76, 96, "KP_Enter", ""),
    (81, 117, "KP_Equal", ""), (71, 69, "Num_Lock", ""),
    (72, 115, "XF86AudioRaiseVolume", ""), (73, 114, "XF86AudioLowerVolume", ""), (74, 113, "XF86AudioMute", ""),
];

/// macOS's modifier keys (cmd, shift, opt, ctrl, fn): an event's `mods` say them, so they're not keys here.
fn is_modifier(code: u16) -> bool {
    matches!(code, 54..=56 | 58..=63)
}

/// The evdev code of a macOS key code.
pub fn evdev(mac: u16) -> Option<u32> {
    KEYS.iter().find(|k| k.0 == mac).map(|k| k.1)
}

/// The key, and whether with shift, that types `c` on the US layout.
pub fn ascii(c: char) -> Option<(u32, bool)> {
    let s = c.to_string();
    KEYS.iter().filter(|k| k.2.chars().count() == 1).find_map(|k| {
        if k.2 == s {
            Some((k.1, false))
        } else if k.3 == s {
            Some((k.1, true))
        } else {
            None
        }
    })
}

/// CGEventFlags as xkb's modifier mask: shift, ctrl and cmd (as Ctrl), and opt (as Alt).
pub fn mask(flags: u64) -> u32 {
    let mut m = 0;
    if flags & F_SHIFT != 0 {
        m |= SHIFT;
    }
    if flags & (F_CTRL | F_CMD) != 0 {
        m |= CTRL;
    }
    if flags & F_ALT != 0 {
        m |= ALT;
    }
    m
}

fn keysym(s: &str) -> String {
    match s.chars().collect::<Vec<_>>().as_slice() {
        [c] => format!("U{:04X}", *c as u32),
        _ => s.to_string(),
    }
}

/// The keymap the virtual keyboard has: the keys above, and a spare key for each of `spare`.
pub fn keymap(spare: &[char]) -> String {
    let mut keys: Vec<(u32, String)> = KEYS
        .iter()
        .map(|k| {
            let syms =
                if k.3.is_empty() || k.3 == k.2 { keysym(k.2) } else { format!("{}, {}", keysym(k.2), keysym(k.3)) };
            (k.1, syms)
        })
        .collect();
    keys.extend(spare.iter().take(SPARE_MAX).enumerate().map(|(i, c)| (SPARE + i as u32, keysym(&c.to_string()))));
    let mut text = String::from("xkb_keymap {\nxkb_keycodes {\n");
    for (code, _) in &keys {
        text += &format!("<K{code}> = {};\n", code + 8);
    }
    text += "};\nxkb_types { include \"complete\" };\nxkb_compat { include \"complete\" };\nxkb_symbols {\n";
    for (code, syms) in &keys {
        text += &format!("key <K{code}> {{ [ {syms} ] }};\n");
    }
    text + "};\n};\n"
}

/// What to say to the compositor.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// The pointer to `x`,`y` of a box `w`×`h`.
    Motion {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    },
    Button {
        code: u32,
        down: bool,
    },
    /// Pixels, as wl_pointer's axes count: below 0 is up and left.
    Axis {
        horizontal: bool,
        value: f64,
    },
    Key {
        code: u32,
        down: bool,
    },
    Mods(u32),
    /// A new keymap.
    Keymap(String),
}

/// A virtual keyboard and pointer's state: the box the monitors cover, the modifiers set, the spare keys.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    layout: Rect,
    mods: u32,
    spare: Vec<char>,
}

impl Plan {
    /// For monitors covering `layout` (layout pixels).
    pub fn new(layout: Rect) -> Plan {
        Plan { layout, mods: 0, spare: Vec::new() }
    }

    /// The box `displays` cover together.
    pub fn covering(displays: &[Rect]) -> Option<Rect> {
        let first = displays.first()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.right(), first.bottom());
        for d in displays {
            (x0, y0, x1, y1) = (x0.min(d.x), y0.min(d.y), x1.max(d.right()), y1.max(d.bottom()));
        }
        Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    /// The keymap to start with.
    pub fn first_keymap(&self) -> String {
        keymap(&self.spare)
    }

    fn motion(&self, x: f64, y: f64) -> Op {
        let (w, h) = (self.layout.width.max(1.0), self.layout.height.max(1.0));
        let at = |v: f64, from: f64, size: f64| (v - from).clamp(0.0, size - 1.0).round() as u32;
        Op::Motion { x: at(x, self.layout.x, w), y: at(y, self.layout.y, h), w: w as u32, h: h as u32 }
    }

    fn mods(&mut self, to: u32, ops: &mut Vec<Op>) {
        if self.mods != to {
            self.mods = to;
            ops.push(Op::Mods(to));
        }
    }

    fn tap(&mut self, code: u32, shift: bool, ops: &mut Vec<Op>) {
        self.mods(if shift { SHIFT } else { 0 }, ops);
        ops.push(Op::Key { code, down: true });
        ops.push(Op::Key { code, down: false });
    }

    /// An act as what to say.
    pub fn ops(&mut self, act: &Act) -> Vec<Op> {
        let mut ops = Vec::new();
        match act {
            Act::Move { x, y, .. } => ops.push(self.motion(*x, *y)),
            Act::Press { button, down, x, y, flags, .. } => {
                ops.push(self.motion(*x, *y));
                self.mods(if *down { mask(*flags) } else { 0 }, &mut ops);
                let code = if *button == Button::Left { BTN_LEFT } else { BTN_RIGHT };
                ops.push(Op::Button { code, down: *down });
            }
            Act::Scroll { dx, dy, .. } => {
                // macOS's positive is up and left; Wayland's is down and right
                for (horizontal, v) in [(false, *dy), (true, *dx)] {
                    if v != 0 {
                        ops.push(Op::Axis { horizontal, value: -f64::from(v) });
                    }
                }
            }
            Act::Key { code, down, flags } => {
                if let (false, Some(key)) = (is_modifier(*code), evdev(*code)) {
                    self.mods(mask(*flags), &mut ops);
                    ops.push(Op::Key { code: key, down: *down });
                }
            }
            Act::Type(text) => {
                for c in text.chars() {
                    match c {
                        '\n' => self.tap(KEY_RETURN, false, &mut ops),
                        '\t' => self.tap(KEY_TAB, false, &mut ops),
                        c if c.is_control() => {}
                        c => {
                            if let Some((code, shift)) = ascii(c) {
                                self.tap(code, shift, &mut ops);
                                continue;
                            }
                            let at = match self.spare.iter().position(|s| *s == c) {
                                Some(at) => at,
                                None => {
                                    if self.spare.len() >= SPARE_MAX {
                                        self.spare.clear();
                                    }
                                    self.spare.push(c);
                                    ops.push(Op::Keymap(keymap(&self.spare)));
                                    self.spare.len() - 1
                                }
                            };
                            self.tap(SPARE + at as u32, false, &mut ops);
                        }
                    }
                }
                self.mods(0, &mut ops);
            }
        }
        ops
    }
}

/// `hyprctl monitors`' layout box, from the displays it listed.
pub fn layout_of(displays: &[crate::screens::Display]) -> Option<Rect> {
    Plan::covering(&displays.iter().map(|d| d.bounds).collect::<Vec<_>>())
}

#[cfg(target_os = "linux")]
pub use conn::{connect, post};

#[cfg(not(target_os = "linux"))]
pub fn connect(_: &crate::hypr::Session) -> anyhow::Result<()> {
    anyhow::bail!("control on Hyprland works on Linux only")
}

#[cfg(not(target_os = "linux"))]
pub fn post(_: &[Act]) -> anyhow::Result<()> {
    anyhow::bail!("control on Hyprland works on Linux only")
}

#[cfg(target_os = "linux")]
mod conn {
    use std::io::Write;
    use std::os::fd::{AsFd, FromRawFd};
    use std::os::unix::net::UnixStream;
    use std::sync::{Mutex, MutexGuard};
    use std::time::Instant;

    use anyhow::{anyhow, bail, Context, Result};
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_pointer, wl_registry, wl_seat};
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
    use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
    use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;
    use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
    use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

    use super::{layout_of, Op, Plan};
    use crate::control::Act;
    use crate::hypr::{runtime_dir, Session};

    struct State;

    macro_rules! quiet {
        ($($t:ty, $d:ty);*) => {$(
            impl Dispatch<$t, $d> for State {
                fn event(_: &mut Self, _: &$t, _: <$t as wayland_client::Proxy>::Event, _: &$d, _: &Connection, _: &QueueHandle<Self>) {}
            }
        )*};
    }
    quiet!(wl_registry::WlRegistry, GlobalListContents; wl_seat::WlSeat, (); ZwlrVirtualPointerManagerV1, ();
           ZwlrVirtualPointerV1, (); ZwpVirtualKeyboardManagerV1, (); ZwpVirtualKeyboardV1, ());

    struct Wl {
        queue: EventQueue<State>,
        pointer: ZwlrVirtualPointerV1,
        keyboard: ZwpVirtualKeyboardV1,
        plan: Plan,
        start: Instant,
    }

    static WL: Mutex<Option<Wl>> = Mutex::new(None);

    fn held() -> MutexGuard<'static, Option<Wl>> {
        WL.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Connects to the session's compositor, and makes its virtual pointer and keyboard.
    pub fn connect(session: &Session) -> Result<()> {
        let socket = session
            .env
            .iter()
            .find(|(k, _)| k == "WAYLAND_DISPLAY")
            .map(|(_, v)| v.clone())
            .ok_or_else(|| anyhow!("no Wayland socket was found"))?;
        let path = if socket.starts_with('/') { socket.into() } else { runtime_dir().join(socket) };
        let stream = UnixStream::connect(&path).with_context(|| format!("connecting to {}", path.display()))?;
        let conn = Connection::from_socket(stream)?;
        let (globals, queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=1, ()).map_err(|_| anyhow!("the compositor has no seat"))?;
        let pointers: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| {
            anyhow!("this compositor has no virtual pointer (zwlr_virtual_pointer_v1), so it can't be controlled")
        })?;
        let keyboards: ZwpVirtualKeyboardManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| {
            anyhow!("this compositor has no virtual keyboard (zwp_virtual_keyboard_v1), so it can't be controlled")
        })?;
        let pointer = pointers.create_virtual_pointer(Some(&seat), &qh, ());
        let keyboard = keyboards.create_virtual_keyboard(&seat, &qh, ());
        let layout = layout_of(&session.list()?.displays).ok_or_else(|| anyhow!("Hyprland lists no monitors"))?;
        let mut wl = Wl { queue, pointer, keyboard, plan: Plan::new(layout), start: Instant::now() };
        let text = wl.plan.first_keymap();
        wl.keymap(&text)?;
        wl.queue.roundtrip(&mut State).context("the compositor refused the virtual devices")?;
        *held() = Some(wl);
        Ok(())
    }

    /// The acts, done on the connection `connect` made.
    pub fn post(acts: &[Act]) -> Result<()> {
        let mut guard = held();
        let Some(wl) = guard.as_mut() else { bail!("control isn't connected to the desktop") };
        let result = acts.iter().try_for_each(|a| wl.act(a));
        if result.is_err() {
            *guard = None; // a broken connection is made again by the next grant
        }
        result
    }

    impl Wl {
        fn time(&self) -> u32 {
            self.start.elapsed().as_millis() as u32
        }

        fn keymap(&self, text: &str) -> Result<()> {
            // SAFETY: memfd_create makes a new descriptor that nothing else owns
            let fd = unsafe { libc::memfd_create(c"screen-keymap".as_ptr(), libc::MFD_CLOEXEC) };
            if fd < 0 {
                bail!("no memory file for the keymap: {}", std::io::Error::last_os_error());
            }
            // SAFETY: fd is open, and owned by nothing else
            let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
            file.write_all(text.as_bytes())?;
            file.write_all(&[0])?;
            self.keyboard.keymap(1, file.as_fd(), text.len() as u32 + 1);
            Ok(())
        }

        fn act(&mut self, act: &Act) -> Result<()> {
            for op in self.plan.ops(act) {
                let t = self.time();
                match op {
                    Op::Motion { x, y, w, h } => {
                        self.pointer.motion_absolute(t, x, y, w, h);
                        self.pointer.frame();
                    }
                    Op::Button { code, down } => {
                        let state =
                            if down { wl_pointer::ButtonState::Pressed } else { wl_pointer::ButtonState::Released };
                        self.pointer.button(t, code, state);
                        self.pointer.frame();
                    }
                    Op::Axis { horizontal, value } => {
                        let axis = if horizontal {
                            wl_pointer::Axis::HorizontalScroll
                        } else {
                            wl_pointer::Axis::VerticalScroll
                        };
                        self.pointer.axis_source(wl_pointer::AxisSource::Finger);
                        self.pointer.axis(t, axis, value);
                        self.pointer.frame();
                    }
                    Op::Key { code, down } => self.keyboard.key(t, code, u32::from(down)),
                    Op::Mods(m) => self.keyboard.modifiers(m, 0, 0, 0),
                    Op::Keymap(text) => self.keymap(&text)?,
                }
            }
            self.queue.roundtrip(&mut State).context("the compositor dropped the control connection")?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: Rect = Rect::new(0.0, 0.0, 2400.0, 1350.0);

    #[test]
    fn mac_key_codes_are_evdev_keys() {
        assert_eq!(evdev(0), Some(30)); // a
        assert_eq!(evdev(36), Some(28)); // return
        assert_eq!(evdev(51), Some(14)); // delete is backspace
        assert_eq!(evdev(117), Some(111)); // forward delete
        assert_eq!(evdev(126), Some(103)); // up
        assert_eq!(evdev(122), Some(59)); // F1
        assert_eq!(evdev(56), None); // shift is in mods
        assert_eq!(evdev(127), None);
        // no two mac keys are one evdev key, and none is listed twice
        for (i, a) in KEYS.iter().enumerate() {
            for b in &KEYS[i + 1..] {
                assert!(a.0 != b.0 && a.1 != b.1, "{a:?} {b:?}");
            }
            assert!(a.1 + 8 < 256);
        }
    }

    #[test]
    fn characters_are_keys_and_shifted_keys() {
        assert_eq!(ascii('a'), Some((30, false)));
        assert_eq!(ascii('A'), Some((30, true)));
        assert_eq!(ascii('!'), Some((2, true)));
        assert_eq!(ascii(' '), Some((57, false)));
        assert_eq!(ascii('~'), Some((41, true)));
        assert_eq!(ascii('é'), None);
        for c in ' '..='~' {
            assert!(ascii(c).is_some(), "{c}");
        }
    }

    #[test]
    fn modifiers_cmd_is_ctrl_and_super_is_never_sent() {
        assert_eq!(mask(0x0010_0000), CTRL);
        assert_eq!(mask(0x0012_0000), CTRL | SHIFT);
        assert_eq!(mask(0x0008_0000 | 0x0004_0000), ALT | CTRL);
        assert_eq!(mask(0), 0);
    }

    #[test]
    fn a_place_is_a_place_in_the_monitors_box() {
        let p = Plan::new(Rect::new(-1920.0, 0.0, 4320.0, 1350.0));
        assert_eq!(p.motion(0.0, 100.0), Op::Motion { x: 1920, y: 100, w: 4320, h: 1350 });
        // outside it stays on it
        assert_eq!(p.motion(9999.0, -5.0), Op::Motion { x: 4319, y: 0, w: 4320, h: 1350 });
        let both = Plan::covering(&[Rect::new(0.0, 0.0, 2400.0, 1350.0), Rect::new(-1920.0, -200.0, 1920.0, 1080.0)]);
        assert_eq!(both, Some(Rect::new(-1920.0, -200.0, 4320.0, 1550.0)));
        assert_eq!(Plan::covering(&[]), None);
    }

    #[test]
    fn a_click_moves_then_presses_and_scroll_is_wayland_signed() {
        let mut p = Plan::new(LAYOUT);
        let press =
            Act::Press { button: Button::Right, down: true, x: 1200.0, y: 675.0, clicks: 1, flags: 0x0002_0000 };
        assert_eq!(
            p.ops(&press),
            vec![
                Op::Motion { x: 1200, y: 675, w: 2400, h: 1350 },
                Op::Mods(SHIFT),
                Op::Button { code: BTN_RIGHT, down: true }
            ]
        );
        let up = Act::Press { button: Button::Right, down: false, x: 1200.0, y: 675.0, clicks: 1, flags: 0 };
        assert_eq!(p.ops(&up)[1..], [Op::Mods(0), Op::Button { code: BTN_RIGHT, down: false }]);
        let scroll = Act::Scroll { x: 0.0, y: 0.0, dx: -3, dy: 12 };
        assert_eq!(
            p.ops(&scroll),
            vec![Op::Axis { horizontal: false, value: -12.0 }, Op::Axis { horizontal: true, value: 3.0 }]
        );
    }

    #[test]
    fn keys_set_their_modifiers_and_modifier_keys_are_not_keys() {
        let mut p = Plan::new(LAYOUT);
        let c = Act::Key { code: 8, down: true, flags: 0x0010_0000 };
        assert_eq!(p.ops(&c), vec![Op::Mods(CTRL), Op::Key { code: 46, down: true }]);
        // same modifiers: no second Mods
        let up = Act::Key { code: 8, down: false, flags: 0x0010_0000 };
        assert_eq!(p.ops(&up), vec![Op::Key { code: 46, down: false }]);
        assert_eq!(p.ops(&Act::Key { code: 56, down: true, flags: 0x0002_0000 }), vec![]);
        assert_eq!(p.ops(&Act::Key { code: 127, down: true, flags: 0 }), vec![]);
    }

    #[test]
    fn text_is_typed_as_keys_with_spare_keys_for_the_rest() {
        let mut p = Plan::new(LAYOUT);
        let ops = p.ops(&Act::Type("Hi\té".into()));
        let tap = |code| [Op::Key { code, down: true }, Op::Key { code, down: false }];
        let mut want = vec![Op::Mods(SHIFT)];
        want.extend(tap(35)); // H
        want.push(Op::Mods(0));
        want.extend(tap(23)); // i
        want.extend(tap(KEY_TAB));
        assert_eq!(ops[..want.len()], want[..]);
        assert!(matches!(&ops[want.len()], Op::Keymap(k) if k.contains("<K200> = 208;") && k.contains("U00E9")));
        assert_eq!(ops[want.len() + 1..], tap(SPARE));
        // the same character again needs no new keymap
        assert!(p.ops(&Act::Type("é".into())).iter().all(|o| !matches!(o, Op::Keymap(_))));
        // a control character types nothing
        assert_eq!(p.ops(&Act::Type("\u{7}".into())), vec![]);
    }

    #[test]
    fn the_keymap_names_every_key() {
        let k = keymap(&[]);
        assert!(k.starts_with("xkb_keymap {"));
        assert!(k.contains("<K30> = 38;") && k.contains("key <K30> { [ U0061, U0041 ] };"));
        assert!(k.contains("key <K28> { [ Return ] };"));
        assert!(k.contains("key <K57> { [ U0020 ] };"));
        assert!(k.contains("key <K43> { [ U005C, U007C ] };"));
        assert_eq!(k.matches("<K").count(), 2 * KEYS.len());
    }
}
