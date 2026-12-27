use super::*;
use anyhow::bail;
use std::cell::RefCell;

pub const STORE: u8 = 0;
pub const RUN: u8 = 1;
pub const REPEAT: u8 = 2;
pub const LZ4: u8 = 3;
const ZSTD: u8 = 4;
const COLUMNS: u8 = 5;
const DELTA: u8 = 6;
const NUMBERS: u8 = 7;

// Avoid allocating and initializing a new Zstandard context for each
// independent 64 KiB block. Rayon's workers live for a single archive job.
thread_local! {
    static ENCODERS: RefCell<Vec<(i32, zstd::bulk::Compressor<'static>)>> = const { RefCell::new(Vec::new()) };
    static DECODER: RefCell<Option<zstd::bulk::Decompressor<'static>>> = const { RefCell::new(None) };
}

fn zstd_encode(bytes: &[u8], level: i32) -> io::Result<Vec<u8>> {
    ENCODERS.with_borrow_mut(|slots| {
        if let Some((_, encoder)) = slots.iter_mut().find(|(effort, _)| *effort == level) {
            return encoder.compress(bytes);
        }
        let mut encoder = zstd::bulk::Compressor::new(level)?;
        let data = encoder.compress(bytes)?;
        slots.push((level, encoder));
        Ok(data)
    })
}

fn zstd_decode(bytes: &[u8], limit: usize) -> io::Result<Vec<u8>> {
    DECODER.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(zstd::bulk::Decompressor::new()?);
        }
        // Parallel workers can see the short final block before a full one.
        let decoder = slot.as_mut().unwrap();
        decoder.window_log_max(if limit > 256 * 1024 { 22 } else { 18 })?;
        decoder.decompress(bytes, limit)
    })
}

pub fn copy_payload(bytes: &[u8]) -> Vec<u8> {
    // Leave space for method ID, XXH3 hash and a possible AES-GCM tag.
    let mut data = Vec::with_capacity(bytes.len() + 25);
    data.extend_from_slice(bytes);
    data
}

// Sample repeated pairs before attempting dictionary compression. The
// decision only changes the encoding, never which bytes are preserved.
fn likely_random(raw: &[u8]) -> bool {
    if raw.len() < 4096 {
        return false;
    }
    let mut bits = [0_u64; 256];
    let mut hits = 0;
    for start in [0, raw.len() / 3, raw.len() * 2 / 3] {
        for pair in raw[start..start + 512].as_chunks::<2>().0 {
            let value = u16::from_le_bytes([pair[0], pair[1]]) as usize;
            let entry = &mut bits[(value >> 6) & 255];
            let mask = 1_u64 << (value & 63);
            hits += usize::from(*entry & mask != 0);
            *entry |= mask;
        }
    }
    hits < 55
}

// Line-oriented transform. A length sequence keeps the original order.
// Equal-width rows are grouped and transposed, so dates, field names and
// numeric columns are adjacent. No assumptions about text encoding.
fn columns(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() < 1024 || !raw[..512].contains(&b'\n') {
        return None;
    }
    let mut counts = [0_usize; 256];
    let mut widths = Vec::with_capacity(raw.len() / 32);
    for line in raw.split_inclusive(|&b| b == b'\n') {
        let len = u8::try_from(line.len()).ok()?;
        widths.push(len);
        counts[len as usize] += 1;
    }
    if widths.len() > raw.len() / 8 || counts.iter().max().copied()? < 32 {
        return None;
    }
    let mut positions = starts(&counts);
    let mut result = Vec::with_capacity(4 + widths.len() + raw.len());
    result.extend((widths.len() as u32).to_le_bytes());
    result.extend_from_slice(&widths);
    let base = result.len();
    result.resize(base + raw.len(), 0);
    let mut src = raw;
    for width in widths {
        let w = width as usize;
        let pos = &mut positions[w];
        for (i, &value) in src[..w].iter().enumerate() {
            result[base + *pos + i * counts[w]] = value;
        }
        *pos += 1;
        src = &src[w..];
    }
    Some(result)
}

fn starts(counts: &[usize; 256]) -> [usize; 256] {
    let mut next = 0;
    std::array::from_fn(|w| {
        let start = next;
        next += w * counts[w];
        start
    })
}

