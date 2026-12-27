# UltraZip performance on Windows

The test executables used provisional version labels 1.0.0 and 1.0.1. Their source revisions are now numbered 0.1.0 and 0.1.1. The tables preserve the original measurements and executable labels.

These measurements compare complete archive jobs on one PC. The fastest result depends on the input, compression preset and whether you are creating or extracting. Time and archive size are shown together because the tools make different speed and size tradeoffs.

## Create an archive from 64 files

Each source file is 1 MiB. UltraZip uses Balanced and the other programs use their defaults. WinRAR’s console program creates the RAR reference because [7-Zip lists RAR as unpack-only](https://www.7-zip.org/).

| Format | UltraZip time | Other tool | Other time | UltraZip size | Other size |
| --- | --- | --- | --- | --- | --- |
| RAR | 0.261 s | WinRAR | 0.753 s | 20.48 MiB | 19.38 MiB |
| ZIP | 0.084 s | 7-Zip | 0.414 s | 21.66 MiB | 21.08 MiB |
| 7z | 0.613 s | 7-Zip | 10.319 s | 19.00 MiB | 18.07 MiB |

UltraZip uses Deflate level 5 for ZIP, LZMA2 preset 3 in independent 4 MiB groups for 7z, and RAR 5 level 2 without an exhaustive filter search. Independent 7z groups let more CPU cores work at once and restrict how far the decoder needs to go to reach a selected file. A large solid block can instead find repeated content across more files.

### Fast presets

UltraZip uses Fast, 7-Zip uses **-mx=1 -mmt=on**, and WinRAR uses **-m1**. Different preset numbers and names cannot guarantee equal compression ratios.

| Format | UltraZip time | Other tool | Other time | UltraZip size | Other size |
| --- | --- | --- | --- | --- | --- |
| RAR | 0.247 s | WinRAR | 0.466 s | 20.10 MiB | 21.37 MiB |
| ZIP | 0.068 s | 7-Zip | 0.125 s | 27.72 MiB | 21.98 MiB |
| 7z | 0.369 s | 7-Zip | 0.350 s | 19.38 MiB | 19.05 MiB |

### One 64 MiB file

The same bytes are concatenated in order. The tools use their default settings. This layout removes the opportunity to compress different ZIP entries at the same time.

| Format | UltraZip time | Other tool | Other time | UltraZip size | Other size |
| --- | --- | --- | --- | --- | --- |
| RAR | 0.352 s | WinRAR | 1.051 s | 20.48 MiB | 18.97 MiB |
| ZIP | 0.445 s | 7-Zip | 4.250 s | 21.72 MiB | 21.19 MiB |
| 7z | 0.624 s | 7-Zip | 10.081 s | 18.99 MiB | 18.07 MiB |

## Extract the same archives

Each row times all applicable readers against the exact same archive from the 64-file default run. The timing includes creating the output directory and writing to disk. A dash means the reader was outside this comparison.

| Format | Archive created by | UltraZip | 7-Zip | WinRAR |
| --- | --- | --- | --- | --- |
| RAR | WinRAR | 0.291 s | 0.202 s | 0.433 s |
| RAR | UltraZip | 0.298 s | 0.246 s | 0.383 s |
| ZIP | 7-Zip | 0.275 s | 0.324 s | — |
| ZIP | UltraZip | 0.261 s | 0.269 s | — |
| 7z | 7-Zip | 0.379 s | 0.367 s | — |
| 7z | UltraZip | 0.254 s | 0.323 s | — |

## Scaling with CPU workers

These are UltraZip Balanced creation jobs on the 64-file input. The one-worker run uses **-j 1**. Auto detects 24 logical processors. A worker budget controls compression work and does not bind threads to particular cores. Codecs may use fewer workers and I/O may overlap compression.

| Format | 1 worker | Auto | Speedup | Auto size |
| --- | --- | --- | --- | --- |
| RAR | 1.145 s | 0.261 s | 4.38× | 20.48 MiB |
| ZIP | 0.576 s | 0.084 s | 6.88× | 21.66 MiB |
| 7z | 5.304 s | 0.613 s | 8.65× | 19.00 MiB |
| TAR.ZST | 0.130 s | 0.129 s | 1.01× | 20.37 MiB |
| TAR.LZ4 | 0.123 s | 0.120 s | 1.02× | 28.12 MiB |

## CPU and CUDA for LZ4

One file of 1,024.52 MiB contains 16 copies of the mixed input packed as TAR. The test includes program startup, driver initialization, host/device transfers, checksums and output writes. The older executable came from the initial UltraZip 1.0.0 build from the source now at **3c2b85c**. The test alternates execution order between rounds.

| Device | Version | Time | Speed | Archive size |
| --- | --- | --- | --- | --- |
| CPU | 1.0.1 | 0.525 s | 1951.9 MiB/s | 449.81 MiB |
| CPU | 1.0.0 | 1.024 s | 1000.3 MiB/s | 449.81 MiB |
| CUDA | 1.0.1 | 0.946 s | 1083.3 MiB/s | 470.30 MiB |
| CUDA | 1.0.0 | 1.460 s | 702.0 MiB/s | 470.30 MiB |

Reusing buffers and overlapping reads with compression improved CPU throughput by **1.95×** over the first build. The CUDA path also packs the compressed blocks before transferring them back to the host. It improved by **1.54×**. On this PC the CPU still finished sooner and produced smaller output. Auto uses the CPU here. CUDA is available for LZ4 creation only.

## Method and reproducibility

- The test PC ran Windows x64 build 26300, with a Core i7-13700K, 24 logical processors and a GeForce RTX 5090. The tools were UltraZip 1.0.1 built with Rust 1.98.1 in release mode, 7-Zip 26.02 x64, and the console RAR 7.20 beta 3 x64 from WinRAR. Python 3.13.12 ran the harness.
- A fixed random seed generates equal amounts of random bytes, repeating binary patterns, log lines and JSON rows. The archives are unencrypted. Separate interoperability checks cover passwords.
- Each table reports the median of three wall-clock measurements. Each run starts a new CLI process. Input generation, post-extraction SHA-256 verification and deletion of prior output happen outside the timed interval. The harness checks every restored file and relative path. Times are rounded to milliseconds.
- Tests use the local filesystem with ordinary Windows caching. No cache flush or forced disk sync is performed. Background activity and filesystem filters can change results, especially for short runs. Timing differences of a few milliseconds can be noise. Results are specific to this synthetic mix.
- CSV files provide the individual times and exact archive byte counts for [defaults](benchmarks/standard.csv), [fast presets](benchmarks/fast.csv), [one large file](benchmarks/single.csv), [one worker](benchmarks/one-worker.csv) and [LZ4 devices](benchmarks/lz4.csv).

Run the following from the repository in PowerShell. Install 7-Zip and WinRAR to include both reference tools. The last command requires a CUDA build and a compatible GPU. To include the earlier version, add **--compare-with** followed by the path to its saved CLI executable.

~~~powershell
cargo build --locked --release
python tools/benchmark.py
python tools/benchmark.py --level fast --formats rar zip 7z
python tools/benchmark.py --layout single --formats rar zip 7z
python tools/benchmark.py --threads 1 --ultrazip-only
python tools/benchmark_lz4.py
~~~
