use enigo::Key;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChoice {
    pub name: String,
    pub key: Key,
}

impl KeyChoice {
    pub fn new(name: impl Into<String>, key: Key) -> Self {
        Self {
            name: name.into(),
            key,
        }
    }

    /// Windows virtual-key code used by the background input mode.
    pub fn virtual_key(&self) -> Option<u32> {
        let virtual_key = match self.key {
            Key::Other(virtual_key) => virtual_key,
            Key::Space => 0x20,
            Key::Return => 0x0D,
            Key::Escape => 0x1B,
            Key::Tab => 0x09,
            Key::Backspace => 0x08,
            Key::Shift => 0x10,
            Key::Control => 0x11,
            Key::Alt => 0x12,
            Key::UpArrow => 0x26,
            Key::DownArrow => 0x28,
            Key::LeftArrow => 0x25,
            Key::RightArrow => 0x27,
            Key::Insert => 0x2D,
            Key::Delete => 0x2E,
            Key::Home => 0x24,
            Key::End => 0x23,
            Key::PageUp => 0x21,
            Key::PageDown => 0x22,
            Key::F1 => 0x70,
            Key::F2 => 0x71,
            Key::F3 => 0x72,
            Key::F4 => 0x73,
            Key::F5 => 0x74,
            Key::F6 => 0x75,
            Key::F7 => 0x76,
            Key::F8 => 0x77,
            Key::F9 => 0x78,
            Key::F10 => 0x79,
            Key::F11 => 0x7A,
            Key::F12 => 0x7B,
            _ => return None,
        };

        Some(virtual_key)
    }
}

pub fn parse_key(input: &str) -> Result<KeyChoice, String> {
    let normalized = input.trim().to_lowercase();

    if normalized.chars().count() == 1 {
        let character = normalized.chars().next().unwrap();
        if character.is_ascii_alphanumeric() {
            let virtual_key = character.to_ascii_uppercase() as u32;
            return Ok(KeyChoice::new(
                character.to_string(),
                Key::Other(virtual_key),
            ));
        }
    }

    if let Some(number) = normalized
        .strip_prefix('f')
        .and_then(|value| value.parse::<u8>().ok())
    {
        let key = match number {
            1 => Some(Key::F1),
            2 => Some(Key::F2),
            3 => Some(Key::F3),
            4 => Some(Key::F4),
            5 => Some(Key::F5),
            6 => Some(Key::F6),
            7 => Some(Key::F7),
            8 => Some(Key::F8),
            9 => Some(Key::F9),
            10 => Some(Key::F10),
            11 => Some(Key::F11),
            12 => Some(Key::F12),
            _ => None,
        };
        if let Some(key) = key {
            return Ok(KeyChoice::new(normalized, key));
        }
    }

    let (name, key) = match normalized.as_str() {
        "space" | "пробел" => ("space", Key::Space),
        "enter" | "return" | "ввод" => ("enter", Key::Return),
        "escape" | "esc" => ("escape", Key::Escape),
        "tab" => ("tab", Key::Tab),
        "backspace" => ("backspace", Key::Backspace),
        "shift" => ("shift", Key::Shift),
        "ctrl" | "control" => ("ctrl", Key::Control),
        "alt" => ("alt", Key::Alt),
        "up" | "uparrow" => ("up", Key::UpArrow),
        "down" | "downarrow" => ("down", Key::DownArrow),
        "left" | "leftarrow" => ("left", Key::LeftArrow),
        "right" | "rightarrow" => ("right", Key::RightArrow),
        "insert" | "ins" => ("insert", Key::Insert),
        "delete" | "del" => ("delete", Key::Delete),
        "home" => ("home", Key::Home),
        "end" => ("end", Key::End),
        "pageup" => ("pageup", Key::PageUp),
        "pagedown" => ("pagedown", Key::PageDown),
        "capslock" => ("capslock", Key::Other(0x14)),
        "numlock" => ("numlock", Key::Other(0x90)),
        "scrolllock" => ("scrolllock", Key::Other(0x91)),
        "printscreen" | "prtsc" => ("printscreen", Key::Other(0x2C)),
        "pause" => ("pause", Key::Other(0x13)),
        "menu" | "apps" => ("menu", Key::Other(0x5D)),
        "num0" => ("num0", Key::Other(0x60)),
        "num1" => ("num1", Key::Other(0x61)),
        "num2" => ("num2", Key::Other(0x62)),
        "num3" => ("num3", Key::Other(0x63)),
        "num4" => ("num4", Key::Other(0x64)),
        "num5" => ("num5", Key::Other(0x65)),
        "num6" => ("num6", Key::Other(0x66)),
        "num7" => ("num7", Key::Other(0x67)),
        "num8" => ("num8", Key::Other(0x68)),
        "num9" => ("num9", Key::Other(0x69)),
        "numadd" => ("numadd", Key::Other(0x6B)),
        "numsub" => ("numsub", Key::Other(0x6D)),
        "nummul" => ("nummul", Key::Other(0x6A)),
        "numdiv" => ("numdiv", Key::Other(0x6F)),
        "numdot" => ("numdot", Key::Other(0x6E)),
        "-" => ("-", Key::Other(0xBD)),
        "=" => ("=", Key::Other(0xBB)),
        "[" => ("[", Key::Other(0xDB)),
        "]" => ("]", Key::Other(0xDD)),
        "\\" => ("\\", Key::Other(0xDC)),
        ";" => (";", Key::Other(0xBA)),
        "'" => ("'", Key::Other(0xDE)),
        "," => (",", Key::Other(0xBC)),
        "." => (".", Key::Other(0xBE)),
        "/" => ("/", Key::Other(0xBF)),
        "`" => ("`", Key::Other(0xC0)),
        _ => {
            return Err(format!(
                "Неизвестная клавиша \"{input}\". Примеры: space, w, e, enter, up, f1."
            ));
        }
    };

    Ok(KeyChoice::new(name, key))
}
