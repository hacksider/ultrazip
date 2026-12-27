use super::*;

const FIELDS: usize = 32;

// Keep punctuation and replace each decimal field by a one-byte width.
// Subsequent rows predict each field from the previous value in that column.
// Split the signed residuals into byte planes so repetitive high bytes and
// unpredictable low bytes use separate stretches of the Zstandard stream.
pub fn encode(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() < 1024 || !raw[..512].contains(&b'\n') {
        return None;
    }
    let mut values: [Vec<u32>; FIELDS] = std::array::from_fn(|_| Vec::new());
    let mut prev = [0_i32; FIELDS];
    let mut result = Vec::with_capacity(raw.len());
    result.extend([0; 4]);
    let (mut i, mut col) = (0, 0);
    while i < raw.len() {
        let b = raw[i];
        i += 1;
        if !b.is_ascii_digit() {
            result.push(b);
            if b == b'\n' {
                col = 0;
            }
            continue;
        }
        if col >= FIELDS {
            return None;
        }
        let mut value = (b - b'0') as i32;
        let start = i;
        while i < raw.len() && raw[i].is_ascii_digit() {
            if i - start == 8 {
                return None;
            }
            value = value * 10 + i32::from(raw[i] - b'0');
            i += 1;
        }
        result.push(b'1' + (i - start) as u8);
        let diff = value - prev[col];
        values[col].push(((diff << 1) ^ (diff >> 31)) as u32);
        prev[col] = value;
        col += 1;
    }
    if values[0].len() < 32 {
        return None;
    }
    let size = (result.len() - 4) as u32;
    result[..4].copy_from_slice(&size.to_le_bytes());
    for values in values {
        for shift in [0, 8, 16, 24] {
            result.extend(values.iter().map(|x| (x >> shift) as u8));
        }
    }
    Some(result)
}

pub fn decode(input: &[u8], n: usize) -> Result<Vec<u8>> {
    ensure!(input.len() >= 4, "Missing number layout");
    let len = u32::from_le_bytes(input[..4].try_into()?) as usize;
    ensure!(len <= n && input.len() >= len + 4, "Invalid layout length");
    let (text, values) = input[4..].split_at(len);
    let mut counts = [0; FIELDS];
    let mut col = 0;
    let mut total = len;
    for &b in text {
        if b == b'\n' {
            col = 0;
        }
        if b.is_ascii_digit() {
            ensure!(col < FIELDS && b != b'0', "Invalid field width");
            counts[col] += 1;
            total += usize::from(b - b'1');
            col += 1;
        }
    }
    ensure!(
        total == n && 4 * counts.iter().sum::<usize>() == values.len(),
        "Invalid field sizes"
    );
    let mut offsets = [0; FIELDS];
    for i in 1..FIELDS {
        offsets[i] = offsets[i - 1] + counts[i - 1] * 4;
    }
    let mut result = Vec::with_capacity(n);
    let mut prev = [0_i32; FIELDS];
    col = 0;
    for &b in text {
        if !b.is_ascii_digit() {
            result.push(b);
            if b == b'\n' {
                col = 0;
            }
            continue;
        }
        let encoded = u32::from_le_bytes(std::array::from_fn(|i| {
            values[offsets[col] + i * counts[col]]
        }));
        offsets[col] += 1;
        let diff = ((encoded >> 1) as i32) ^ -((encoded & 1) as i32);
        let mut value = prev[col]
            .checked_add(diff)
            .filter(|v| *v >= 0)
            .context("Invalid predicted value")?;
        prev[col] = value;
        let width = (b - b'0') as usize;
        let start = result.len();
        result.resize(start + width, 0);
        for d in result[start..].iter_mut().rev() {
            *d = b'0' + (value % 10) as u8;
            value /= 10;
        }
        ensure!(value == 0, "Value exceeds decimal width");
        col += 1;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fields_and_leading_zeroes() {
        let data = b"a-00001234=9,5050\nz=0000,999999999\n0\n".repeat(90);
        let encoded = encode(&data).unwrap();
        assert_eq!(decode(&encoded, data.len()).unwrap(), data);
        assert!(decode(&encoded[..encoded.len() - 1], data.len()).is_err());
        assert!(encode(&b"1234567890\n".repeat(130)).is_none());
    }
}
