use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../launcher-patcher/patch-dialog.rc");
    println!("cargo:rerun-if-changed=../launcher-patcher/skin/RR.ico");
    println!("cargo:rerun-if-changed=launcher.rc");
    println!("cargo:rerun-if-changed=launcher.manifest");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("launcher.res");
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join("Windows Kits/10/bin");
    let rc = sdk
        .read_dir()
        .unwrap()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.exists())
        .max()
        .expect("Windows SDK resource compiler");
    assert!(Command::new(&rc)
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg("launcher.rc")
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg-bin=rusty-multi-client={}", out.display());
    if env::var_os("CARGO_FEATURE_INTEGRATED").is_some() {
        println!("cargo:rerun-if-changed=integrated.rc");

        let manifest = out.with_file_name("integrated.manifest");
        let source = std::fs::read_to_string("launcher.manifest").unwrap();
        // The official updater requires administrator privileges. Its host must
        // run at the same integrity level to request a normal close on server switch.
        std::fs::write(&manifest, source.replace("asInvoker", "requireAdministrator")).unwrap();
        let res = out.with_file_name("integrated.res");
        assert!(Command::new(rc)
            .args(["/nologo", "/i"])
            .arg(out.parent().unwrap())
            .arg("/fo")
            .arg(&res)
            .arg("integrated.rc")
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-arg-bin=Silkroad={}", res.display());
    }
}
