use std::env;
use std::path::PathBuf;
use std::process::Command;

fn compile_objc(name: &str, out: &PathBuf) -> PathBuf {
    let src = format!("src/{name}.m");
    let obj = out.join(format!("{name}.o"));
    println!("cargo:rerun-if-changed={src}");
    let status = Command::new("clang")
        .args(["-c", &src, "-fobjc-arc", "-fPIC", "-O2", "-o"])
        .arg(&obj)
        .status()
        .unwrap_or_else(|_| panic!("clang for {name}.m"));
    assert!(status.success(), "clang failed to compile {name}.m");
    obj
}

fn main() {
    #[cfg(target_os = "macos")]
    {
        let out = PathBuf::from(env::var("OUT_DIR").unwrap());
        let soft = compile_objc("soft_cursor", &out);
        let guide = compile_objc("perm_guide", &out);
        let perms = compile_objc("perms_status", &out);
        let tray = compile_objc("tray_host", &out);
        let hotkey = compile_objc("hotkey", &out);
        let lib = out.join("libmoonfall_macos.a");
        let _ = std::fs::remove_file(&lib);
        let status = Command::new("ar")
            .args(["crus"])
            .arg(&lib)
            .arg(&soft)
            .arg(&guide)
            .arg(&perms)
            .arg(&tray)
            .arg(&hotkey)
            .status()
            .expect("ar");
        assert!(status.success(), "ar failed");
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=moonfall_macos");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
        println!("cargo:rustc-link-lib=framework=QuartzCore");
        println!("cargo:rustc-link-lib=framework=CoreGraphics");
        println!("cargo:rustc-link-lib=framework=CoreVideo");
        println!("cargo:rustc-link-lib=framework=AudioToolbox");
        println!("cargo:rustc-link-lib=framework=Carbon");
    }
}
