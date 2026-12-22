use std::{env, path::PathBuf, process::Command};
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        println!("cargo:rerun-if-changed=assets/net.ico");
        println!("cargo:rerun-if-changed=catcher.rc");
        embed_resource::compile_for("catcher.rc", ["catcher"], embed_resource::NONE)
            .manifest_required()
            .expect("embed Windows app icon");
        return;
    }
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "macos" {
        return;
    }
    println!("cargo:rerun-if-changed=native/macos");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        _ => panic!("Unsupported macOS target"),
    };
    let drop_object = dir.join("drop.o");
    assert!(
        Command::new("xcrun")
            .args([
                "clang",
                "-target",
                &format!("{arch}-apple-macosx14.4"),
                "-fobjc-arc",
                "-c",
                "native/macos/Drop.m",
                "-o"
            ])
            .arg(&drop_object)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg-bin=catcher={}", drop_object.display());
    let helper = dir.join("catcher-keys");
    let mut cmd = Command::new("xcrun");
    cmd.args([
        "swiftc",
        "-swift-version",
        "5",
        "-O",
        "-target",
        &format!("{arch}-apple-macosx14.4"),
        "-o",
    ])
    .arg(&helper);
    for file in std::fs::read_dir("native/macos").unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_some_and(|e| e == "swift") {
            cmd.arg(file);
        }
    }
    assert!(
        cmd.status().unwrap().success(),
        "macOS keyboard helper failed to build"
    );
    println!("cargo:rustc-env=IR_HELPER={}", helper.display());
}
