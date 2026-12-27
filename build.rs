use sha2::{Digest, Sha256};
use std::{env, path::PathBuf, process::Command};
#[path = "src/icon.rs"]
mod icon;

fn windows_icon() -> PathBuf {
    use icon::SIZE;
    let mut ico = vec![0, 0, 1, 0, 1, 0, SIZE as u8, SIZE as u8, 0, 0, 1, 0, 32, 0];
    let bytes = (4 * SIZE * SIZE) as u32;
    for field in [
        40 + bytes + bytes / 32,
        22,
        40,
        SIZE as u32,
        2 * SIZE as u32,
        0x00200001,
        0,
        bytes,
        0,
        0,
        0,
        0,
    ] {
        ico.extend(field.to_le_bytes());
    }
    for row in icon::pixels().as_chunks::<{ 4 * SIZE }>().0.iter().rev() {
        for pixel in row.as_chunks::<4>().0 {
            ico.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    ico.resize(ico.len() + bytes as usize / 32, 0);
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ultrazip.ico");
    std::fs::write(&path, ico).unwrap();
    path
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(ultrazip_ptx)");
    println!("cargo:rerun-if-changed=src/lz4/compress.cu");
    println!("cargo:rerun-if-changed=src/lz4/compress.ptx");
    println!("cargo:rerun-if-env-changed=ULTRAZIP_REBUILD_PTX");
    println!("cargo:rerun-if-env-changed=CUDA_PATH");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon(windows_icon().to_str().unwrap())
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
