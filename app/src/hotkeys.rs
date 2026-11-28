//! Atalhos globais: `hotkey_listen` (segurar para falar) e `hotkey_panel` (mostra o chat).

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

pub enum HotkeyAction {
    TalkDown,
    TalkUp,
    TogglePanel,
}

pub struct Hotkeys {
    _manager: GlobalHotKeyManager,
    talk: Option<u32>,
    panel: Option<u32>,
}

pub fn parse(spec: &str) -> Option<HotKey> {
    let mut mods = Modifiers::empty();
    let mut code = None;
    let mut set_code = |c: Code| {
        if code.is_some() {
            return false;
        }
        code = Some(c);
        true
    };

    for part in spec.split('+').map(|p| p.trim().to_lowercase()) {
        if part.is_empty() {
            return None;
        }
        match part.as_str() {
            "ctrl" | "control" => mods |= Modifiers::CONTROL,
            "shift" => mods |= Modifiers::SHIFT,
            "alt" => mods |= Modifiers::ALT,
            "win" | "super" | "meta" => mods |= Modifiers::SUPER,
            "space" => {
                if !set_code(Code::Space) {
                    return None;
                }
            }
            "enter" => {
                if !set_code(Code::Enter) {
                    return None;
                }
            }
            "tab" => {
                if !set_code(Code::Tab) {
                    return None;
                }
            }
            "esc" | "escape" => {
                if !set_code(Code::Escape) {
                    return None;
                }
            }
            "backspace" => {
                if !set_code(Code::Backspace) {
                    return None;
                }
            }
            "insert" => {
                if !set_code(Code::Insert) {
                    return None;
                }
            }
            "delete" => {
                if !set_code(Code::Delete) {
                    return None;
                }
            }
            "home" => {
                if !set_code(Code::Home) {
                    return None;
                }
            }
            "end" => {
                if !set_code(Code::End) {
                    return None;
                }
            }
            "pageup" => {
                if !set_code(Code::PageUp) {
                    return None;
                }
            }
            "pagedown" => {
                if !set_code(Code::PageDown) {
                    return None;
                }
            }
            "up" | "arrowup" => {
                if !set_code(Code::ArrowUp) {
                    return None;
                }
            }
            "down" | "arrowdown" => {
                if !set_code(Code::ArrowDown) {
                    return None;
                }
            }
            "left" | "arrowleft" => {
                if !set_code(Code::ArrowLeft) {
                    return None;
                }
            }
            "right" | "arrowright" => {
                if !set_code(Code::ArrowRight) {
                    return None;
                }
            }
            "capslock" => {
                if !set_code(Code::CapsLock) {
                    return None;
                }
            }
            "backquote" | "grave" => {
                if !set_code(Code::Backquote) {
                    return None;
                }
            }
            "minus" => {
                if !set_code(Code::Minus) {
                    return None;
                }
            }
            "equal" | "equals" | "plus" => {
                if !set_code(Code::Equal) {
                    return None;
                }
            }
            "bracketleft" => {
                if !set_code(Code::BracketLeft) {
                    return None;
                }
            }
            "bracketright" => {
                if !set_code(Code::BracketRight) {
                    return None;
                }
            }
            "semicolon" => {
                if !set_code(Code::Semicolon) {
                    return None;
                }
            }
            "quote" => {
                if !set_code(Code::Quote) {
                    return None;
                }
            }
            "comma" => {
                if !set_code(Code::Comma) {
                    return None;
                }
            }
            "period" => {
                if !set_code(Code::Period) {
                    return None;
                }
            }
            "slash" => {
                if !set_code(Code::Slash) {
                    return None;
                }
            }
            "backslash" => {
                if !set_code(Code::Backslash) {
                    return None;
                }
            }
            k if k.len() == 1 => {
                let c = k.chars().next()?;
                let parsed: Code = match c {
                    'a'..='z' => format!("Key{}", c.to_ascii_uppercase()).parse().ok()?,
                    '0'..='9' => format!("Digit{c}").parse().ok()?,
                    '-' => Code::Minus,
                    '=' => Code::Equal,
                    '[' => Code::BracketLeft,
                    ']' => Code::BracketRight,
                    ';' => Code::Semicolon,
                    '\'' => Code::Quote,
                    ',' => Code::Comma,
                    '.' => Code::Period,
                    '/' => Code::Slash,
                    '\\' => Code::Backslash,
                    '`' => Code::Backquote,
                    _ => return None,
                };
                if !set_code(parsed) {
                    return None;
                }
            }
            k if k.len() > 1 && k.starts_with('f') => {
                let num: u8 = k[1..].parse().ok()?;
                if (1..=24).contains(&num) {
                    let parsed: Code = format!("F{num}").parse().ok()?;
                    if !set_code(parsed) {
                        return None;
                    }
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(HotKey::new(Some(mods).filter(|m| !m.is_empty()), code?))
}

pub fn from_egui_key(mods: egui::Modifiers, key: egui::Key) -> Option<String> {
    if key == egui::Key::Escape {
        return None;
    }
    let k = match key {
        egui::Key::A => "a",
        egui::Key::B => "b",
        egui::Key::C => "c",
        egui::Key::D => "d",
        egui::Key::E => "e",
        egui::Key::F => "f",
        egui::Key::G => "g",
        egui::Key::H => "h",
        egui::Key::I => "i",
        egui::Key::J => "j",
        egui::Key::K => "k",
        egui::Key::L => "l",
        egui::Key::M => "m",
        egui::Key::N => "n",
        egui::Key::O => "o",
        egui::Key::P => "p",
        egui::Key::Q => "q",
        egui::Key::R => "r",
        egui::Key::S => "s",
        egui::Key::T => "t",
        egui::Key::U => "u",
        egui::Key::V => "v",
        egui::Key::W => "w",
        egui::Key::X => "x",
        egui::Key::Y => "y",
        egui::Key::Z => "z",

        egui::Key::Num0 => "0",
        egui::Key::Num1 => "1",
        egui::Key::Num2 => "2",
        egui::Key::Num3 => "3",
        egui::Key::Num4 => "4",
        egui::Key::Num5 => "5",
        egui::Key::Num6 => "6",
        egui::Key::Num7 => "7",
        egui::Key::Num8 => "8",
        egui::Key::Num9 => "9",

        egui::Key::F1 => "f1",
        egui::Key::F2 => "f2",
        egui::Key::F3 => "f3",
        egui::Key::F4 => "f4",
        egui::Key::F5 => "f5",
        egui::Key::F6 => "f6",
        egui::Key::F7 => "f7",
        egui::Key::F8 => "f8",
        egui::Key::F9 => "f9",
        egui::Key::F10 => "f10",
        egui::Key::F11 => "f11",
        egui::Key::F12 => "f12",
        egui::Key::F13 => "f13",
        egui::Key::F14 => "f14",
        egui::Key::F15 => "f15",
        egui::Key::F16 => "f16",
        egui::Key::F17 => "f17",
        egui::Key::F18 => "f18",
        egui::Key::F19 => "f19",
        egui::Key::F20 => "f20",
        egui::Key::F21 => "f21",
        egui::Key::F22 => "f22",
        egui::Key::F23 => "f23",
        egui::Key::F24 => "f24",

        egui::Key::Space => "space",
        egui::Key::Enter => "enter",
        egui::Key::Tab => "tab",
        egui::Key::Backspace => "backspace",
        egui::Key::Insert => "insert",
        egui::Key::Delete => "delete",
        egui::Key::Home => "home",
        egui::Key::End => "end",
        egui::Key::PageUp => "pageup",
        egui::Key::PageDown => "pagedown",
        egui::Key::ArrowUp => "up",
        egui::Key::ArrowDown => "down",
        egui::Key::ArrowLeft => "left",
        egui::Key::ArrowRight => "right",
        egui::Key::CapsLock => "capslock",
        egui::Key::Backtick => "backquote",
        egui::Key::Minus => "minus",
        egui::Key::Equals | egui::Key::Plus => "equal",
        egui::Key::OpenBracket => "bracketleft",
        egui::Key::CloseBracket => "bracketright",
        egui::Key::Semicolon | egui::Key::Colon => "semicolon",
        egui::Key::Quote => "quote",
        egui::Key::Comma => "comma",
        egui::Key::Period => "period",
        egui::Key::Slash => "slash",
        egui::Key::Backslash => "backslash",

        _ => return None,
    };

    let mut parts = Vec::new();
    if mods.ctrl {
        parts.push("ctrl");
    }
    if mods.shift {
        parts.push("shift");
    }
    if mods.alt {
        parts.push("alt");
    }
    if mods.mac_cmd {
        parts.push("win");
    }
    parts.push(k);
    Some(parts.join("+"))
}

pub fn display_parts(spec: &str) -> Vec<String> {
    spec.split('+')
        .map(|p| p.trim().to_lowercase())
        .filter(|p| !p.is_empty())
        .map(|part| match part.as_str() {
            "ctrl" | "control" => "Ctrl".to_string(),
            "shift" => "Shift".to_string(),
            "alt" => "Alt".to_string(),
            "win" | "super" | "meta" => "Win".to_string(),
            "space" => "Space".to_string(),
            "enter" => "Enter".to_string(),
            "tab" => "Tab".to_string(),
            "esc" | "escape" => "Esc".to_string(),
            "backspace" => "Backspace".to_string(),
            "insert" => "Insert".to_string(),
            "delete" => "Delete".to_string(),
            "home" => "Home".to_string(),
            "end" => "End".to_string(),
            "pageup" => "Page Up".to_string(),
            "pagedown" => "Page Down".to_string(),
            "up" | "arrowup" => "Up".to_string(),
            "down" | "arrowdown" => "Down".to_string(),
            "left" | "arrowleft" => "Left".to_string(),
            "right" | "arrowright" => "Right".to_string(),
            "capslock" => "Caps Lock".to_string(),
            "backquote" | "grave" | "`" => "`".to_string(),
            "minus" | "-" => "-".to_string(),
            "equal" | "equals" | "plus" | "=" => "=".to_string(),
            "bracketleft" | "[" => "[".to_string(),
            "bracketright" | "]" => "]".to_string(),
            "semicolon" | ";" => ";".to_string(),
            "quote" | "'" => "'".to_string(),
            "comma" | "," => ",".to_string(),
            "period" | "." => ".".to_string(),
            "slash" | "/" => "/".to_string(),
            "backslash" | "\\" => "\\".to_string(),
            k if k.len() > 1 && k.starts_with('f') && k[1..].chars().all(|c| c.is_ascii_digit()) => {
                format!("F{}", &k[1..])
            }
            k if k.len() == 1 => k.to_ascii_uppercase(),
            other => {
                let mut c = other.chars();
                match c.next() {
                    None => String::new(),
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                }
            }
        })
        .collect()
}

impl Hotkeys {
    pub fn register(talk: &str, panel: &str) -> Option<Self> {
        let manager = GlobalHotKeyManager::new().ok()?;
        let reg = |spec: &str, fallback: &str| -> Option<u32> {
            for s in [spec, fallback] {
                if let Some(hk) = parse(s) {
                    if manager.register(hk).is_ok() {
                        tracing::info!("atalho registrado: {s}");
                        return Some(hk.id());
                    }
                    tracing::warn!("atalho {s} em uso por outro programa");
                }
            }
            None
        };
        let talk = reg(talk, "ctrl+shift+space");
        let panel = reg(panel, "alt+j");
        Some(Self { _manager: manager, talk, panel })
    }

    pub fn poll(&self) -> Vec<HotkeyAction> {
        let mut out = vec![];
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if Some(ev.id) == self.talk {
                out.push(match ev.state {
                    HotKeyState::Pressed => HotkeyAction::TalkDown,
                    HotKeyState::Released => HotkeyAction::TalkUp,
                });
            } else if Some(ev.id) == self.panel && ev.state == HotKeyState::Pressed {
                out.push(HotkeyAction::TogglePanel);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_combos() {
        assert!(parse("ctrl+shift+space").is_some());
        assert!(parse("alt+j").is_some());
        assert!(parse("f9").is_some());
        assert!(parse("ctrl+???").is_none());
        assert!(parse("ctrl+").is_none());
        assert!(parse("ctrl+a+b").is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn parses_all_extended_keys() {
        for f in 1..=24 {
            assert!(parse(&format!("f{f}")).is_some());
            assert!(parse(&format!("ctrl+shift+f{f}")).is_some());
        }
        assert!(parse("f25").is_none());

        for key in [
            "space", "enter", "tab", "esc", "escape", "backspace", "insert", "delete",
            "home", "end", "pageup", "pagedown", "up", "arrowup", "down", "arrowdown",
            "left", "arrowleft", "right", "arrowright", "capslock", "backquote", "grave",
            "minus", "equal", "bracketleft", "bracketright", "semicolon", "quote",
            "comma", "period", "slash", "backslash",
        ] {
            assert!(parse(key).is_some(), "failed to parse {key}");
            assert!(parse(&format!("ctrl+{key}")).is_some(), "failed to parse ctrl+{key}");
        }

        // Modifiers
        assert!(parse("ctrl+shift+alt+win+space").is_some());
        assert!(parse("super+j").is_some());
        assert!(parse("meta+k").is_some());

        // Single character symbols and numbers
        assert!(parse("ctrl+1").is_some());
        assert!(parse("alt+9").is_some());
        assert!(parse("ctrl+-").is_some());
        assert!(parse("ctrl+=").is_some());
    }

    #[test]
    fn from_egui_key_roundtrip() {
        let none_mods = egui::Modifiers::default();
        let ctrl_shift = egui::Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        let alt_mod = egui::Modifiers {
            alt: true,
            ..Default::default()
        };

        // Escape returns None (used to cancel recording)
        assert_eq!(from_egui_key(none_mods, egui::Key::Escape), None);
        assert_eq!(from_egui_key(ctrl_shift, egui::Key::Escape), None);

        // Modifier keys alone return None
        assert_eq!(from_egui_key(none_mods, egui::Key::ControlLeft), None);
        assert_eq!(from_egui_key(none_mods, egui::Key::ShiftRight), None);
        assert_eq!(from_egui_key(none_mods, egui::Key::AltLeft), None);

        // Round-trip tests: from_egui_key -> parse must be Some
        let cases = [
            (ctrl_shift, egui::Key::Space, "ctrl+shift+space"),
            (alt_mod, egui::Key::J, "alt+j"),
            (none_mods, egui::Key::F9, "f9"),
            (none_mods, egui::Key::A, "a"),
            (ctrl_shift, egui::Key::ArrowUp, "ctrl+shift+up"),
            (none_mods, egui::Key::Delete, "delete"),
            (none_mods, egui::Key::PageDown, "pagedown"),
            (alt_mod, egui::Key::Minus, "alt+minus"),
            (ctrl_shift, egui::Key::Semicolon, "ctrl+shift+semicolon"),
        ];

        for (mods, key, expected_spec) in cases {
            let spec = from_egui_key(mods, key);
            assert_eq!(spec.as_deref(), Some(expected_spec));
            assert!(
                parse(spec.as_ref().unwrap()).is_some(),
                "parse failed for round-trip: {}",
                spec.unwrap()
            );
        }
    }

    #[test]
    fn display_parts_formatting() {
        assert_eq!(
            display_parts("ctrl+shift+space"),
            vec!["Ctrl", "Shift", "Space"]
        );
        assert_eq!(display_parts("alt+j"), vec!["Alt", "J"]);
        assert_eq!(display_parts("f9"), vec!["F9"]);
        assert_eq!(display_parts("f12"), vec!["F12"]);
        assert_eq!(
            display_parts("win+alt+delete"),
            vec!["Win", "Alt", "Delete"]
        );
        assert_eq!(
            display_parts("ctrl+pageup"),
            vec!["Ctrl", "Page Up"]
        );
        assert_eq!(
            display_parts("ctrl+arrowup"),
            vec!["Ctrl", "Up"]
        );
        assert_eq!(display_parts("ctrl+minus"), vec!["Ctrl", "-"]);
    }
}
