use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/AppIcon.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_obj = out_dir.join("app_icon.o");

    let windres_candidates = [
        "/opt/homebrew/bin/x86_64-w64-mingw32-windres",
        "x86_64-w64-mingw32-windres",
        "windres",
    ];

    let mut compiled = false;
    for windres in windres_candidates {
        let status = Command::new(windres)
            .args(["assets/app.rc", "-O", "coff", "-o"])
            .arg(&res_obj)
            .status();
        if let Ok(st) = status {
            if st.success() {
                compiled = true;
                break;
            }
        }
    }

    if compiled {
        println!("cargo:rustc-link-arg={}", res_obj.display());
    }
}
