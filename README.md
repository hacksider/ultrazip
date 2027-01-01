# UltraZip 1.4.1

<img align="right" src="assets/ultrazip.png" width="96" alt="UltraZip droplet with a white infinity loop">

UltraZip is a native Rust desktop app and command-line tool for Windows x64. Create, browse, test and extract 20 archive and compression formats without installing 7-Zip or WinRAR. Both interfaces use the same engine, including multithreaded compression, optional CUDA acceleration and password protection for ZIP, RAR, 7z and BETLOG.

[Windows releases](https://github.com/hacksider/ultrazip/releases) · [Build an installer](https://github.com/hacksider/ultrazip/actions/workflows/windows.yml) · [Right-click menu](#right-click-in-file-explorer) · [Formats](#formats) · [Benchmarks](#ultrazip-vs-7-zip-and-winrar) · [Command line](#command-line) · [BETLOG](#betlog)

<a id="benchmarks"></a>

## UltraZip vs 7-Zip and WinRAR

All three apps used **one 200 MB folder** with video, photos, audio, PDFs, text, code and data. Each app created ZIPs with and without AES-256 encryption, then extracted archives from all three writers. We gave the four tasks equal weight.

![Average time per task and plain ZIP size for one 200 MB folder. UltraZip 0.72 seconds and 143.6 MB, 7-Zip 1.25 seconds and 141.3 MB, WinRAR 2.01 seconds and 142.6 MB.](docs/benchmark-200mb.png)

- **UltraZip** finished all four ZIP tasks fastest on this PC. Choose it for speed or to create ZIP, RAR, 7z and BETLOG backups in one app.
- **7-Zip** made the smallest ZIP. Its 7z archive was also the smallest in the [separate format test](docs/benchmark-native.png).
- **WinRAR** placed second for ZIP size. Its RAR archive was within 2% of the 7z size and took less time to create.

All 108 timed ZIP restores matched the source files. The test includes startup and disk access. WinRAR ZIP launches its Windows app, which adds startup time. Results can change with different files, settings or hardware.

[Full timings and method](BENCHMARKS.md#one-200-mb-folder) · [7z vs BETLOG vs RAR](docs/benchmark-native.png) · [Raw ZIP results](benchmarks/mixed-zip.csv) · [CPU vs CUDA](BENCHMARKS.md#cpu-cuda-and-password-protection)

## Why choose BETLOG?

Use **.betlog** for backups you’ll restore with UltraZip. **Balanced** recognizes duplicate blocks, repeated log fields and numeric data. **Solid + Fast** can find matches across files, which can speed up backups of a whole folder. Try **Solid + Best** if you have more time and want a smaller backup.

A password protects filenames and contents. You can also require a [Google Authenticator code](#optional-google-authenticator-support-on-windows) and a local key. Keep your recovery key separately. Verify the backup or restore selected files without unpacking everything.

Recipients need UltraZip to open BETLOG. Choose **ZIP** for sharing across apps. For compact long-term storage, compare **7z** on your files. See [speed and size by format](BENCHMARKS.md#overall-comparison).

## Desktop

Run the Windows **-setup.exe** to install UltraZip for your account. It adds a Start menu entry and offers a desktop shortcut. You can remove it from Installed apps. For a portable copy, extract the ZIP and open **ultrazip-desktop.exe**. The standard packages are unsigned and leave PATH unchanged.

To make UltraZip your default archive app, click the **Settings** gear in either toolbar and choose **Choose defaults in Windows**. In [Windows Default apps](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-default-apps-settings), find UltraZip if needed and confirm each extension you want it to open. The installer offers 23 extensions including **.zip**, **.rar**, **.7z** and **.betlog**. Windows uses the final extension for compound names such as **.tar.gz**. For a portable copy, use **Copy app path**, search for an extension in Default apps and browse to **ultrazip-desktop.exe**.

The installer registers the [infinity droplet](assets/ultrazip.png) as the [Windows Explorer file icon](https://learn.microsoft.com/en-us/windows/win32/shell/how-to-assign-a-custom-icon-to-a-file-type) for **.betlog** and adds UltraZip to **Open with**. If the extension has no handler, double-clicking opens the archive in UltraZip. An existing app choice or custom icon takes precedence. To switch an existing association, select UltraZip as the default from **Open with**. Uninstall removes UltraZip’s registration and preserves later changes. The portable build makes no file associations. Both bundles include **assets/ultrazip.ico**.

Download the **-guide.betlog** sample from the release, then double-click it or drop it on UltraZip. Select **Test** to verify it or **Extract all** to read the guides and browse the logo, screenshots and benchmark CSVs. The sample needs no password.

The compact window opens at 820 × 488 and resizes down to 704 × 400. The toolbar changes with **Create** and **Extract**. Resize the window to see more files while the output path and action button stay below the list.

UltraZip follows the Windows app mode and accent color. Change either in **Settings → Personalization → Colors** while UltraZip is open. Buttons and selections use a lighter or darker shade of the accent when needed for contrast. If the accent is unavailable, UltraZip uses purple.

<a href="docs/create.png"><img src="docs/create.png" width="49%" alt="UltraZip Create in light mode with BETLOG selected"></a>
<a href="docs/extract.png"><img src="docs/extract.png" width="49%" alt="UltraZip Extract in dark mode showing the folders and files in a BETLOG backup"></a>

- **Create** — Add files and folders, choose a format and level, check the suggested output, and select **Create archive**. Enter a password twice to encrypt ZIP, RAR, 7z or BETLOG.
- **Split into volumes** — In **Create**, choose **RAR** and set the maximum size of each part to **100 MB**, **500 MB**, **1 GB**, **2 GB**, **4 GB** or **Custom**. The default is **Off**. With splitting enabled, saving as `backup.rar` produces `backup.part1.rar`, `backup.part2.rar` and so on. If the compressed data fits in one part, you get just `backup.part1.rar`. Keep the parts together and open the first one to browse, test or extract the set.
- **Extract** — Drop an archive onto the window or press **Ctrl+O**. Enter the password once to unlock it. UltraZip keeps the password in memory for browsing, testing and extraction until you clear the archive, open another archive, switch to Create or close the app. If a file needs a different password, UltraZip prompts again. If filenames are public, UltraZip checks an encrypted file in memory before showing the list. Explorer’s **Extract here** goes straight to extraction. Press **Enter** to continue or **Esc** to cancel. Choose **Unlock** to try opening again.
- **Browse folders** — The list shows only the current folder’s immediate contents. Double-click a folder or click its right arrow to open it. Use the up arrow or **Backspace** to return to its parent. Changing folders clears the filter and selection.
- **Choose files** — Click a row or its checkbox, or drag a selection box from empty space below or to the right of the filenames. Hold near the top or bottom to scroll. Hold **Ctrl** to add to the selection or press **Esc** to cancel. **Select all** or **Ctrl+A** checks all matching items in the current folder, including rows off screen. **Deselect** clears the selection.
- **Extract files** — **Extract selected** includes everything inside checked folders. With nothing checked, **Extract all** restores the contents of the current folder. Filtering clears hidden checks and **Extract visible** restores only matching items.
- **Find extracted files** — Windows File Explorer opens the destination and selects the extracted items. Choose **Show in folder** to select them again. UltraZip never opens an extracted file automatically.
- **Passwords** — Right-click a password field and choose **Paste** or **Select all**. While editing text, **Ctrl+A** selects the text in that field.
- **Test** decodes and checks the archive without creating output files. After creating an archive, **Show folder** opens its destination.
- **Track progress** in the bottom bar, or use **Cancel** to stop a running job. The droplet marks .betlog files in both views. A small lock on the droplet means that entry is encrypted inside the open archive.

Dropping one recognized archive into an empty window opens it. To put an existing archive inside another one, use **Add files**. **Extract to** defaults to the folder containing the archive. UltraZip places the items in the current view directly in the destination, keeping the contents of any folders you extract.

### Drag to a folder

- **From UltraZip to Explorer** — Drag the Create or Extract button onto a folder icon or empty space in an open File Explorer folder. Dragging a Create row compresses the whole input list. In Extract, drag a filename or icon. Dragging a checked item extracts the whole checked group. Dragging an unchecked item extracts just that entry. Press **Esc** to cancel the drag.
- **Check the destination** — A preview follows your pointer outside the window. It shows the action and the filename or item count. Hold over a folder until you see **✓ Drop in** and the folder name. If you see **Can't drop here**, move to a folder or empty space in the folder view. Dropping creates a copy and leaves the originals in place.
- **From Explorer to UltraZip** — After adding inputs or opening an archive, drop one folder on **Save as** or **Extract to** to change the destination. Drop it directly on the action button to start there. In Create, dropping folders on the file list still adds them as inputs.
- **Between Explorer folders** — With the Explorer menu installed, drag with the **right mouse button**, release over the destination and choose **UltraZip**. Pick a format to compress, or drag one archive and choose **Extract here**. **Add to archive…** and **Extract files…** let you review settings first.

Dragging **clip.mp4** from inside **Videos** extracts **clip.mp4**. Dragging **Videos** keeps that folder and its contents. UltraZip numbers conflicting names and leaves existing files and folders in place.

### Right-click in File Explorer

Leave **Add UltraZip to the File Explorer right-click menu** checked in Setup. Right-click a file, folder or selection and open **UltraZip**. On Windows 11, the [first right-click menu](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer) shows the UltraZip submenu with a [signed installer](#windows-packages) or, for local builds, when Developer Mode is already enabled during setup. You can also open **Show more options** or press **Shift+F10**. The portable build leaves Explorer unchanged.

| Menu command | What happens |
| --- | --- |
| **Add to archive…** | Opens Create with your selection and BETLOG ready. Choose the output name, format, preset, Solid mode or password before starting. This also works for putting an existing archive inside another. |
| **Add to "tests.betlog"**, **.zip**, **.rar** or **.7z** | Immediately compresses your selection beside the originals at Balanced settings without a password. A single folder supplies its name. Multiple files use their parent folder’s name. |
| **Extract files…** | Opens a single archive to choose entries, supply credentials, test it or edit the destination. |
| **Extract here** | Extracts the archive’s top-level items directly into the current folder. For protected archives, enter the password when prompted to continue extraction. |

The last two actions appear for one recognized archive. Start a split RAR with the first volume. UltraZip adds a number to an existing destination name to avoid overwriting it. Work runs in the desktop app with progress and cancellation. To disable these commands, run Setup again and clear the menu checkbox, or uninstall UltraZip.

You can also select hundreds of files at once. When the names would exceed the Windows command-line limit, Explorer passes the selection through a temporary file handle. The desktop app reads the names in order and skips duplicates. Windows removes the temporary list when the handles close.

## Formats

| Archive or stream | Create, list, test and extract | Password support |
| --- | --- | --- |
| BETLOG | UltraZip’s own .betlog format, with parallel blocks, duplicate detection and specialized encodings for logs and numbers. | AES-256-GCM protects names and data. Optional local Authenticator profile. |
| RAR | Writes single and multipart RAR 5 archives. Reads modern and legacy RAR, including solid archives and split sets opened from the first part. | Encrypts names and data |
| ZIP | Deflate with ZIP64 for large entries. Reads ZIP-based containers such as JAR, APK, EPUB and CBZ. | Writes AES-256. Reads AES and traditional ZipCrypto. ZIP names stay visible. |
| 7z | LZMA2 with independent groups | Encrypts names and data |
| Windows cabinet | .cab with MSZIP. Also reads uncompressed and LZX cabinets. | None |
| TAR | .tar, .tar.gz, .tar.bz2, .tar.xz, .tar.zst, .tar.lz4, .tar.br, .tar.lzma | None |
| Single files | .gz, .bz2, .xz, .zst, .lz4, .br (Brotli), .lzma | None |

The reader also recognizes .tgz, .tbz, .tbz2, .txz, .tlz, .tzst, .zstd, .tar.zstd, .cbr and .zipx extensions. Actual codec support determines whether an individual file can be decoded. Use the compound .tar.* extension to unpack a compressed TAR in one step. A single-file stream restores the archive name without the compression suffix. Its size might be unknown until decoded. Large gzip and bzip2 outputs use concatenated members, which require a reader that supports multiple members.

## Command line

Run these examples from PowerShell in the portable folder. Substitute your paths.

~~~powershell
.\ultrazip.exe info
.\ultrazip.exe create backup.betlog .\Projects -p
.\ultrazip.exe create sources.betlog .\Projects --solid --level best
.\ultrazip.exe extract backup.betlog -o .\ProjectsCopy -p
.\ultrazip.exe create backup.rar .\Photos .\Notes -p
.\ultrazip.exe create transfer.rar .\Photos --split 500MB
.\ultrazip.exe extract transfer.part1.rar -o .\PhotosCopy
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
- **--split** applies to RAR creation. Both the command and the **Custom** field accept whole numbers in B, KB, MB, GB, KiB, MiB or GiB. Without a unit, the size is in MB. For example, **100MB** caps each part at 100,000,000 bytes. The minimum is 64 KiB and the maximum is 4,096 parts. The command prints each part’s path.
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
3. With **Authenticator on**, set the archive password and create the backup. Supply the password and current code when opening it. The desktop app reuses the password for the open archive and still asks for the current code when testing or extracting. The code changes every 30 seconds. Keep both clocks in sync. The verifier accepts one adjacent time step on either side.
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

- Extraction writes to a temporary directory on the destination drive. It publishes the result after decoding and verification. Failed operations and cooperative cancellation clean up the staging area. A forced termination or power failure can leave temporary files.
- Absolute paths, parent traversal, Windows device names, alternate data streams, unsafe links and case-insensitive name collisions are rejected. Source trees must use ordinary files and directories with Unicode names. Filesystem links, Windows reparse points, special files, permissions, ownership and extended attributes are outside the portable backup model.
- Regular-file modification times are restored when available, subject to each format’s precision and time zone conventions. A standalone compressed stream carries no directory tree.
- Test verifies the checksums provided by each format. Raw Brotli and LZMA streams lack an end-to-end checksum. Successful decoding alone cannot guarantee the original bytes for those formats.
- Limits include 1,000,000 entries, 512 path components and a default 1 TiB expanded data ceiling. Use **--max-bytes** for a smaller limit. The declared archive size is checked even for partial selections. Check available disk space first. Limits are not a sandbox for hostile files.
- RAR sets must be together with their original volume names. Recovery/repair, updating existing archives in place, and split 7z or ZIP archives are unsupported.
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

For distribution with the Windows 11 first-level menu, use the Windows SDK and an existing trusted code-signing certificate in the current user’s Personal store. Run **python tools/package.py --installer --sign-certificate THUMBPRINT** with that certificate’s 40-digit thumbprint. The script signs and verifies the app, CLI, Explorer DLL, [identity package](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps) and setup EXE. Setup registers the identity only when the Explorer task is selected on Windows 11. If registration fails, **Show more options** still works. Disabling the menu or uninstalling removes the identity registered for that installation.

The default GitHub build is unsigned. When Windows 11 [Developer Mode](https://learn.microsoft.com/en-us/windows/apps/dev-tools/winapp-cli/security) is already on, unsigned Setup can register the Explorer extension for the current user from **ExplorerMenu/AppxManifest.xml**. Setup never changes Developer Mode or certificate trust. If Explorer has cached the previous menu, sign out and back in to refresh it.

**python tools/package.py --installer --check-menu** also compiles the signed installer branch in a temporary folder, checks the package manifest against the desktop app and runs the SDK’s package checks. These tests do not sign or register either identity.

Start a new app at **0.1.0**. Give each commit its own version. Run **python tools/version.py feature** or **python tools/version.py patch**, then **python tools/version.py check --against HEAD** before committing. The feature digit rolls from 9 to 0 and increments the major number. Feature releases reset the patch number.

### GitHub builds

Open **Actions → Windows installer → Run workflow** to build on demand. Once the build passes, use the download link in the run summary or open **Artifacts**. Extract the downloaded ZIP to get the installer. Leave **Publish** unchecked for a build without a public release. To publish an eligible release, run on the default branch with **Publish** checked.

The [workflow](https://github.com/hacksider/ultrazip/blob/main/.github/workflows/windows.yml) checks first-parent application versions on pushes to main. [GitHub Actions](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule) is scheduled to check every 24 hours at **23:45 Manila time** (15:45 UTC). It compares the latest version on the default branch with published versions. A newer version gets a tagged release after formatting, Clippy, tests and installer verification pass. The release includes the setup EXE, portable ZIP, sample BETLOG guide and SHA-256 checksums.

The scheduled job skips the build if the version is unchanged or a release has already been published in the current 24-hour window. Each window begins at 23:45, so a build finishing after midnight still belongs to the previous evening. Changes after the cutoff carry over to the next run. GitHub can delay scheduled starts. The workflow creates no commits. It needs GitHub Actions enabled and write access to repository contents for the publish job.

Run **python tools/test_release.py** to test versioning and the daily release rules. After committing, run **python tools/release.py** locally to validate the full app history without publishing.

## License

UltraZip is licensed under the [Apache License 2.0](LICENSE). Third-party components retain their own licenses. The Windows installer and portable ZIP include their notices in **THIRD_PARTY.txt**.
