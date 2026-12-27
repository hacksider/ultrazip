# BETLOG file format

This is the on-disk format for UltraZip’s **.betlog** files. Format version 1 is the default. Version 2 is the optional Solid mode introduced in UltraZip 0.6.0. A CPU-only reader can restore archives made on a GPU. The archive contains the header, a directory and a sequence of data records. There is no padding, footer or external index. Unless explicitly noted, integers are unsigned and little-endian.

## Header

| Offset | Bytes | Meaning |
| ---: | ---: | --- |
| 0 | 8 | Magic bytes **42 45 54 4C 4F 47 1A** followed by revision **01** or **02** |
| 8 | 1 | Flags. **0** uses checksums, **1** requires a password, **3** requires a password and an external authenticator profile. |
| 9 | 1 | Window exponent from 6 through 9 for version 1 or 6 through 11 for version 2. |
| 10 | 2 | Reserved, zero |
| 12 | 16 | Random salt for encrypted archives, otherwise zero |
| 28 | 16 | Profile identifier for flags 3, otherwise zero |
| 44 | 4 | Stored directory size, including the checksum or authentication tag |

The reader rejects unknown versions, flags and window sizes. Window length in bytes is **65,536 × 2^exponent** for both versions. Divide that by the block size to obtain the maximum number of records in a window. Version 1 uses 64 KiB blocks and a window of 4 to 32 MiB. Version 2 uses 4 MiB blocks and a window of 4 to 128 MiB. The reader uses the value in the header even if local RAM availability differs.

## Directory

The directory starts with a 4-byte uncompressed length followed by one Zstandard frame. The checksum or authentication tag covers this representation. The length must equal the frame’s decoded size, at most 128 MiB. The decoded bytes start with a 4-byte entry count from 1 to 1,000,000. Each entry has these fields in order.

| Bytes | Field |
| ---: | --- |
| 1 | Type, 0 for regular file or 1 for directory |
| 8 | Uncompressed byte count, zero for a directory |
| 8 | Last modification in nanoseconds since the Unix epoch, all ones if unavailable |
| 4 | UTF-8 path length in bytes |
| variable | Relative UTF-8 path using forward slashes |

Directory entries consume no data. Concatenate the regular files in directory order to form one logical byte stream. Each block is full except possibly the last. A block may contain several files. Zero-length files and empty directories need no special data records. Sum all declared sizes with overflow checking before allocating or writing any output.

## Data records

For each block, read a 4-byte stored length and that many bytes. After any authenticated decryption, the bytes contain the encoded payload, a one-byte method, then the 8-byte XXH3-64 hash of the decoded block. The final expected block size follows from the directory. Reject truncated or trailing records, invalid layouts, incorrect decoded lengths and inconsistent hashes. Reset the reference table at each window boundary.

Version 1 permits all eight methods. Version 2 permits only **0, 1, 2 and 4** and uses a maximum Zstandard window of 4 MiB. Its header and integrity rules are otherwise identical. Earlier readers reject the new magic.

| Method | Payload and decoding |
| ---: | --- |
| 0 | Copy literal bytes. |
| 1 | Repeat one byte to the expected size. |
| 2 | Read a two-byte, zero-based index within the current window. It must refer to a preceding non-reference block of the same size and hash. Writers compare the full bytes before deduplicating. |
| 3 | Decode one raw LZ4 block with the expected output size. |
| 4 | Decode one Zstandard frame. |
| 5 | Decode a Zstandard frame and reverse the row transposition below. |
| 6 | Decode a Zstandard frame, keep the first byte and cumulatively add each following byte modulo 256. |
| 7 | Decode a Zstandard frame and reverse the decimal field transform below. |

Each compressed block is independently decodable apart from explicit method 2 references. The stored length includes 9 bytes for method and checksum and, when encrypted, a 16-byte tag. The reader limits the encoded payload to the larger of two bytes and the expected block length.

### Row transposition

The decoded frame begins with a four-byte row count and one byte of width per row. Writers split at line feeds, keeping the separator at the end of the row. A final row can lack a line feed. Widths are in the range 1 to 255 and must sum to the expected output size. The remaining bytes group rows by increasing width. Within each width group, bytes are in column order, with original row order retained within each column. Use the width list to reconstruct the original sequence of rows.

### Decimal fields

The decoded frame begins with a four-byte template length followed by template bytes. Every original non-digit byte remains literal. Each run of one to nine ASCII decimal digits becomes a single ASCII character from **1** to **9** giving its original width. Line feeds restart the field index at zero. Up to 32 fields per line are supported.

For each field index in ascending order, store four byte planes for its occurrences. The first plane contains the low byte of each value, then the next plane contains the second byte, and so on. Values are ZigZag-encoded signed differences from the preceding value at the same field index, initially zero. The prediction persists across lines but resets at block boundaries. Reconstruct decimal values in template order and pad with leading zeroes to the recorded width. Reject negative values, field overflows and inconsistent byte counts.

## Integrity and password protection

Plain archives append an eight-byte XXH3-64 directory checksum seeded with XXH3-64 of the 48-byte header. The hashes in the data records cover the original block bytes. These checks detect accidental corruption. For authenticated records, use password protection.

Encrypted archives derive a 32-byte key with [Argon2id version 1.3](https://www.rfc-editor.org/rfc/rfc9106.html), 65,536 KiB of memory, three passes, four lanes, the UTF-8 password and the 16-byte header salt. Flags 3 additionally require the separate 32-byte profile key as Argon2’s secret input. The Windows app uses [DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata) for local storage and verifies a [TOTP](https://datatracker.ietf.org/doc/html/rfc6238) code before using that key. The phone’s rolling code is never stored in the archive. See the [setup and recovery guide](README.md#optional-google-authenticator-support-on-windows) for operational limits.

The directory and each data record use [AES-256-GCM](https://docs.rs/aes-gcm/0.10.3/aes_gcm/) with the entire 48-byte header as associated data. The 12-byte nonce is four zero bytes followed by the record number as an eight-byte **big-endian** integer. The directory is record 0. Data records start at 1 and continue across windows. Append a full 16-byte tag to each ciphertext. The encrypted directory omits the plain directory checksum. Verify each tag before interpreting the contents. Every new archive needs a fresh cryptographically random salt, including when writing the same files again.

The header, approximate size, record lengths and any profile identifier remain public. Archives created with the same profile can be linked by that identifier. This custom format has no independent security audit.

## Compatibility checks

UltraZip’s **tests/betlog.rs** exercises the levels, file and window boundaries, partial extraction, malformed data, encryption and device interchange. **tests/auth.rs** checks provisioning and recovery with isolated Windows profiles. **tools/interoperability.py** compares the recovered tree and hashes after encrypted CPU-to-CUDA and CUDA-to-CPU jobs. To verify an archive without publishing any files, run **ultrazip test archive.betlog**, adding **-p** and **--authenticator** as appropriate.
