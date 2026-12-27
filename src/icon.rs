// The desktop window and Windows executable share the same small Z mark.
pub const SIZE: usize = 64;

pub fn pixels() -> Vec<u8> {
    let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut color = [0u32; 4];
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let y = y as f32 + (sy as f32 + 0.5) / 4.0;
                    let dx = ((x - 32.).abs() - 16.).max(0.);
                    let dy = ((y - 32.).abs() - 16.).max(0.);
                    if dx * dx + dy * dy > 256. {
                        continue;
                    }
                    let u = x + 0.23 * (y - 32.);
                    let mark = (15.0..49.0).contains(&u)
                        && (15.0..49.0).contains(&y)
                        && (y < 23.5 || y >= 40.5 || (58.0..70.0).contains(&(u + y)));
                    let rgb = if mark {
                        [255, 255, 255]
                    } else {
                        [129 - y as u32, 91 - y as u32 / 2, 255 - y as u32 / 3]
                    };
                    for i in 0..3 {
                        color[i] += rgb[i];
                    }
                    color[3] += 1;
                }
            }
            for i in 0..3 {
                rgba.push((color[i] / color[3].max(1)) as u8);
            }
            rgba.push((color[3] * 255 / 16) as u8);
        }
    }
    rgba
}