fn rows(input: &[u8], n: usize) -> Result<Vec<u8>> {
    ensure!(input.len() >= 4, "Missing column header");
    let count = u32::from_le_bytes(input[..4].try_into()?) as usize;
    ensure!(
        count <= n && input.len() == 4 + count + n,
        "Invalid column count"
    );
    let (widths, data) = input[4..].split_at(count);
    let mut counts = [0_usize; 256];
    let mut total = 0;
    for &w in widths {
        ensure!(w != 0, "Invalid row width");
        counts[w as usize] += 1;
        total += w as usize;
    }
    ensure!(total == n, "Invalid column layout");
    let mut positions = starts(&counts);
    let mut result = Vec::with_capacity(n);
    for &width in widths {
        let w = width as usize;
        let pos = &mut positions[w];
        for i in 0..w {
            result.push(data[*pos + i * counts[w]]);
        }
        *pos += 1;
    }
    Ok(result)
}

pub fn solid_method(kind: u8) -> bool {
    matches!(kind, STORE | RUN | REPEAT | ZSTD)
}

// Zstandard's deeper match search retains a larger context on each
// worker. Choose once per job so threads can keep reusing those contexts.
pub fn solid_effort(level: Level, workers: usize, free_mib: Option<u64>) -> i32 {
    let high_memory = free_mib.is_some_and(|free| free >= 8192 && free / 256 >= workers as u64);
    match level {
        Level::Fast => 1,
        Level::Balanced => 5,
        Level::Best if high_memory => 19,
        Level::Best => 10,
    }
}

// Larger groups can find matches that cross 64 KiB boundaries. Do not
// classify a whole group using only a few samples of a heterogeneous file.
pub fn solid(raw: &[u8], effort: i32) -> Result<(u8, Vec<u8>)> {
    if raw.iter().all(|&b| b == raw[0]) {
        return Ok((RUN, vec![raw[0]]));
    }
    let packed = zstd_encode(raw, effort)?;
    if packed.len() < raw.len() {
        Ok((ZSTD, packed))
    } else {
        Ok((STORE, copy_payload(raw)))
    }
}

pub fn encode(raw: &[u8], level: Level) -> Result<(u8, Vec<u8>)> {
    if raw.iter().all(|&b| b == raw[0]) {
        return Ok((RUN, vec![raw[0]]));
    }
    if raw.len() < 16 || (level != Level::Best && likely_random(raw)) {
        return Ok((STORE, copy_payload(raw)));
    }
    let mut best = (STORE, Vec::new());
    let mut offer = |kind, data: Vec<u8>| {
        if data.len() < raw.len() && (best.0 == STORE || data.len() < best.1.len()) {
            best = (kind, data);
        }
    };
    if level == Level::Fast {
        // An exact repetition near the start is cheap to copy with LZ4.
        // For less regular blocks, reducing output traffic with level 1
        // Zstandard can also shorten the time to write the archive.
        if raw.len() < 4096 || raw[1..1024].windows(32).any(|w| w == &raw[..32]) {
            offer(LZ4, lz4_flex::block::compress(raw));
        } else {
            offer(ZSTD, zstd_encode(raw, 1)?);
        }
    } else {
        // Spend extra search work on the original data. The alternative
        // encodings already cluster similar values before compression.
        let (original, transformed) = if level == Level::Best {
            (14, 10)
        } else {
            (2, 1)
        };
        // Sparse numbers in prose rarely predict well. Keep the common
        // logging case cheap and give the original byte stream a chance
        // whenever a transform did not already achieve at least 8:1.
        let numeric = level == Level::Best
            || raw
                .iter()
                .take(512)
                .filter(|b| b.is_ascii_digit())
                .take(24)
                .count()
                == 24;
        let mut compact = false;
        let mut fields = false;
        if numeric && let Some(data) = numbers::encode(raw) {
            let encoded = zstd_encode(&data, transformed)?;
            compact = encoded.len() * 8 <= raw.len();
            fields = true;
            offer(NUMBERS, encoded);
        }
        if (!fields || level == Level::Best)
            && let Some(data) = columns(raw)
        {
            let encoded = zstd_encode(&data, transformed)?;
            compact = encoded.len() * 8 <= raw.len();
            offer(COLUMNS, encoded);
        }
        if !compact || level == Level::Best {
            offer(ZSTD, zstd_encode(raw, original)?);
        }
        if level == Level::Best {
            let delta: Vec<_> = raw
                .iter()
                .enumerate()
                .map(|(i, &b)| {
                    if i == 0 {
                        b
                    } else {
                        b.wrapping_sub(raw[i - 1])
                    }
                })
                .collect();
            offer(DELTA, zstd_encode(&delta, transformed)?);
            offer(LZ4, lz4_flex::block::compress(raw));
        }
    }
    if best.0 == STORE {
        best.1 = copy_payload(raw);
    }
    Ok(best)
}

