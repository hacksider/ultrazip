# UltraZip benchmarks on Windows

## One 200 MB folder

![Average time per task and plain ZIP size for one 200 MB folder. UltraZip 0.72 seconds and 143.6 MB, 7-Zip 1.25 seconds and 141.3 MB, WinRAR 2.01 seconds and 142.6 MB.](docs/benchmark-200mb.png)

**UltraZip** had the lowest average time across the four ZIP tasks. **7-Zip** wrote the smallest plain ZIP. WinRAR placed second for ZIP size. UltraZip’s plain ZIP was 1.6% larger than 7-Zip’s. The chart uses seconds for time and decimal megabytes for size. Shorter bars mean less waiting.

| App | Compress (s) | Extract (s) | Compress + encrypt (s) | Decrypt + extract (s) | Mean (s) | Plain MB | Protected MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 7-Zip | 1.629 | 0.809 | 1.585 | 0.972 | 1.249 | **141.31** | **141.32** |
| UltraZip | **1.150** | **0.252** | **1.192** | **0.274** | **0.717** | 143.55 | 143.56 |
| WinRAR | 2.245 | 1.201 | 3.082 | 1.521 | 2.012 | 142.57 | 142.58 |

Across the six rounds the average seconds per task ranged from 1.181–1.341 for 7-Zip, 0.684–0.774 for UltraZip, and 1.954–2.087 for WinRAR.

The [ZIP measurements](benchmarks/mixed-zip.csv) cover 36 creations and 108 extractions. For every reader the extraction times include archives written by all three apps. UltraZip had the shortest mean extraction time for each writer’s archives in both modes. These are complete jobs including disk access and startup. Small timing differences may be noise.

### Same folder with 7z, BETLOG and RAR

![Same folder with each application’s own format. UltraZip BETLOG 0.31 seconds and 149.1 MB, WinRAR RAR 2.43 seconds and 136.0 MB, 7-Zip 7z 13.53 seconds and 133.5 MB.](docs/benchmark-native.png)

**UltraZip BETLOG** had the lowest average time. **7-Zip 7z** gave the smallest unencrypted archive. WinRAR’s RAR used 1.9% more space than 7-Zip’s 7z while taking 82% less time per task. BETLOG used 11.7% more space than 7z.

Each application used its own format and read its own archives. This test measures the tradeoff when you choose the format, including the password handling built into that format. The password workflows differ, so the chart cannot tell you which cipher is faster or more secure.

| App | Compress (s) | Extract (s) | Compress + encrypt (s) | Decrypt + extract (s) | Mean (s) | Plain MB | Protected MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 7-Zip 7z | 25.582 | 1.700 | 25.201 | 1.655 | 13.534 | **133.48** | **133.48** |
| UltraZip BETLOG | **0.203** | **0.322** | **0.309** | **0.417** | **0.313** | 149.06 | 149.10 |
| WinRAR RAR | 4.035 | 0.726 | 4.076 | 0.867 | 2.426 | 136.03 | 136.09 |

Across the six rounds the average seconds per task ranged from 13.003–14.311 for 7-Zip, 0.303–0.324 for UltraZip, and 2.198–2.584 for WinRAR.

[All 72 native-format measurements](benchmarks/mixed-native.csv) · [Input file sizes and SHA-256 hashes](benchmarks/mixed-files.csv)

### What went into the folder

Each program received **one 200 MB folder** with the [same 106 files](benchmarks/mixed-files.csv). Here MB means 1,000,000 bytes. The inputs include media that is already compressed as well as documents and data that still compress well. This mix gives video and audio about half the bytes. A folder of mostly source code or mostly video can give different results.

| Folder | Files | Contents | MB |
| --- | ---: | --- | ---: |
| Video | 2 | H.264 MP4 clips | 70.48 |
| Audio | 2 | MP3 and WAV recordings | 34.84 |
| Documents | 4 | Two PDFs, a novel and a dictionary excerpt | 29.43 |
| Software | 2 | Application binary and a source TAR | 27.76 |
| Data | 23 | Database, star catalog and XML files | 22.66 |
| Images | 5 | Four JPEGs and a raw image | 13.16 |
| Project | 68 | Rust, Python, CSV, Markdown, PNGs and build files | 1.66 |

The source files come from these collections.

