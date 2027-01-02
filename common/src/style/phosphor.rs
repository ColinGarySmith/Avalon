//! Opaque COLORREF palettes. Foreground power applies after mixing, once per preset and level.
use super::{Pal, rgb};
use std::sync::LazyLock;

pub const NAMES: [&str; 6] = ["Amber Phosphor", "Green Phosphor", "Graphite", "Ice Blue", "Warm Grey", "Original"];
const THEMES: [[u32; 5]; 6] = [
    [0x100c06, 0xe5ac59, 0xcb8d36, 0xd89c42, 0x493011],
    [0x080f0b, 0x87c895, 0x65ab7b, 0x70b888, 0x183d29],
    [0x111111, 0xb7b7b7, 0x929292, 0xa0a0a0, 0x343434],
    [0x0b1117, 0xa1bbcf, 0x7fa8c5, 0x81a7c2, 0x20394a],
    [0x161411, 0xbdb5a7, 0xa39782, 0xb49a73, 0x3e362a],
    [0x101212, 0xafb6b5, 0x78998e, 0xb19b6c, 0x283b36],
];

pub struct Roles {
    pub palette: Pal,
    pub title: u32,
    pub toolbar: u32,
    pub address: u32,
    pub heading: u32,
    pub status: u32,
    pub folder: u32,
    pub outline: u32,
    pub capacity: u32,
}

fn color(hex: u32) -> u32 { rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8) }

fn derive(index: usize, power: u32) -> Roles {
    let [bg, ink, accent, folder, active] = THEMES[index].map(color);
    let blend = |end: u32, factor: u32| {
        let channel = |shift: u32| (((bg >> shift & 255) * (1000 - factor) + (end >> shift & 255) * factor + 500) / 1000) as u8;
        rgb(channel(0), channel(8), channel(16))
    };
    let lit = |v: u32| {
        let channel = |shift: u32| (((v >> shift & 255) * power + 50) / 100).min(255) as u8;
        rgb(channel(0), channel(8), channel(16))
    };
    let role = |original, end, factor| if index == 5 { color(original) } else { blend(end, factor) };
    Roles {
        palette: Pal {
            bg, active, text: lit(ink), accent: lit(accent), dim: lit(role(0x939e9c, ink, 820)),
            line: role(0x2b3130, ink, 180), hover: role(0x202625, ink, 90),
        },
        title: role(0x131515, ink, 26), toolbar: role(0x161918, ink, 40), address: role(0x101312, ink, 0),
        heading: lit(role(0xa3adab, ink, 910)), status: role(0x151717, ink, 35),
        folder: lit(folder), outline: lit(role(0x48655c, accent, 500)), capacity: lit(role(0x68877e, accent, 720)),
    }
}

pub fn parse_saved(text: &str) -> (usize, [u8; 6]) {
    let mut theme = 0;
    let mut levels = [100; 6];
    for (key,value) in text.lines().filter_map(|line| line.split_once('=')) {
        match key.trim() {
            "theme" => if let Some(i) = NAMES.iter().position(|name| name.eq_ignore_ascii_case(value.trim())) { theme = i; },
            "intensity" => for (level,value) in levels.iter_mut().zip(value.split(',')) {
                if let Ok(amount) = value.trim().parse::<u8>() { *level = amount.clamp(60, 120); }
            },
            _ => {}
        }
    }
    (theme,levels)
}

pub fn changed_message() -> u32 {
    static ID: LazyLock<u32> = LazyLock::new(|| unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(windows_sys::core::w!("Avalon.PhosphorChanged"))
    });
    *ID
}

pub fn get((index, level): (usize, u8)) -> &'static Roles {
    static TABLE: LazyLock<[[Roles; 61]; 6]> = LazyLock::new(|| {
        std::array::from_fn(|i| std::array::from_fn(|v| derive(i, v as u32 + 60)))
    });
    &TABLE[if index < THEMES.len() { index } else { 0 }][(level.clamp(60, 120) - 60) as usize]
}

#[cfg(test)]
#[test]
fn power_only_changes_ink_and_uses_the_unscaled_palette() {
    let amber = get((0, 100));
    assert_eq!(amber.palette.text, rgb(229, 172, 89));
    assert_eq!(amber.title, rgb(22, 16, 8));
    assert_eq!(get((0, 120)).palette.text, rgb(255, 206, 107));
    assert_eq!(get((0, 60)).palette.active, amber.palette.active);
    assert_eq!(get((5, 100)).heading, rgb(163, 173, 171));
}
