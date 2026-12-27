// The build script exports the 128 px frame of the Windows icon for egui.
pub const SIZE: usize = 128;

pub fn pixels() -> Vec<u8> {
    const RGBA: &[u8; SIZE * SIZE * 4] = include_bytes!(concat!(env!("OUT_DIR"), "/ultrazip.rgba"));
    RGBA.to_vec()
}
