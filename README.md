# UltraZip 1.5.0

<img align="right" src="assets/ultrazip.png" width="96" alt="UltraZip droplet with a white infinity loop">

**UltraZip** is a free archive manager for Windows x64. Open ZIP, RAR and 7z files, drag out just the files you need, or protect a private backup with **two-factor authentication (2FA)**. Everything runs on your PC.

[**Download for Windows**](https://github.com/hacksider/ultrazip/releases) · [Get started](#get-started) · [2FA setup](#protect-a-backup-with-2fa) · [User guide](GUIDE.md) · [Apache 2.0](LICENSE)

<a id="benchmarks"></a>
<a id="ultrazip-vs-7-zip-and-winrar"></a>

## How fast is UltraZip?

**UltraZip unpacked a 200 MB folder in a quarter of a second** in our ZIP test. Each app used the same 106 files, including videos, photos, PDFs and code. The table shows ZIPs without passwords. Lower numbers are better.

| Windows app | Create a ZIP | Unpack a ZIP | ZIP size |
| --- | ---: | ---: | ---: |
| **UltraZip** | **1.15 s** | **0.25 s** | 143.6 MB |
| 7-Zip | 1.63 s | 0.81 s | **141.3 MB** |
| WinRAR | 2.25 s | 1.20 s | 142.6 MB |

UltraZip finished both tasks fastest on this PC. 7-Zip made the smallest ZIP, saving about **2 MB** compared with UltraZip. With AES-256 password protection, UltraZip took **1.19 s** to create the ZIP and **0.27 s** to unpack it.

We averaged six rounds on one Windows 11 PC using UltraZip 0.8.0, 7-Zip 26.02 and WinRAR 7.20 beta 3. Times include startup and disk access. All 108 ZIP extractions matched the originals. Your files and hardware will affect the results.

[ZIP chart](docs/benchmark-200mb.png) · [BETLOG vs 7z vs RAR](docs/benchmark-native.png) · [Test setup and full results](BENCHMARKS.md#one-200-mb-folder) · [Raw measurements](benchmarks/mixed-zip.csv)

<a id="optional-google-authenticator-support-on-windows"></a>

## Protect a backup with 2FA

**2FA is available only for BETLOG backups on Windows.** You’ll need UltraZip to open them. A password encrypts both filenames and contents with **AES-256-GCM**. Turn on **Authenticator** to require a six-digit code from your phone as well.

**If someone copies your backup and learns your password, they still need a separate key.** UltraZip keeps that key in your Windows account and checks your code before using it. This works offline. Anyone who controls your Windows account could bypass the code check.

1. In **Create**, add your files and choose **BETLOG → Authenticator… → Set up Authenticator**.
2. Scan the QR code with Google Authenticator or another compatible app.
3. **Save the recovery key offline**, separate from your backup and password. Confirm the six-digit code.
4. With **Authenticator on**, set your password and select **Create archive**. Reopen the backup and select **Test** to check it.

> [!IMPORTANT]
> You’ll need the recovery key to restore your profile on a new PC or after losing your phone. UltraZip shows it only once. You still need your password.

[How to restore your profile](GUIDE.md#optional-google-authenticator-support-on-windows) · [How BETLOG encryption works](BETLOG.md#integrity-and-password-protection)

## Get started

Download and run the file ending in **-setup.exe** from [Windows releases](https://github.com/hacksider/ultrazip/releases). For a portable copy, unpack the ZIP and run **ultrazip-desktop.exe**.

| I want to… | What to do |
| --- | --- |
| Share a folder | Drop it into **Create**, choose **ZIP**, then select **Create archive**. Password-protected ZIPs still show filenames. |
| Extract a few files | Open the archive, drag a box around the files, then drag a selected filename into File Explorer. |
| Play a video from a backup | Open a BETLOG and choose [**Mount as drive**](GUIDE.md#mount-a-betlog-drive). Browse or play files in Explorer without extracting the whole backup. Requires WinFsp. |
| Split a large backup | Choose **RAR** and a part size. Keep the parts together and open the first one to extract. |
| Check a download | Open the archive and select **Test** to check for damage without extracting files. |

<a href="docs/create.png"><img src="docs/create.png" width="49%" alt="UltraZip Create in light mode with BETLOG selected"></a>
<a href="docs/extract.png"><img src="docs/extract.png" width="49%" alt="UltraZip Extract in dark mode showing the folders and files in a BETLOG backup"></a>

[All 20 formats](GUIDE.md#formats) · [Explorer menu](GUIDE.md#right-click-in-file-explorer) · [Command line](GUIDE.md#command-line) · [Build from source](GUIDE.md#build-and-verify)

## License

UltraZip is licensed under the [Apache License 2.0](LICENSE). Third-party components retain their own licenses. The Windows installer and portable ZIP include their notices in **THIRD_PARTY.txt**.