pub fn decode(kind: u8, data: &[u8], n: usize) -> Result<Vec<u8>> {
    let decoded = match kind {
        STORE if data.len() == n => data.to_vec(),
        RUN if data.len() == 1 => vec![data[0]; n],
        LZ4 if data.len() < n => lz4_flex::block::decompress(data, n)?,
        ZSTD | DELTA | COLUMNS | NUMBERS => {
            let limit = match kind {
                NUMBERS => n * 3 + 8,
                COLUMNS => n * 2 + 4,
                _ => n,
            };
            let mut result = zstd_decode(data, limit)?;
            if kind == COLUMNS {
                return rows(&result, n);
            }
            if kind == NUMBERS {
                return numbers::decode(&result, n);
            }
            if kind == DELTA {
                for i in 1..result.len() {
                    result[i] = result[i].wrapping_add(result[i - 1]);
                }
            }
            result
        }
        _ => bail!("Invalid BETLOG block"),
    };
    ensure!(decoded.len() == n, "Incorrect BETLOG block length");
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_switches_encoders_without_changing_file_format() {
        let repeated = b"summer".repeat(8000);
        let lines: Vec<_> = (0..1200)
            .flat_map(|i| format!("{i:04} GET /assets/{i:04}/details 200\n").into_bytes())
            .collect();
        for (input, method) in [(repeated, LZ4), (lines, ZSTD)] {
            let (kind, packed) = encode(&input, Level::Fast).unwrap();
            assert_eq!(kind, method);
            assert!(decode(kind, &packed, input.len()).unwrap() == input);
        }
    }

    #[test]
    fn solid_best_respects_memory_and_thread_count() {
        assert_eq!(solid_effort(Level::Fast, 16, Some(16384)), 1);
        assert_eq!(solid_effort(Level::Balanced, 8, Some(8192)), 5);
        assert_eq!(solid_effort(Level::Best, 4, None), 10);
        assert_eq!(solid_effort(Level::Best, 4, Some(2048)), 10);
        assert_eq!(solid_effort(Level::Best, 64, Some(8192)), 10);
        assert_eq!(solid_effort(Level::Best, 24, Some(8192)), 19);
        let input = b"keep this format readable on older machines".repeat(1000);
        for effort in [10, 19] {
            let (kind, data) = solid(&input, effort).unwrap();
            assert_eq!(kind, ZSTD);
            assert!(decode(kind, &data, input.len()).unwrap() == input);
        }
    }

    #[test]
    fn balanced_can_decline_an_unhelpful_column_transform() {
        // Equal-width rows made of repeated words. A dictionary can copy
        // entire words when the original byte order is preserved.
        let mut raw = Vec::new();
        let mut seed = 17_u32;
        for _ in 0..500 {
            for _ in 0..12 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let word = (seed >> 24) as u8;
                for i in 0..8 {
                    raw.push(b'a' + word.rotate_left(i) % 26);
                }
                raw.push(b' ');
            }
            raw.push(b'\n');
        }
        let original = zstd_encode(&raw, 2).unwrap();
        let packed = zstd_encode(&columns(&raw).unwrap(), 1).unwrap();
        assert!(packed.len() > original.len() && packed.len() * 8 > raw.len());
        let (kind, bytes) = encode(&raw, Level::Balanced).unwrap();
        assert_eq!(kind, ZSTD);
        assert_eq!(bytes.len(), original.len());
        assert!(decode(kind, &bytes, raw.len()).unwrap() == raw);
    }

    #[test]
    fn variable_rows_keep_order_and_binary_bytes() {
        let records = b"\x80item=1234\none\n\xfffield=another\n".repeat(100);
        let mut packed = columns(&records).unwrap();
        assert_eq!(rows(&packed, records.len()).unwrap(), records);
        packed[4] = 0;
        assert!(rows(&packed, records.len()).is_err());
    }
}
