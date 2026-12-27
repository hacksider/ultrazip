# UltraZip 0.8.0

<img align="right" src="assets/ultrazip.png" width="96" alt="UltraZip droplet with a white infinity loop">

UltraZip is a native Rust desktop app and command-line tool for Windows x64. Create, browse, test and extract 20 archive and compression formats without installing 7-Zip or WinRAR. Both interfaces use the same engine, including multithreaded compression, optional CUDA acceleration and password protection for ZIP, RAR, 7z and BETLOG.

[Windows releases](https://github.com/hacksider/ultrazip/releases) · [Build an installer](https://github.com/hacksider/ultrazip/actions/workflows/windows.yml) · [Right-click menu](#right-click-in-file-explorer) · [Formats](#formats) · [Benchmarks](#benchmarks) · [Command line](#command-line) · [BETLOG](#betlog)

## Why choose BETLOG?

Use **.betlog** for fast, repeatable backups when you have UltraZip on the computers that will restore them. The best setting depends on what you store.

- **Logs and structured data** — Start with **Balanced**. It looks for repeated fields, columns of numbers and duplicate blocks. On the [64-file mix](#benchmarks), it created an archive in 88 ms compared with 437 ms for 7-Zip ZIP. That’s **397.1% higher compression throughput** and a **17.2% smaller archive**. Extraction throughput was 14.4% lower.
- **Folders of varied files** — Try **Solid + Fast**. It can use matches across files in 4 MiB blocks. On [Silesia](#real-files-from-silesia), it compressed **392.4% faster** and extracted **462.6% faster** than 7-Zip ZIP on Fast. It used 4.4% more space. Solid Best shrank the result from 69.94 MiB to 52.32 MiB with a longer wait.
- **Private backups** — A password protects both filenames and contents. You can also require a code from [Google Authenticator](#optional-google-authenticator-support-on-windows) and a local key. Save the recovery key separately. You can verify a backup or restore selected files without unpacking everything to disk.

BETLOG archives need UltraZip to open. Choose **ZIP** for sharing with people who use other tools. If storage space matters most, compare **7z** on your own files. The default 7-Zip 7z preset made the smallest Silesia archive in these tests.

## Desktop

Run the Windows **-setup.exe** to install UltraZip for your account. It adds a Start menu entry and offers a desktop shortcut. You can remove it from Installed apps. For a portable copy, extract the ZIP and open **ultrazip-desktop.exe**. Both packages are unsigned and leave PATH unchanged.

The installer registers the [infinity droplet](assets/ultrazip.png) as the [Windows Explorer file icon](https://learn.microsoft.com/en-us/windows/win32/shell/how-to-assign-a-custom-icon-to-a-file-type) for **.betlog** and adds UltraZip to **Open with**. If the extension has no handler, double-clicking opens the archive in UltraZip. An existing app choice or custom icon takes precedence. To switch an existing association, select UltraZip as the default from **Open with**. Uninstall removes UltraZip’s registration and preserves later changes. The portable build makes no file associations. Both bundles include **assets/ultrazip.ico**.

Download the **-guide.betlog** sample from the release, then double-click it or drop it on UltraZip. Select **Test** to verify it or **Extract all** to read the guides and browse the logo, screenshots and benchmark CSVs. The sample needs no password.

<a href="docs/create.png"><img src="docs/create.png" width="49%" alt="UltraZip Create with BETLOG selected and the infinity droplet beside it"></a>
<a href="docs/extract.png"><img src="docs/extract.png" width="49%" alt="UltraZip showing the folders and files in a BETLOG backup"></a>

- **Create** — Add files and folders, choose a format and level, check the suggested output, and select **Create archive**. Enter a password twice to encrypt ZIP, RAR, 7z or BETLOG.
- **Extract** — Drop an archive onto the window or press **Ctrl+O**. For encrypted names, enter the password and press Enter. For encrypted contents, enter the password before testing or extracting.
- **Choose files** — Filter the list and check files or folders to extract only those entries. With nothing checked, **Extract all** restores the whole archive. Filtering alone never changes the selection.
- **Test** decodes and checks the archive without creating output files. **Show folder** opens the destination after a successful operation.
- **Track progress** in the bottom bar, or use **Cancel** to stop a running job. The droplet marks .betlog files in both views. A small lock on the droplet means that entry is encrypted inside the open archive.

Dropping one recognized archive into an empty window opens it. To put an existing archive inside another one, use **Add files**. Outputs must be new files or folders. The folder picker for extraction selects the parent of a new folder. The destination field is editable.

### Right-click in File Explorer

Leave **Add UltraZip to the File Explorer right-click menu** checked in Setup. Right-click a file, folder or selection and open **UltraZip**. On Windows 11, use **Show more options** or press **Shift+F10** to see the [classic menu](https://blogs.windows.com/blog/2021/07/19/extending-the-context-menu-and-share-dialog-in-windows-11/). The portable build leaves Explorer unchanged.

| Menu command | What happens |
| --- | --- |
| **Add to archive…** | Opens Create with your selection and BETLOG ready. Choose the output name, format, preset, Solid mode or password before starting. This also works for putting an existing archive inside another. |
| **Add to "tests.betlog"**, **.zip**, **.rar** or **.7z** | Immediately compresses your selection beside the originals at Balanced settings without a password. A single folder supplies its name. Multiple files use their parent folder’s name. |
| **Extract files…** | Opens a single archive to choose entries, supply credentials, test it or edit the destination. |
| **Extract to "tests\\"** | Extracts the archive to a new sibling folder. Protected archives wait for you to unlock them and select **Extract all**. |

The last two actions appear for one recognized archive. Start a split RAR with the first volume. UltraZip adds a number to an existing destination name to avoid overwriting it. Work runs in the desktop app with progress and cancellation. To disable these commands, run Setup again and clear the menu checkbox, or uninstall UltraZip.

## Formats

| Archive or stream | Create, list, test and extract | Password support |
| --- | --- | --- |
| BETLOG | UltraZip’s own .betlog format, with parallel blocks, duplicate detection and specialized encodings for logs and numbers. | AES-256-GCM protects names and data. Optional local Authenticator profile. |
| RAR | Writes RAR 5. Reads modern and legacy RAR, including solid archives and split sets opened from the first part. | Encrypts names and data |
| ZIP | Deflate with ZIP64 for large entries. Reads ZIP-based containers such as JAR, APK, EPUB and CBZ. | Writes AES-256. Reads AES and traditional ZipCrypto. ZIP names stay visible. |
| 7z | LZMA2 with independent groups | Encrypts names and data |
| Windows cabinet | .cab with MSZIP. Also reads uncompressed and LZX cabinets. | None |
| TAR | .tar, .tar.gz, .tar.bz2, .tar.xz, .tar.zst, .tar.lz4, .tar.br, .tar.lzma | None |
| Single files | .gz, .bz2, .xz, .zst, .lz4, .br (Brotli), .lzma | None |

The reader also recognizes .tgz, .tbz, .tbz2, .txz, .tlz, .tzst, .zstd, .tar.zstd, .cbr and .zipx extensions. Actual codec support determines whether an individual file can be decoded. Use the compound .tar.* extension to unpack a compressed TAR in one step. A single-file stream restores the archive name without the compression suffix. Its size might be unknown until decoded. Large gzip and bzip2 outputs use concatenated members, which require a reader that supports multiple members.

## Benchmarks

### UltraZip vs 7-Zip and WinRAR

The archive charts compare each result with **7-Zip’s ZIP** on the same data and preset. Speed percentages compare MiB/s. For example, +100% means twice the throughput and half the elapsed time. A negative size percentage means a smaller archive. The CPU and GPU chart uses the matching CPU result as its baseline.

**BETLOG Balanced** created the smallest default archive in the shortest time on a 64-file mix of random bytes, patterned binary data, HTTP logs and JSON. **UltraZip ZIP** compressed this input 4.16× as fast as 7-Zip’s ZIP. 7-Zip’s ZIP file was 0.58 MiB smaller. UltraZip’s 7z reader restored its own archive faster than BETLOG restored the same files.

Each tool used its defaults to compress **64 MiB** and extracted its own output. [7-Zip lists RAR as unpack-only](https://www.7-zip.org/), so the RAR writer comparison uses WinRAR.

![Compression and extraction throughput and archive sizes for 64 mixed files. BETLOG had the fastest creation and smallest output.](docs/benchmark.png)

<details>
<summary>Mixed files at default settings with timings in milliseconds</summary>

| Program and format | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| UltraZip BETLOG | 87.9 | 728.3 | 336.0 | 190.5 | 17.46 |
| UltraZip BETLOG Solid | 93.4 | 685.4 | 276.8 | 231.2 | 20.17 |
| UltraZip RAR | 378.9 | 168.9 | 319.9 | 200.1 | 20.48 |
| WinRAR RAR | 921.2 | 69.5 | 437.6 | 146.2 | 19.38 |
| UltraZip ZIP | 104.9 | 610.0 | 261.4 | 244.8 | 21.66 |
| 7-Zip ZIP | 436.9 | 146.5 | 287.5 | 222.6 | 21.08 |
| UltraZip 7z | 651.4 | 98.3 | 240.3 | 266.3 | 19.00 |
| 7-Zip 7z | 10354.6 | 6.2 | 353.6 | 181.0 | 18.07 |
| UltraZip TAR.ZST | 141.2 | 453.1 | 287.4 | 222.7 | 20.37 |
| UltraZip TAR.LZ4 | 115.7 | 553.2 | 293.3 | 218.2 | 28.12 |

</details>

Fastest creation on this input came from **BETLOG Solid Fast** at 65.5 ms for a 20.35 MiB archive. **BETLOG Best** gave the smallest result at 17.31 MiB in 508.4 ms. For Fast 7z, 7-Zip restored its own output sooner than UltraZip did, 190 ms versus 283 ms. See [all presets and identical-archive reader tests](BENCHMARKS.md) for details.

### Real files from Silesia

The [Silesia corpus](https://mattmahoney.net/dc/silesia.html) contains 202.12 MiB of text, software, images and other data. **BETLOG Solid Fast** recorded the shortest creation and extraction times of the presets tested here. Its 69.94 MiB result was 13.55 MiB larger than 7-Zip’s Fast 7z file. For the smallest archive, 7-Zip’s default 7z preset won at 47.30 MiB.

![Silesia Fast presets. BETLOG Solid had the fastest compression and extraction, and 7-Zip 7z made the smallest archive.](docs/benchmark-silesia.png)

<details>
<summary>Fast and default settings for Silesia with timings in milliseconds</summary>

| Program and format | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| UltraZip BETLOG Fast | 152.5 | 1325.4 | 158.2 | 1278.0 | 74.97 |
| UltraZip BETLOG Solid Fast | 150.2 | 1345.7 | 153.3 | 1318.7 | 69.94 |
| 7-Zip ZIP Fast | 739.5 | 273.3 | 862.3 | 234.4 | 67.00 |
| 7-Zip 7z Fast | 914.9 | 220.9 | 263.5 | 767.0 | 56.39 |
| UltraZip BETLOG Balanced | 200.4 | 1008.4 | 196.1 | 1030.5 | 71.05 |
| UltraZip BETLOG Solid Balanced | 649.5 | 311.2 | 173.4 | 1165.6 | 60.31 |
| 7-Zip ZIP Default | 3999.7 | 50.5 | 821.3 | 246.1 | 62.60 |
| 7-Zip 7z Default | 29044.3 | 7.0 | 963.0 | 209.9 | 47.30 |
| UltraZip TAR.LZ4 Balanced | 190.8 | 1059.1 | 187.1 | 1080.1 | 99.26 |

</details>

[Compare all default settings](docs/benchmark-defaults.png). UltraZip’s TAR.LZ4 finished ahead of regular BETLOG Balanced on both operations here. Its archive was 28.21 MiB larger. [All Silesia results](BENCHMARKS.md#silesia-corpus)

### CPU and RTX 5090 with and without a password

A single 256 MiB mixed file was compressed and restored using regular BETLOG Balanced. The password timings include key derivation, encryption and authenticated decryption.

![BETLOG with and without passwords. CPU-only finished sooner than forced CPU plus CUDA on this computer.](docs/benchmark-devices.png)

<details>
<summary>BETLOG Balanced with and without a password with timings in milliseconds</summary>

| BETLOG | Protection | Device | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Balanced | Plain | CPU | 250.6 | 1021.5 | 230.0 | 1113.2 | 69.83 |
| Balanced | Plain | CPU + CUDA | 430.6 | 594.5 | 398.8 | 641.9 | 76.91 |
| Balanced | Password | CPU | 299.1 | 855.9 | 307.3 | 833.1 | 69.90 |
| Balanced | Password | CPU + CUDA | 469.7 | 545.0 | 474.1 | 540.0 | 76.98 |

</details>

CPU-only finished first in each comparison. Forcing CUDA adds initialization and transfers and uses LZ4 on the GPU portion. The CPU performs encryption in either mode. Auto selected CPU for this workload. [More hardware results](BENCHMARKS.md#cpu-cuda-and-password-protection)

### Test conditions

UltraZip 0.7.4, 7-Zip 26.02 x64 and WinRAR’s RAR 7.20 beta 3 ran on Windows 11 with a Core i7-13700K, 24 logical processors, 96 GiB of RAM and an RTX 5090. Values are medians of three timed command-line runs, including startup and disk I/O with normal filesystem caching. Every extraction passed SHA-256 verification outside the timer. MiB/s uses uncompressed bytes. Each preset makes different tradeoffs and no format wins every test.

Run **python tools/benchmark.py** after a release build for the first table or **python tools/benchmark_suite.py** to write a set of CSVs. See [test data and instructions](BENCHMARKS.md#repeat-the-tests) for Silesia and previous-version comparisons.

## Command line

Run these examples from PowerShell in the portable folder. Substitute your paths.

~~~powershell
.\ultrazip.exe info
.\ultrazip.exe create backup.betlog .\Projects -p
.\ultrazip.exe create sources.betlog .\Projects --solid --level best
.\ultrazip.exe extract backup.betlog -o .\ProjectsCopy -p
.\ultrazip.exe create backup.rar .\Photos .\Notes -p
.\ultrazip.exe list backup.rar -p
.\ultrazip.exe test backup.rar -p
.\ultrazip.exe extract backup.rar -o .\Restored -p
.\ultrazip.exe extract backup.rar -o .\Selected --include "Photos/trip.jpg" --include Notes -p
.\ultrazip.exe create share.zip .\Documents --level fast
.\ultrazip.exe create compact.7z .\Documents --level best
.\ultrazip.exe create backup.tar.zst .\Projects -j 8
.\ultrazip.exe create data.tar.lz4 .\Data --device cuda
.\ultrazip.exe extract download.zip --max-bytes 10737418240
~~~

- Commands have short aliases **a**, **l**, **t**, and **x**. Use **--help** on a command for its options.
- **-p** prompts without echo. **--password-stdin** reads one line from a pipe, plus a second line for the code when using **--authenticator**. There is no argument for a literal password or code. Use the original password to decrypt. UltraZip cannot recover a forgotten password.
- **--include** accepts exact, case-sensitive paths from **list**, including explicit directory entries. Directories include their descendants. Some codecs must still decode other entries to reach the selected data.
- **--level** accepts **fast**, **balanced** (default), and **best**. These are effort presets. The smallest result depends on the data. TAR stores files. CAB and LZ4 each use a fixed setting.
- The command returns a nonzero status on failure. An asterisk in a listing marks encrypted contents. Listing visible metadata does not verify a password.

## BETLOG

Choose **.betlog** when you control both ends of a backup. Only UltraZip currently reads this format. Keep a working copy of the app and test your backups. Use ZIP or another standard format for sharing with other tools. The [BETLOG format guide](BETLOG.md) documents both revisions, their encodings and integrity checks.

The default uses format version 1. **Solid mode** in the desktop or **--solid** during creation opts into version 2 and **requires UltraZip 0.6.0 or later to open**. It groups files into 4 MiB blocks so a larger Zstandard dictionary can find repetitions across file boundaries. Try it for source trees, books and mixed backups. The regular mode often wins on numeric logs or identical small blocks. Both support passwords, Authenticator, selective extraction and integrity tests. Readers detect the revision automatically.

Solid mode runs on the CPU. Fast and Balanced use Zstandard levels 1 and 5. Best uses level 19 on Windows with at least 8 GiB free and at least 256 MiB free per worker. Otherwise it uses level 10. The deeper search can take several times longer for a smaller archive. The memory window is 4 to 128 MiB, with larger windows available on Windows when both worker count and free RAM allow. A forced CUDA setting with Solid mode is rejected. Run **ultrazip info** for current window sizes.

### Regular BETLOG

- **Fast** uses LZ4 for short and highly repetitive blocks. For less repetitive input the CPU uses Zstandard level 1 to reduce the amount written to disk. CUDA uses LZ4 on the blocks it processes.
- **Balanced** combines Zstandard with reversible transforms for numeric fields and repeated columns. When a transform achieves less than 8:1 compression, Balanced also tries the original byte order and keeps the smaller result.
- **Best** spends more time searching for matches and compares additional encodings, including byte deltas. All three presets let files share blocks so small files can compress together. Raw storage avoids expanding incompressible payloads, though headers and checksums still take space.
- The engine divides data into 64 KiB blocks, detects repeated blocks by byte comparison, and compresses and verifies blocks in parallel. Creation uses 4 to 32 MiB of input per batch based on available Windows RAM. Up to two batches overlap reading, processing and writing. Temporary buffers, workers, metadata and key derivation require additional memory. Extraction reads the original window size and writes independent files concurrently. Selected extraction still verifies all blocks.
- **--device cpu** works on every supported PC. **--device cuda** shares compression and decompression between the CPU and an NVIDIA GPU for eligible LZ4 blocks. Files can move between CPU and CUDA machines. Transfers and driver startup can outweigh any gain. Device choice can change compressed size.
- **Auto** considers CUDA for Fast creation and LZ4-heavy decoding with at most four workers and at least 1 GiB of data. It times the first CPU batch. On a sufficiently slow job it tries a hybrid batch, then continues with CUDA only if the measured speedup can cover startup. Balanced and Best creation use the CPU in Auto mode to preserve their encodings.
- Without a password, XXH3 checksums detect accidental corruption. With a password, [Argon2id](https://www.rfc-editor.org/rfc/rfc9106.html) derives a per-archive key using a fresh random salt, 64 MiB, three passes and four lanes. [AES-256-GCM](https://docs.rs/aes-gcm/0.10.3/aes_gcm/) authenticates the directory, header and numbered blocks. Encryption and decryption run in parallel on the CPU with AES hardware acceleration where available. The GPU handles compression work only. Encrypted archives still reveal approximate size and block lengths.

### Optional Google Authenticator support on Windows

1. Choose **BETLOG** in Create and select **Authenticator…** beside Password. Choose **Set up Authenticator**. Pair Google Authenticator or another [TOTP app](https://datatracker.ietf.org/doc/html/rfc6238) using the QR code or manual setup key.
2. **Save the separate recovery key offline** before confirming the six-digit code. It is shown once. Anyone holding it can restore the profile, including the phone setup key. Keep it separate from the password and archive. If you copy it, consider clipboard history and syncing.
3. With **Authenticator on**, set the archive password and create the backup. Supply the password and current code when opening, testing or extracting it. The code changes every 30 seconds. Keep both clocks in sync. The verifier accepts one adjacent time step on either side.
4. On another PC or after losing your phone, select **Authenticator → Restore from a recovery key**, enter the recovery key, pair a phone if necessary and verify its code. Restoring makes that profile the default for new archives. Earlier profiles remain available for existing archives.

~~~powershell
.\ultrazip.exe auth setup
.\ultrazip.exe auth status
.\ultrazip.exe create private.betlog .\Documents -p --authenticator
.\ultrazip.exe list private.betlog -p --authenticator
.\ultrazip.exe test private.betlog -p --authenticator
.\ultrazip.exe extract private.betlog -o .\Restored -p --authenticator
.\ultrazip.exe auth restore
~~~

Run setup or restore in a private interactive terminal. The setup key appears in the terminal. A profile stores a random 32-byte secret and a separate TOTP seed in **%LOCALAPPDATA%\UltraZip\Keys**, protected by [Windows DPAPI](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata). Uninstall leaves profiles in place. A public profile ID in the archive selects the matching key. The code gates the app’s local access to the secret, which Argon2id uses alongside your password. This works offline. It cannot defend against software controlling your Windows account, and a code can be used again during its validity window. The archive alone lacks the extra key. Losing the profile or phone without a recovery key can permanently lock you out, even with the password. The recovery key cannot replace a lost password.

## Hardware and codec settings

The engine detects the logical CPU count. **-j** sets the worker budget. Individual codecs may use fewer workers or their own I/O and helper threads. ZIP uses parallel compression groups and independent file readers. RAR uses the Rust [rars](https://docs.rs/rars/0.13.6/rars/) encoder and decoder, with the expensive filter search reserved for Best. 7z, XZ and Zstandard limit concurrent memory-heavy work. Use **TAR.ZST** for fast general backups and **ZIP** for wide compatibility.

On Windows, ZIP and 7z check free memory before preparing several larger files at once. With enough RAM they can buffer compressed output for files up to 64 MiB per worker. Bigger files stream directly to the archive. 7z assigns spare encoding threads to the largest parallel jobs first. Memory pressure reduces concurrency. A smaller **-j** value can help on a busy PC or on short jobs where adding threads costs more time than it saves.

**LZ4** overlaps input reads with compression for jobs of at least 64 MiB. The encoder reuses two 32 MiB input buffers and one output buffer. Both CPU and GPU produce standard independent LZ4 blocks, which any compatible CPU reader can decode.

**CUDA for .lz4 and .tar.lz4 creation** is optional. Auto uses the CPU for more than four workers or less than 256 MiB of input. On other jobs, if the first CPU batch takes at least 12 ms to compress, Auto times that same data on CUDA. It switches for the remaining batches only if the estimate covers startup, the trial and data transfers. Auto falls back to CPU if a device operation fails. Explicit CUDA reports an error if unavailable.

## Extraction and limits

- Extraction writes into a temporary sibling directory. It publishes the result after decoding and verification. Failed operations and cooperative cancellation clean up the staging area. A forced termination or power failure can leave temporary files.
- Absolute paths, parent traversal, Windows device names, alternate data streams, unsafe links and case-insensitive name collisions are rejected. Source trees must use ordinary files and directories with Unicode names. Filesystem links, Windows reparse points, special files, permissions, ownership and extended attributes are outside the portable backup model.
- Regular-file modification times are restored when available, subject to each format’s precision and time zone conventions. A standalone compressed stream carries no directory tree.
- Test verifies the checksums provided by each format. Raw Brotli and LZMA streams lack an end-to-end checksum. Successful decoding alone cannot guarantee the original bytes for those formats.
- Limits include 1,000,000 entries, 512 path components and a default 1 TiB expanded data ceiling. Use **--max-bytes** for a smaller limit. The declared archive size is checked even for partial selections. Check available disk space first. Limits are not a sandbox for hostile files.
- RAR sets must be together with their original volume names. Writing split archives, recovery/repair, updating existing archives in place, and split 7z or ZIP archives are unsupported.
- CAB uses a fixed MSZIP setting and stores file paths only. Creation rejects empty folders, paths over 255 UTF-8 bytes, more than 65,533 files, and cabinets of 2 GiB or larger. Split cabinets and Quantum compression are unsupported.

## Build and verify

The repository pins Rust 1.98.1. Windows builds require the MSVC C++ build tools and Windows SDK. The Windows binaries link the C runtime statically. Builds include the LZ4 CUDA kernels as PTX for compute capability 7.5 or later. A matching NVIDIA driver is required at runtime only for GPU processing. The compiler uses the checked-in PTX when the kernel source matches its recorded hash. To recompile it locally, set **ULTRAZIP_REBUILD_PTX=1** and put **nvcc** on PATH.

~~~powershell
cargo build --release --locked
cargo run --release --locked
cargo run --release --locked --bin ultrazip -- info
cargo build --release --locked --no-default-features -p ultrazip
cargo test --release --locked --workspace
cargo clippy --release --locked --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
~~~

The default build creates **target/release/ultrazip-desktop.exe**, **target/release/ultrazip.exe** and the native Windows **ultrazip_explorer.dll**. The no-default-features command builds the CPU-only CLI. The Explorer extension passes file paths to the desktop process. It never opens or decompresses archives inside Explorer.

For independent compatibility checks, install Python 3.10+, WinRAR and 7-Zip, then run **python tools/interoperability.py**. It also checks Windows MakeCab, the LZ4 and Zstandard commands, Python Brotli and CUDA when available. The reference tools receive a public test password only.

### Windows packages

Use **python tools/package.py** for the portable ZIP and sample BETLOG guide. The script extracts and checks every file in the guide. With Inno Setup 6 installed, **python tools/package.py --installer** also builds the Windows installer and verifies installation, file hashes, the installed CLI and removal in temporary directories. It checks Windows Shell icon and open-command registration using disposable extensions, including existing and reassigned defaults. The tests activate the installed Explorer DLL, switch the menu off and on during upgrades and verify cleanup using isolated registry keys. Results in **dist/** include a SHA-256 checksum file. The package names and Windows resources follow the Cargo version.

Start a new app at **0.1.0**. Give each commit its own version. Run **python tools/version.py feature** or **python tools/version.py patch**, then **python tools/version.py check --against HEAD** before committing. The feature digit rolls from 9 to 0 and increments the major number. Feature releases reset the patch number.

### GitHub builds

Open **Actions → Windows installer → Run workflow** to build on demand. Once the build passes, use the download link in the run summary or open **Artifacts**. Extract the downloaded ZIP to get the installer. Leave **Publish** unchecked for a build without a public release. To publish an eligible release, run on the default branch with **Publish** checked.

The [workflow](https://github.com/hacksider/ultrazip/blob/main/.github/workflows/windows.yml) checks first-parent application versions on pushes to main. [GitHub Actions](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule) is scheduled to check every 24 hours at **23:45 Manila time** (15:45 UTC). It compares the latest version on the default branch with published versions. A newer version gets a tagged release after formatting, Clippy, tests and installer verification pass. The release includes the setup EXE, portable ZIP, sample BETLOG guide and SHA-256 checksums.

The scheduled job skips the build if the version is unchanged or a release has already been published in the current 24-hour window. Each window begins at 23:45, so a build finishing after midnight still belongs to the previous evening. Changes after the cutoff carry over to the next run. GitHub can delay scheduled starts. The workflow creates no commits. It needs GitHub Actions enabled and write access to repository contents for the publish job.

Run **python tools/test_release.py** to test versioning and the daily release rules. After committing, run **python tools/release.py** locally to validate the full app history without publishing.
