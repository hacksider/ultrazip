use sha2::{Digest, Sha256};
use std::{env, path::PathBuf, process::Command};
// Generate all Windows and egui icon sizes from one transparent master.
fn application_icon() -> PathBuf {
    use image::{
        ExtendedColorType, RgbaImage,
        codecs::ico::{IcoEncoder, IcoFrame},
        imageops::{FilterType, resize},
    };
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let path = dir.join("ultrazip.ico");
    let mut source = image::open("assets/ultrazip.png")
        .expect("read UltraZip logo")
        .into_rgba8();
    assert_eq!(
        source.width(),
        source.height(),
        "The app icon must be square"
    );
    // Filter in premultiplied alpha to avoid dark edges on the taskbar.
    for p in source.pixels_mut() {
        let a = u16::from(p[3]);
        for c in &mut p.0[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    let mut frames = Vec::new();
    for size in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256] {
        let mut pixels: RgbaImage = resize(&source, size, size, FilterType::Lanczos3);
        for p in pixels.pixels_mut() {
            let a = u32::from(p[3]);
            for c in &mut p.0[..3] {
                *c = (u32::from(*c) * 255 + a / 2)
                    .checked_div(a)
                    .unwrap_or(0)
                    .min(255) as u8;
            }
        }
        if size == 128 {
            std::fs::write(dir.join("ultrazip.rgba"), pixels.as_raw()).expect("write desktop logo");
        }
        frames.push(
            IcoFrame::as_png(pixels.as_raw(), size, size, ExtendedColorType::Rgba8)
                .expect("encode application icon"),
        );
    }
    let mut bytes = Vec::new();
    IcoEncoder::new(&mut bytes)
        .encode_images(&frames)
        .expect("build Windows icon");
    std::fs::write(&path, bytes).expect("write Windows icon");
    path
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(ultrazip_ptx)");
    println!("cargo:rerun-if-changed=src/lz4/compress.cu");
    println!("cargo:rerun-if-changed=src/lz4/compress.ptx");
    println!("cargo:rerun-if-env-changed=ULTRAZIP_REBUILD_PTX");
    println!("cargo:rerun-if-env-changed=CUDA_PATH");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/ultrazip.png");
    let icon = application_icon();
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        if env::var_os("CARGO_FEATURE_DESKTOP").is_some() {
            println!("cargo:rerun-if-env-changed=WINFSP_INCLUDE");
            println!("cargo:rerun-if-changed=src/desktop/drive.cpp");
            let include = env::var_os("WINFSP_INCLUDE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\WinFsp\inc"));
            assert!(
                include.join("winfsp/winfsp.h").is_file(),
                "Install WinFsp with Developer files or set WINFSP_INCLUDE to its inc directory"
            );
            cc::Build::new()
                .cpp(true)
                .flag_if_supported("/EHsc")
                .std("c++17")
                .include(include)
                .file("src/desktop/drive.cpp")
                .compile("betlog_drive");
        }
        winresource::WindowsResource::new()
            .set_icon(icon.to_str().unwrap())
            .set("ProductName", "UltraZip")
            .set("FileDescription", "UltraZip archive manager")
            .compile()
            .expect("compile Windows resources");
    }
    if env::var_os("CARGO_FEATURE_CUDA").is_none() {
        return;
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("compress.ptx");
    // Hosted build machines need neither a GPU nor the CUDA toolkit. Ignore
    // checkout line endings when comparing the source with its PTX artifact.
    let source = include_str!("src/lz4/compress.cu").replace("\r\n", "\n");
    use std::fmt::Write;
    let mut fingerprint = String::from("// Source SHA-256: ");
    for byte in Sha256::digest(source.as_bytes()) {
        write!(&mut fingerprint, "{byte:02x}").unwrap();
    }
    let ptx = include_str!("src/lz4/compress.ptx");
    if env::var_os("ULTRAZIP_REBUILD_PTX").is_none() && ptx.lines().next() == Some(&fingerprint) {
        std::fs::write(output, ptx).expect("copy packaged CUDA kernel");
        println!("cargo:rustc-cfg=ultrazip_ptx");
        return;
    }
    let mut nvcc = Command::new("nvcc");
    let target = env::var("TARGET").unwrap();
    if target.contains("msvc")
        && let Some(tool) = cc::windows_registry::find_tool(&target, "cl.exe")
    {
        nvcc.arg("-ccbin").arg(tool.path().parent().unwrap());
        for (key, value) in tool.get_envs() {
            nvcc.env(key, value);
        }
    }
    let result = nvcc
        .args([
            "--ptx",
            "-arch=compute_75",
            "-O3",
            "src/lz4/compress.cu",
            "-o",
        ])
        .arg(&output)
        .status();
    if result.is_ok_and(|s| s.success()) {
        let code = std::fs::read_to_string(&output).expect("read compiled CUDA kernel");
        let code = code
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&output, format!("{fingerprint}\n{}\n", code.trim_end())).unwrap();
        println!("cargo:warning=Rebuilt CUDA PTX at {}", output.display());
        println!("cargo:rustc-cfg=ultrazip_ptx");
    } else {
        panic!(
            "The CUDA source needs a fresh PTX build. Install nvcc or build without the cuda feature."
        );
    }
}
