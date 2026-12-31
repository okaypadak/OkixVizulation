fn main() {
    #[cfg(all(target_os = "windows", target_env = "gnu"))]
    {
        if let Ok(out_dir) = std::env::var("OUT_DIR") {
            let out_path = std::path::PathBuf::from(&out_dir);
            let target_lib = out_path.join("libimm32.a");
            if !target_lib.exists() {
                if let Some(src) = find_winapi_imm32() {
                    let _ = std::fs::copy(src, &target_lib);
                }
            }
            if target_lib.exists() {
                println!("cargo:rustc-link-search=native={}", out_dir);
            }
        }
    }
}

#[cfg(all(target_os = "windows", target_env = "gnu"))]
fn find_winapi_imm32() -> Option<std::path::PathBuf> {
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join(".cargo"))
        })?;
    let src_dir = cargo_home.join("registry").join("src");
    let entries = std::fs::read_dir(src_dir).ok()?;
    for idx_entry in entries.flatten() {
        let sub_entries = match std::fs::read_dir(idx_entry.path()) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for crate_entry in sub_entries.flatten() {
            let name = crate_entry.file_name();
            if name.to_string_lossy().starts_with("winapi-x86_64-pc-windows-gnu-") {
                let candidate = crate_entry.path().join("lib").join("libwinapi_imm32.a");
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}