- NASA’s Scientific Visualization Studio supplied [Spinning Earth](https://science.nasa.gov/svs/spinning-earth-with-clouds-atmosphere-and-night-lights/) and [Draining the Oceans](https://science.nasa.gov/svs/draining-the-oceans-2/). The mix includes three Earth stills, [Blue Marble](https://science.nasa.gov/resource/blue-marble-2002/) and a [solar system PDF](https://www.nasa.gov/wp-content/uploads/2011/05/solar_system_lithograph_set.pdf).
- NASA/JPL-Caltech’s Perseverance recordings cover the [rover driving](https://science.nasa.gov/resource/sounds-of-perseverance-mars-rover-driving-sol-16-16-minutes/) and [Martian wind](https://science.nasa.gov/resource/nasas-perseverance-rover-microphone-captures-sounds-from-mars/).
- The [Silesia corpus](https://mattmahoney.net/dc/silesia.html) provides the other documents, database, XML, software and raw image. The first 7,458,790 bytes of Webster’s dictionary fill the remaining space to reach exactly 200,000,000 bytes. The project is a [fixed source snapshot](https://github.com/hacksider/ultrazip/tree/17defa4b0aea35b0e271c509dd7aa6a0729d54de).

### How the average works

1. Each tool compresses the same folder once without a password and once using a public test password. The ZIP test requires [AES-256 on every protected entry](https://www.winzip.com/en/support/aes-encryption/). The two protected tasks include compression or extraction and all password processing. They measure the complete operation.
2. Every app extracts the exact same ZIPs from all three writers in a different order each round. We checked archive hashes before and after reading. Every restored file had to match its original path and SHA-256. Checks run outside the timer.
3. One warm-up round is excluded. Over six timed rounds each writing task occupies each position once. Each app reads the same set of files first, second and third equally often. We retained every timed observation.
4. We average each task’s seconds separately, then average the four results with equal weight. A reader runs more often than a writer because it opens three ZIPs. Both tasks have equal weight. The ZIP chart shows the speed advantage as **100 × (other app’s average time ÷ fastest app’s average time − 1)**. The native formats cover a wider range, so their chart shows time saved as **100 × (1 − fastest time ÷ other time)**. Twice the speed means half the wait. All calculations use the original timings before rounding. Size is the mean unencrypted output.

The top bars share one time scale. Below them, each task has a separate scale that starts at zero. Compare apps within each column.

The test PC ran Windows 11 Pro on a Core i7-13700K with 96 GiB RAM and an RTX 5090. We ran UltraZip 0.8.0, 7-Zip 26.02 x64 and WinRAR 7.20 beta 3 x64, one task at a time. Timings include starting the process, reading and writing files and each program’s own checks. Filesystem caches stayed on. WinRAR ZIP uses the Windows application with a minimized window at Normal priority. Its startup cost is included. UltraZip, 7-Zip and WinRAR’s RAR console program use their command-line interfaces. Worker counts and compression levels use each app’s defaults.

### Repeat the 200 MB test

Install 7-Zip and WinRAR on Windows, build the release CLI and use Python 3.13 or later from the repository root with the pinned Git snapshot available. **--download** fetches the public inputs into **target/** only when missing. The script checks their lengths and hashes before use. The repository includes measurements and file hashes. It does not redistribute NASA or Silesia media.

~~~powershell
cargo build --release --locked
python tools/bench_mixed.py --download
python tools/bench_mixed.py --native
python -m pip install resvg-py==0.6.0
python tools/mixed_report.py --data target/benchmarks --out target/charts --svg
python tools/mixed_report.py --data target/benchmarks --out target/charts --svg --native
~~~

Use **--exe** with a saved [UltraZip 0.8.0 CLI](https://github.com/hacksider/ultrazip/tree/69f8505b13fc6bedb76d48d6f14425a0f0d801a3) to match the measured release. To reproduce the images from the published measurements without running the tests, use **python tools/mixed_report.py** and repeat with **--native**. Run **python tools/test_mixed.py** to audit the inputs, run order, archive hashes, mean times and percentages without a renderer.

For ZIP we use the default commands [listed below](#commands-and-reproducibility) with the archive named **backup.zip**. UltraZip takes the public test password via **--password-stdin**. The other two receive the same disposable string using **-p**. 7-Zip uses **-mem=AES256** for encrypted ZIPs. The separate 7z, RAR and BETLOG tests protect filenames as well as contents. The 7z command uses **-mhe=on** and RAR uses **-hp**.

<details>
<summary>SHA-256 fingerprints of the tested Windows binaries</summary>

| File | SHA-256 |
| --- | --- |
| 7z.exe | `83967f1b02b43c4efeda302795722c809e0e81b8307de73558d10484d5676a7d` |
| 7z.dll | `69fd4df057985c40e510e2fac182881c7f85e90aa13ec703f763a8fdb2ce61f8` |
| ultrazip.exe | `b7d135eb6c734881e12df2e5c45ce04135bd917a4fe01a5c52399056ea49a3d4` |
| WinRAR.exe | `bb62f9123caed46edca22c92ccd0b8c5bf378aca20d8aa241a92b0ca545e3dd9` |
| Rar.exe | `8120e62846af5bf306b46fc2687ff7e23cc5e79f84dcbf1ded995492462fb42a` |

</details>

## Overall comparison

These additional tests cover four workloads and nine combinations of app and format. Compare rows within a format when you need to share files. Compare across formats when you control both the backup and the restore.

At default settings **UltraZip BETLOG** had the shortest combined time (0.966 s). **7-Zip 7z** used the least space (130.25 MiB). On Fast the respective results were **UltraZip BETLOG Solid** (0.892 s) and **7-Zip 7z** (140.38 MiB).

The same-format results show where each program did well. **7-Zip** made smaller 7z files at both presets and completed the Fast 7z tasks sooner. **WinRAR** made smaller default RARs than UltraZip (136.06 versus 144.45 MiB). **UltraZip** finished those default RAR tasks in less time (3.16 versus 7.44 s). For ZIP at default settings, WinRAR finished slightly ahead of 7-Zip overall. Their trial ranges overlap.

![Four inputs across all nine configurations at default and Fast settings. Longer bars indicate more throughput.](docs/benchmark-overall.png)

### ZIP on four workloads

The first two groups time each app creating ZIPs and reading its own output. The third measures all three apps extracting the same four ZIPs written independently with Python.

![ZIP creation and extraction at default and Fast settings plus an identical ZIP extraction test. Shorter bars indicate less time.](docs/benchmark-zip.png)

**UltraZip** took the least time to extract the four shared ZIPs. At default settings **UltraZip ZIP** had the shortest combined time and **7-Zip ZIP** had the smallest ZIPs.

| Reader | Extract (s) | Speed vs 7-Zip | ZIPs (MiB) | Range (s) |
| --- | ---: | ---: | ---: | ---: |
| 7-Zip | 1.334 | Baseline | 151.85 | 1.277–1.687 |
| UltraZip | **0.621** | +114.9% | 151.85 | 0.545–1.337 |
| WinRAR | 2.395 | −44.3% | 151.85 | 2.288–2.473 |

**Range** shows the lowest and highest observed total seconds across the five rounds. The main time estimates sum the medians for each input and operation. Those estimates can differ from an individual round. Bold values mark the shortest times or smallest files.

<details>
<summary>See all default and Fast measurements, including results for individual workloads</summary>

#### Default settings

| Program and format | Create (s) | Extract (s) | Total (s) | Speed vs 7-Zip ZIP | Total MiB | Range (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 7-Zip ZIP | 4.832 | 1.389 | 6.221 | Baseline | 148.65 | 6.038–6.783 |
| UltraZip ZIP | 1.027 | 0.608 | 1.635 | +280.4% | 152.71 | 1.617–1.779 |
| WinRAR ZIP | 3.666 | 2.457 | 6.124 | +1.6% | 151.01 | 5.925–6.685 |
| 7-Zip 7z | 44.110 | 1.608 | 45.718 | −86.4% | **130.25** | 45.343–53.740 |
| UltraZip 7z | 10.111 | 1.315 | 11.426 | −45.6% | 137.70 | 9.926–13.221 |
| UltraZip RAR | 2.162 | 0.994 | 3.156 | +97.1% | 144.45 | 2.822–3.276 |
| WinRAR RAR | 5.862 | 1.576 | 7.438 | −16.4% | 136.06 | 7.193–8.665 |
| UltraZip BETLOG | **0.365** | **0.602** | **0.966** | +543.7% | 153.58 | 0.873–1.593 |
| UltraZip BETLOG Solid | 0.760 | 0.634 | 1.393 | +346.5% | 145.46 | 1.269–1.852 |

#### Fast settings

| Program and format | Create (s) | Extract (s) | Total (s) | Speed vs 7-Zip ZIP | Total MiB | Range (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 7-Zip ZIP | 1.286 | 1.313 | 2.599 | Baseline | 153.97 | 2.567–2.762 |
| UltraZip ZIP | 0.566 | 0.607 | 1.172 | +121.6% | 186.20 | 1.175–1.469 |
| WinRAR ZIP | 3.222 | 2.288 | 5.510 | −52.8% | 155.40 | 5.231–6.024 |
| 7-Zip 7z | 2.137 | 0.763 | 2.900 | −10.4% | **140.38** | 2.719–3.738 |
| UltraZip 7z | 2.447 | 1.313 | 3.760 | −30.9% | 141.96 | 3.546–4.246 |
| UltraZip RAR | 1.697 | 0.944 | 2.641 | −1.6% | 147.68 | 2.421–3.047 |
| WinRAR RAR | 2.577 | 1.730 | 4.307 | −39.7% | 150.02 | 4.055–5.092 |
| UltraZip BETLOG | **0.318** | 0.611 | 0.929 | +179.8% | 160.14 | 0.896–2.555 |
| UltraZip BETLOG Solid | 0.328 | **0.564** | **0.892** | +191.4% | 155.35 | 0.787–1.115 |

#### Workload breakdown

Each cell shows **combined seconds / size in MiB**. The best values use unrounded measurements. A small difference on random data can reflect only archive headers.

**Default**

| Program and format | Project | Random | Mixed | Silesia |
| --- | ---: | ---: | ---: | ---: |
| 7-Zip ZIP | 0.233 / 0.97 | 0.418 / 64.00 | 0.734 / 21.08 | 4.836 / 62.60 |
| UltraZip ZIP | 0.098 / 1.01 | 0.425 / 64.02 | 0.383 / 21.66 | 0.730 / 66.02 |
| WinRAR ZIP | 0.630 / 1.01 | 1.267 / 64.01 | 1.320 / 21.51 | 2.907 / 64.48 |
| 7-Zip 7z | 0.286 / **0.87** | 4.985 / 64.00 | 10.280 / 18.07 | 30.167 / **47.30** |
| UltraZip 7z | 0.390 / 0.90 | 2.179 / 64.00 | 1.015 / 19.00 | 7.841 / 53.79 |
| UltraZip RAR | 0.138 / 0.97 | 0.205 / **64.00** | 0.594 / 20.48 | 2.219 / 59.01 |
| WinRAR RAR | 0.481 / 0.97 | 1.794 / 64.00 | 1.228 / 19.38 | 3.934 / 51.71 |
| UltraZip BETLOG | **0.092** / 1.06 | 0.180 / 64.01 | **0.342** / **17.46** | **0.352** / 71.05 |
| UltraZip BETLOG Solid | 0.106 / 0.97 | **0.164** / 64.00 | 0.432 / 20.17 | 0.692 / 60.31 |

**Fast**

| Program and format | Project | Random | Mixed | Silesia |
| --- | ---: | ---: | ---: | ---: |
| 7-Zip ZIP | 0.193 / 0.99 | 0.405 / 64.00 | 0.392 / 21.98 | 1.609 / 67.00 |
| UltraZip ZIP | 0.087 / 1.21 | 0.313 / 67.50 | **0.313** / 27.72 | 0.459 / 89.77 |
| WinRAR ZIP | 0.578 / 1.02 | 1.145 / 64.01 | 0.986 / 22.40 | 2.802 / 67.97 |
| 7-Zip 7z | 0.219 / 0.93 | 0.968 / 64.00 | 0.570 / **19.05** | 1.144 / **56.39** |
| UltraZip 7z | 0.222 / **0.92** | 0.987 / 64.00 | 0.624 / 19.38 | 1.927 / 57.66 |
| UltraZip RAR | 0.133 / 1.02 | 0.197 / **64.00** | 0.566 / 20.10 | 1.744 / 62.56 |
| WinRAR RAR | 0.462 / 1.05 | 0.955 / 64.00 | 1.105 / 21.37 | 1.785 / 63.59 |
| UltraZip BETLOG | **0.086** / 1.07 | 0.167 / 64.01 | 0.343 / 20.08 | 0.333 / 74.97 |
| UltraZip BETLOG Solid | 0.096 / 1.06 | **0.149** / 64.00 | 0.341 / 20.35 | **0.306** / 69.94 |

</details>

### Workloads and method

All three programs processed the same four folders, once per configuration per trial. Each timed job started a new process on Windows 11 Pro build 26300 with a Core i7-13700K, 24 logical processors, 96 GiB of RAM and an RTX 5090. The tested programs were UltraZip 0.8.0 in release mode, 7-Zip 26.02 x64 and WinRAR 7.20 beta 3 x64. We used automatic worker and device selection. No run used a password or forced CUDA.

| Workload | Files | MiB | Contents |
| --- | ---: | ---: | --- |
| Project | 68 | 1.59 | [Pinned Git snapshot](https://github.com/hacksider/ultrazip/tree/17defa4b0aea35b0e271c509dd7aa6a0729d54de) with code, documentation, PNGs and previous results |
| Random | 4 | 64.00 | Four 16 MiB files of pseudorandom bytes from Python seed 93381 |
| Mixed | 64 | 64.00 | Equal parts synthetic HTTP logs, JSON, patterned binary and pseudorandom bytes using seed 87278 |
| Silesia | 12 | 202.12 | The complete [Silesia corpus](https://mattmahoney.net/dc/silesia.html), including text, software, databases and images |

- The run order changes in every round with a fixed random seed. Five trials per workload covered nine writer and reader pairs at each of two settings, plus three readers of a shared ZIP. That made **360 creations and 420 extractions**. Each trial used a new archive and a new extraction folder. An independent SHA-256 and path check followed each extraction, outside the timer.
- For each input we took the median of five creation times, the median of five extraction times and the median output size. The totals add those measurements across the four inputs. This estimates doing each backup once and restoring it once. Large or slow jobs contribute more elapsed time. The project tree also shows startup and small-file costs. We excluded the joined version of Mixed because it repeats the same data.
- A speed change uses **100 × (baseline seconds ÷ measured seconds − 1)**. Each chart in this section compares with 7-Zip ZIP at the matching setting. The ZIP chart compares all three programs in the same format. For the last ZIP panel only extraction is timed. All numbers are rounded after the calculation. A 100% speed gain means half the time.
- Both charts use zero-based bars and a common scale within each image. In the overview, longer bars mean faster combined throughput. In the ZIP breakdown, shorter bars mean less elapsed time. The purple and green segments show creation and extraction time. The reference ZIPs were written once per workload with Python 3.13.12 **zipfile** and Deflate level 6.
- Process launch, disk I/O, metadata and each program’s own default verification are inside the timer. Filesystem caches remained enabled. These results reflect this PC and these files. Different dictionary sizes, defaults and startup costs make this an application comparison. It does not isolate codec performance or compare at equal output size. Small timing differences may be noise.

### Commands and reproducibility

| Application | Default creation | Fast creation | Reader |
| --- | --- | --- | --- |
| UltraZip | `ultrazip create created.ext input` with `--solid` for BETLOG Solid | Add `--level fast` | `ultrazip extract created.ext -o out` |
| 7-Zip | `7z a created.ext input` | Add `-mx=1` | `7z x created.ext -oout -y` |
| WinRAR ZIP | `WinRAR a -cfg- -y -ibck -ri8 -inul -afzip created.zip input` | Add `-m1` | `WinRAR x -cfg- -y -ibck -ri8 -inul created.zip out\` |
| WinRAR RAR | `Rar a -cfg- -y -idq created.rar input` | Add `-m1` | `Rar x -cfg- -y -idq created.rar out\` |

WinRAR’s ZIP test runs the Windows program minimized to the tray. Its launch time affects short jobs. The RAR test runs the console program. An [initial run](benchmarks/overall-background.csv) revealed that **-ibck** alone gave WinRAR ZIP Idle priority (base 4). We measured Normal priority (base 8) with **-ibck -ri8** and repeated the entire suite for every app. The charts use only this second run. The initial timings remain available for inspection. WinRAR’s **-cfg-** skips saved configuration. Each tool uses its own preset definitions. [7-Zip](https://www.7-zip.org/) extracts RAR and creates ZIP and 7z. [WinRAR](https://www.win-rar.com/faq0.html) creates RAR and ZIP. BETLOG requires UltraZip.

Build UltraZip in release mode, install both reference programs and download [silesia.zip](https://mattmahoney.net/dc/silesia.zip) into **target/**. The script verifies its SHA-256 before use. Git history must include the pinned project snapshot. From the repository root, run the following in PowerShell.

~~~powershell
python tools/compare.py --silesia target/silesia.zip
python -m pip install resvg-py==0.6.0
python tools/compare_report.py --csv target/benchmarks/overall.csv --out target/charts --svg
~~~

To use the same UltraZip release, pass **--exe** followed by a saved 0.8.0 CLI to **compare.py**. To redraw the published PNGs directly, run **python tools/compare_report.py**. **python tools/test_comparison.py** verifies coverage, aggregation and percentage calculations. The [full CSV](benchmarks/overall.csv) records every measurement, including trial order, input size, archive bytes and elapsed seconds.

## Earlier tests with UltraZip 0.7.4

These tests compare UltraZip **0.7.4**, 7-Zip and WinRAR on one PC. They measure complete archive jobs. Each program reads its own output in the main tables. The [reader comparison](#reading-identical-archives) also times multiple programs extracting **the same archive**. Lower times and sizes are better. Higher throughput is better.

### How to read the percentages

Each chart compares the same files at the same preset. Archive charts use the highlighted 7-Zip ZIP row as a common baseline. The device chart compares each CUDA run with its matching CPU run at the same preset and password setting.

**Change (%) = 100 × (measurement ÷ baseline − 1)**. Speeds use the published MiB/s values. Sizes use exact bytes before rounding. A +100% speed change means double the throughput. A −25% size change means the archive uses three quarters as much space. Values within 0.05 percentage points of zero display as 0%.

## 64 files of mixed data

![Compression and extraction throughput and archive sizes for 64 mixed files. BETLOG had the fastest creation and smallest output.](docs/benchmark.png)

The 64 MiB input consists of 64 files split evenly between pseudorandom data, patterned binary data, HTTP logs and JSON. All programs use their defaults.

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

On this mix, BETLOG Balanced made the smallest default archive and took the least time to create it. Its extraction was slower than UltraZip ZIP or 7z. UltraZip wrote ZIP **4.16×** as fast as 7-Zip, while 7-Zip saved **0.58 MiB**. Both RAR and 7z also had faster creation in UltraZip and smaller archives in the reference tools. [Default timings](benchmarks/standard.csv)

## Reading identical archives

The writer in column two produced the archive that all readers extracted in separate trials. These are the default 64-file results. A dash indicates an unmeasured combination.

| Format | Created by | UltraZip ms | 7-Zip ms | WinRAR ms |
| --- | --- | ---: | ---: | ---: |
| RAR | UltraZip | 319.9 | 285.9 | 497.0 |
| RAR | WinRAR | 353.2 | 278.4 | 437.6 |
| ZIP | UltraZip | 261.4 | 304.8 | — |
| ZIP | 7-Zip | 252.9 | 287.5 | — |
| 7z | UltraZip | 240.3 | 356.2 | — |
| 7z | 7-Zip | 357.8 | 353.6 | — |

7-Zip extracted both RAR archives fastest. UltraZip extracted the two ZIPs fastest. For 7z, UltraZip read its own independent groups faster. On the archive from 7-Zip the two programs finished within 5 ms of each other. [Reader timings](benchmarks/standard.csv)

## Fast presets on the 64-file mix

| Program and format | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| UltraZip BETLOG | 77.2 | 828.9 | 242.2 | 264.3 | 20.08 |
| UltraZip BETLOG Solid | 65.5 | 977.7 | 334.2 | 191.5 | 20.35 |
| UltraZip RAR | 275.1 | 232.6 | 350.8 | 182.4 | 20.10 |
| WinRAR RAR | 523.4 | 122.3 | 383.5 | 166.9 | 21.37 |
| UltraZip ZIP | 76.0 | 842.1 | 301.6 | 212.2 | 27.72 |
| 7-Zip ZIP | 137.9 | 463.9 | 295.6 | 216.5 | 21.98 |
| UltraZip 7z | 393.5 | 162.6 | 283.4 | 225.8 | 19.38 |
| 7-Zip 7z | 605.8 | 105.7 | 190.3 | 336.4 | 19.05 |

BETLOG Solid Fast finished creation first at 65.5 ms. Regular BETLOG Fast had a smaller archive and restored these files sooner. For ZIP, UltraZip finished compression first, while 7-Zip’s file was 5.74 MiB smaller. For 7z, 7-Zip made the smaller archive and extracted it faster. Its creation runs ranged from 458 to 732 ms. [Fast timings](benchmarks/fast.csv)

### BETLOG size options

| Program and format | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| UltraZip BETLOG Fast | 77.2 | 828.9 | 242.2 | 264.3 | 20.08 |
| UltraZip BETLOG Solid Fast | 65.5 | 977.7 | 334.2 | 191.5 | 20.35 |
| UltraZip BETLOG Balanced | 87.9 | 728.3 | 336.0 | 190.5 | 17.46 |
| UltraZip BETLOG Solid Balanced | 93.4 | 685.4 | 276.8 | 231.2 | 20.17 |
| UltraZip BETLOG Best | 508.4 | 125.9 | 319.6 | 200.3 | 17.31 |
| UltraZip BETLOG Solid Best | 3047.5 | 21.0 | 382.6 | 167.3 | 18.58 |

Regular Best saved about 153 KiB compared with Balanced at nearly six times the creation time. The regular mode can transform columns of numbers before compression. That was more effective than a larger dictionary on this log-heavy sample. [Best timings](benchmarks/best.csv)

## One file containing the same 64 MiB

| Program and format | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| UltraZip BETLOG | 103.7 | 617.0 | 104.4 | 612.8 | 17.46 |
| UltraZip BETLOG Solid | 138.4 | 462.5 | 117.3 | 545.4 | 20.17 |
| UltraZip RAR | 552.9 | 115.8 | 292.4 | 218.8 | 20.48 |
| WinRAR RAR | 1304.3 | 49.1 | 387.5 | 165.2 | 18.97 |
| UltraZip ZIP | 562.2 | 113.8 | 104.5 | 612.3 | 21.72 |
| 7-Zip ZIP | 4619.3 | 13.9 | 186.4 | 343.4 | 21.19 |
| UltraZip 7z | 937.0 | 68.3 | 242.4 | 264.0 | 18.99 |
| 7-Zip 7z | 11569.9 | 5.5 | 223.1 | 286.9 | 18.07 |

Regular BETLOG extraction fell from 336.0 ms to 104.4 ms when the program only needed to create one file. ZIP creation got slower for both programs because they could no longer compress separate entries concurrently. [Single-file timings](benchmarks/single.csv)

## One worker compared with automatic threading

With the same 64-file input, **-j 1** requests one UltraZip worker and **Auto** detects 24 logical processors. Some codecs cap concurrent work. A job can still use separate I/O and housekeeping threads.

| UltraZip format | 1 worker create ms | Auto create ms | 1 worker extract ms | Auto extract ms |
| --- | ---: | ---: | ---: | ---: |
| BETLOG | 198.6 | 87.9 | 1611.4 | 336.0 |
| BETLOG Solid | 228.3 | 93.4 | 1455.6 | 276.8 |
| ZIP | 527.2 | 104.9 | 1474.0 | 261.4 |
| RAR | 1108.8 | 378.9 | 1445.6 | 319.9 |
| 7z | 6383.4 | 651.4 | 1615.1 | 240.3 |
| TAR.ZST | 158.9 | 141.2 | 1551.0 | 287.4 |
| TAR.LZ4 | 119.9 | 115.7 | 1518.7 | 293.3 |

Automatic threading made BETLOG creation **2.26×** as fast and extraction **4.80×** as fast here. The difference in TAR.LZ4 creation was just 4.2 ms. For small jobs, the cost of extra threads can outweigh their benefit. [Single worker](benchmarks/one-worker.csv) · [Automatic](benchmarks/standard.csv)

## Silesia corpus

![Silesia default presets. TAR.LZ4 compressed fastest, UltraZip ZIP extracted fastest and 7-Zip 7z produced the smallest file.](docs/benchmark-defaults.png)

The 12 files total 202.12 MiB. The first table uses default settings. **TAR.LZ4** had the shortest creation time, **UltraZip ZIP** had the shortest extraction time and **7-Zip 7z** produced the smallest archive.

| Program and format | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| UltraZip BETLOG | 200.4 | 1008.4 | 196.1 | 1030.5 | 71.05 |
| UltraZip BETLOG Solid | 649.5 | 311.2 | 173.4 | 1165.6 | 60.31 |
| UltraZip RAR | 1626.6 | 124.3 | 500.2 | 404.1 | 59.01 |
| WinRAR RAR | 3801.9 | 53.2 | 690.7 | 292.6 | 51.71 |
| UltraZip ZIP | 538.8 | 375.1 | 172.2 | 1173.7 | 66.02 |
| 7-Zip ZIP | 3999.7 | 50.5 | 821.3 | 246.1 | 62.60 |
| UltraZip 7z | 5725.2 | 35.3 | 892.1 | 226.6 | 53.79 |
| 7-Zip 7z | 29044.3 | 7.0 | 963.0 | 209.9 | 47.30 |
| UltraZip TAR.ZST | 278.3 | 726.2 | 279.4 | 723.3 | 63.15 |
| UltraZip TAR.LZ4 | 190.8 | 1059.1 | 187.1 | 1080.1 | 99.26 |

UltraZip created a ZIP in 539 ms compared with 4,000 ms for 7-Zip, at the cost of 3.42 MiB more space. UltraZip’s RAR creation took 1.63 seconds compared with 3.80 seconds for WinRAR. WinRAR saved 7.30 MiB. [Default timings](benchmarks/silesia.csv)

### Reading the same Silesia archives

| Format | Created by | UltraZip ms | 7-Zip ms | WinRAR ms |
| --- | --- | ---: | ---: | ---: |
| RAR | UltraZip | 500.2 | 555.8 | 729.9 |
| RAR | WinRAR | 573.1 | 584.0 | 690.7 |
| ZIP | UltraZip | 172.2 | 829.7 | — |
| ZIP | 7-Zip | 166.6 | 821.3 | — |
| 7z | UltraZip | 892.1 | 694.0 | — |
| 7z | 7-Zip | 1947.0 | 963.0 | — |

UltraZip extracted both ZIPs in under 175 ms. 7-Zip was quickest with either 7z archive, including the one that UltraZip created. With the same RAR from WinRAR, UltraZip and 7-Zip finished within 11 ms of each other.

### Silesia Fast presets

![Silesia Fast presets. BETLOG Solid had the fastest compression and extraction, and 7-Zip 7z made the smallest archive.](docs/benchmark-silesia.png)

| Program and format | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| UltraZip BETLOG | 152.5 | 1325.4 | 158.2 | 1278.0 | 74.97 |
| UltraZip BETLOG Solid | 150.2 | 1345.7 | 153.3 | 1318.7 | 69.94 |
| UltraZip RAR | 1156.8 | 174.7 | 491.3 | 411.4 | 62.56 |
| WinRAR RAR | 1035.2 | 195.3 | 654.4 | 308.8 | 63.59 |
| UltraZip ZIP | 265.4 | 761.5 | 184.0 | 1098.5 | 89.77 |
| 7-Zip ZIP | 739.5 | 273.3 | 862.3 | 234.4 | 67.00 |
| UltraZip 7z | 1016.2 | 198.9 | 944.7 | 213.9 | 57.66 |
| 7-Zip 7z | 914.9 | 220.9 | 263.5 | 767.0 | 56.39 |

BETLOG Solid Fast compressed at **1,345.7 MiB/s** and extracted at **1,318.7 MiB/s**. The regular mode finished within 5 ms in both directions. 7-Zip made a considerably smaller 7z file and beat UltraZip’s 7z implementation on both times. WinRAR compressed faster than UltraZip in Fast mode. [Fast timings](benchmarks/silesia-fast.csv)

### Silesia BETLOG size options

| Program and format | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| UltraZip BETLOG Fast | 152.5 | 1325.4 | 158.2 | 1278.0 | 74.97 |
| UltraZip BETLOG Solid Fast | 150.2 | 1345.7 | 153.3 | 1318.7 | 69.94 |
| UltraZip BETLOG Balanced | 200.4 | 1008.4 | 196.1 | 1030.5 | 71.05 |
| UltraZip BETLOG Solid Balanced | 649.5 | 311.2 | 173.4 | 1165.6 | 60.31 |
| UltraZip BETLOG Best | 1662.5 | 121.6 | 195.1 | 1035.9 | 62.71 |
| UltraZip BETLOG Solid Best | 9557.0 | 21.1 | 161.6 | 1250.4 | 52.32 |

Solid Best saved 17.62 MiB against Solid Fast. Creation took about 9.6 seconds compared with 0.15 seconds for Solid Fast. The difference in extraction was much smaller, about 8 ms. [Best timings](benchmarks/silesia-best.csv)

## Optimization from 0.7.1 to 0.7.4

These creation tests compare the [earlier CLI](benchmarks/before-tuning.csv) with 0.7.4 on matching inputs and presets. The runs were recorded in separate sessions on the same machine. The effects of storage, caching and background activity can vary.

| Input | Preset | 0.7.1 create ms | 0.7.4 create ms | 0.7.1 MiB | 0.7.4 MiB |
| --- | --- | ---: | ---: | ---: | ---: |
| Mixed | BETLOG Fast | 114.2 | 77.2 | 23.96 | 20.08 |
| Silesia | BETLOG Fast | 206.7 | 152.5 | 99.43 | 74.97 |
| Mixed | BETLOG Solid Best | 173.1 | 3047.5 | 19.76 | 18.58 |
| Silesia | BETLOG Solid Best | 2160.7 | 9557.0 | 56.81 | 52.32 |
| Silesia | ZIP Balanced | 1725.5 | 538.8 | 66.02 | 66.02 |
| Silesia | 7z Balanced | 13391.7 | 5725.2 | 53.77 | 53.79 |
| Silesia | ZIP Fast | 660.2 | 265.4 | 89.77 | 89.77 |
| Silesia | 7z Fast | 2107.8 | 1016.2 | 57.63 | 57.66 |

- ZIP and 7z use more of the available RAM to compress separate files concurrently as of 0.7.2. On Silesia the default ZIP job ran about **3.20×** as fast with the same size. The 7z job ran **2.34×** as fast with a slightly larger archive.
- In 0.7.3, BETLOG Fast started choosing between LZ4 and Zstandard level 1 for CPU blocks. On Silesia this saved 24.46 MiB and cut creation time by 26%.
- BETLOG Solid Best now uses Zstandard level 19 when free memory permits. On Silesia this saved another 4.49 MiB compared with the previous level 10 at more than four times the creation time. For a quick backup, select Fast.

## CPU, CUDA and password protection

![BETLOG with and without passwords. CPU-only finished sooner than forced CPU plus CUDA on this computer.](docs/benchmark-devices.png)

Each test uses one 256 MiB file comprising four copies of the synthetic 64 MiB input. The password cases include Argon2id key derivation and AES-256-GCM encryption or authenticated decryption. A disposable password travels over standard input. Authenticator is disabled for these tests. The CSV records the actual device reported by each job.

| BETLOG | Protection | Device | Create ms | Create MiB/s | Extract ms | Extract MiB/s | Size MiB |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Fast | Plain | CPU | 188.2 | 1360.0 | 262.2 | 976.3 | 80.31 |
| Fast | Plain | CPU + CUDA | 425.3 | 601.9 | 452.9 | 565.2 | 84.77 |
| Balanced | Plain | CPU | 250.6 | 1021.5 | 230.0 | 1113.2 | 69.83 |
| Balanced | Plain | CPU + CUDA | 430.6 | 594.5 | 398.8 | 641.9 | 76.91 |
| Fast | Password | CPU | 351.0 | 729.4 | 386.8 | 661.8 | 80.37 |
| Fast | Password | CPU + CUDA | 447.4 | 572.2 | 520.8 | 491.5 | 84.83 |
| Balanced | Password | CPU | 299.1 | 855.9 | 307.3 | 833.1 | 69.90 |
| Balanced | Password | CPU + CUDA | 469.7 | 545.0 | 474.1 | 540.0 | 76.98 |

The 24-thread CPU finished sooner in all eight creation/extraction comparisons on this PC. A new process must initialize the NVIDIA driver and transfer data. Forced CUDA sends some blocks through LZ4 while the CPU handles the rest, changing both output size and work. The CPU handles encryption and decryption in both modes. Auto uses the CPU for these inputs. [Timing and device records](benchmarks/betlog.csv)

### Duplicate blocks and incompressible data

A deliberately repetitive case repeats one 64 KiB random block throughout the file. A second case uses pseudorandom bytes throughout. Each source contains 268,435,456 bytes.

| 256 MiB input | Level | Create ms | Extract ms | Archive bytes |
| --- | --- | ---: | ---: | ---: |
| Repeated 64 KiB | Fast | 175.8 | 140.8 | 585,813 |
| Repeated 64 KiB | Balanced | 260.8 | 165.7 | 585,813 |
| Pseudorandom | Fast | 330.1 | 359.9 | 268,488,805 |
| Pseudorandom | Balanced | 366.7 | 332.3 | 268,488,805 |

Repeated blocks share one stored copy in each memory window. Random input could not be reduced. Directory data, lengths, method IDs and checksums added 53,349 bytes, about 0.02%. [Duplicates](benchmarks/duplicate.csv) · [Pseudorandom](benchmarks/random.csv)

### LZ4 compared with the first release

The LZ4 input is a single 1024.52 MiB file made from sixteen copies of the synthetic corpus packed as TAR. This measures creation. The newer binary also decoded and checked every archive in a separate verification step.

| Version | Device | Create ms | Create MiB/s | Size MiB |
| --- | --- | ---: | ---: | ---: |
| 0.7.4 | CPU | 699.4 | 1464.8 | 449.81 |
| 0.1.0 | CPU | 1330.6 | 770.0 | 449.81 |
| 0.7.4 | CUDA | 1164.9 | 879.5 | 470.30 |
| 0.1.0 | CUDA | 1954.2 | 524.3 | 470.30 |

Compared with the initial 0.1.0 CLI, buffer reuse and overlapping reads with compression increased CPU throughput by **1.90×**. CUDA throughput increased **1.68×** with the additional GPU packing pass that avoids copying unused bytes back to the CPU. The CPU produced a smaller file here. [LZ4 timings](benchmarks/lz4.csv)

## BETLOG optimization history

These five-trial medians compare releases 0.5.0 and 0.5.1 on the same 256 MiB workload. Version 0.5.1 added overlapping I/O, parallel file operations and reusable compression contexts.

| Version | Preset | Protection | Create ms | Extract ms | Size MiB |
| --- | --- | --- | ---: | ---: | ---: |
| 0.5.1 | Fast | Plain | 246.3 | 248.9 | 95.83 |
| 0.5.0 | Fast | Plain | 267.1 | 301.5 | 95.83 |
| 0.5.1 | Balanced | Plain | 203.9 | 243.7 | 69.84 |
| 0.5.0 | Balanced | Plain | 291.7 | 289.3 | 69.84 |
| 0.5.1 | Fast | Password | 336.8 | 340.8 | 95.89 |
| 0.5.0 | Fast | Password | 410.8 | 419.5 | 95.89 |
| 0.5.1 | Balanced | Password | 329.4 | 336.6 | 69.90 |
| 0.5.0 | Balanced | Password | 444.2 | 431.0 | 69.90 |

The Balanced password case cut creation time by about 26% and extraction time by 22%. Archive sizes stayed the same between these releases. [Five trials per case](benchmarks/optimization.csv)

## How the comparison works

Tests ran on December 28, 2026 in Manila on Windows 11 Pro x64 build 26300. The PC has an Intel Core i7-13700K with 24 logical processors, 96 GiB of RAM and an NVIDIA GeForce RTX 5090. The programs were UltraZip **0.7.4** built in release mode with Rust 1.98.1, 7-Zip 26.02 x64 and WinRAR’s RAR 7.20 beta 3 x64 console program. Python 3.13.12 ran the tests. The historical comparisons identify their own versions.

- Each number is the median of **three** separate command-line jobs, except the five-trial optimization history. A timer starts before launching the process and stops when it exits. It includes file I/O, metadata, verification performed by the application, and any password derivation or GPU initialization. Throughput uses uncompressed bytes in both directions. One MiB is 1,048,576 bytes.
- Before each creation the previous archive is removed. Each reader extracts the final archive into a new folder for each trial. The harness compares file paths and SHA-256 digests against the input after every extraction. Corpus preparation, independent verification and cleanup are outside the measured time.
- Windows filesystem caching is enabled. There is no forced disk sync or cache flush. Each general comparison runs the writers and then readers in a fixed order. The separate device tests reverse the order on alternating rounds. Short jobs are sensitive to startup, caching, filesystem filters and other activity. The CSVs retain individual runs and exact sizes.
- The general comparisons use no password. The 64 MiB workload uses seed **87278** for 16 MiB each of pseudorandom bytes, repeated binary patterns, synthetic HTTP logs and JSON rows. The 64 files alternate those types. The single-file run concatenates the same bytes in filename order.
- [Silesia](https://mattmahoney.net/dc/silesia.html) supplies twelve real files totaling 211,938,580 bytes, including text, software, databases and images. The test uses the full corpus and does not execute its contents.

### Presets

| Format | UltraZip Balanced | UltraZip Fast | Reference |
| --- | --- | --- | --- |
| BETLOG | Zstandard plus adaptive field encodings | LZ4 or Zstandard 1, depending on repetition | Only UltraZip reads BETLOG |
| BETLOG Solid | Zstandard 5, 4 MiB blocks | Zstandard 1, 4 MiB blocks | Only UltraZip reads BETLOG |
| ZIP | Deflate 5 | Deflate 1 | 7-Zip default or **-mx=1 -mmt=on** |
| 7z | LZMA2 preset 3, independent groups targeting 4 MiB | LZMA2 preset 0, same grouping | 7-Zip default or **-mx=1 -mmt=on** |
| RAR | RAR 5 level 2 | RAR 5 level 1 | WinRAR **-cfg-** default or **-m1** |
| TAR.ZST | Zstandard 3 | — | — |
| TAR.LZ4 | Independent LZ4 blocks | — | — |

[7-Zip supports RAR extraction only](https://www.7-zip.org/), so WinRAR supplies the RAR creation reference. These are real presets with different dictionary sizes, compression levels and threading strategies. Compare archive size alongside time. Neither the preset names nor the results imply equal compression effort.

## Repeat the tests

Use a checkout of the repository and Python 3.10 or later. Run in PowerShell from the project root. Install 7-Zip and WinRAR for the reference columns. The scripts look in PATH and the standard Windows installation folders. A missing reference program is skipped. The suite writes to **target/benchmarks** by default and leaves the published CSVs alone.

~~~powershell
cargo build --locked --release
python tools/benchmark.py
python tools/benchmark_suite.py
~~~

To include real files, download [silesia.zip](https://mattmahoney.net/dc/silesia.zip) into **target/** and run the suite with **--silesia target/silesia.zip**. It verifies SHA-256 **7d1dd71bfecda66a0ca30d863ed031809f67ecf12717a60fe72c1cc39e28434e** before reading the archive. Add **--lz4-baseline** followed by a saved 0.1.0 CLI binary for the historical LZ4 comparison. CUDA runs are skipped when no compatible device is detected. **--skip-gpu** skips the separate device comparisons on a CUDA PC.

~~~powershell
python tools/benchmark_suite.py --silesia target/silesia.zip
python tools/benchmark.py --level fast --formats betlog betlog-solid rar zip 7z
python tools/benchmark.py --layout single
python tools/benchmark.py --threads 1 --ultrazip-only
python tools/benchmark_betlog.py --devices cpu --runs 5
python tools/benchmark_betlog.py --dataset duplicate --passwords none --devices cpu
python tools/benchmark_lz4.py
~~~

The last command requires CUDA. To compare saved builds directly, **benchmark_betlog.py** and **benchmark_lz4.py** accept **--exe** and **--compare-with** followed by the paths of the two CLIs. The optimization history uses 0.5.1 and 0.5.0 with five CPU trials. Use **--runs** to increase the trial count on a noisy system.

To reproduce the 0.7.1 baseline, save that version’s CLI, pass **--exe path/to/older/ultrazip.exe** and **--out target/baseline** to **benchmark_suite.py**, and include the Silesia file. Compare the matching rows from both runs.

### Regenerate the charts

Run **python -m pip install resvg-py==0.6.0** in a Python environment, then **python tools/benchmark_chart.py**. The script reads the saved results in **benchmarks/** and renders the four PNGs under **docs/**. Add **--out target/charts --svg** to save PNGs and standalone SVGs separately. Speed columns in each chart share a zero baseline and scale. The size column has its own zero-based scale. Bold numbers mark the best result for each metric.
