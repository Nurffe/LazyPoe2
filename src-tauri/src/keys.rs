//! Windows virtual-key codes used by the shortcut and copy code, so callers don't import them
//! from the `windows` crate (which doesn't exist on other platforms).

pub const LBUTTON: u16 = 0x01;
pub const RBUTTON: u16 = 0x02;
pub const RETURN: u16 = 0x0D;
pub const SHIFT: u16 = 0x10;
pub const CONTROL: u16 = 0x11;
pub const MENU: u16 = 0x12;
pub const C: u16 = 0x43;
pub const V: u16 = 0x56;