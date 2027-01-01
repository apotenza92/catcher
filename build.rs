use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rustc-check-cfg=cfg(catcher_dev)");
    println!("cargo:rustc-check-cfg=cfg(sparkle)");
    println!("cargo:rustc-check-cfg=cfg(portable_updates)");
    if env::var_os("CARGO_FEATURE_SELF_UPDATE").is_some()
        && env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "x86_64"
        && matches!(
            env::var("CARGO_CFG_TARGET_OS").unwrap().as_str(),
            "windows" | "linux"
        )
    {
        println!("cargo:rustc-cfg=portable_updates");
    }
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
    println!("cargo:rerun-if-env-changed=CATCHER_SPARKLE");
    if let Some(path) = env::var_os("CATCHER_SPARKLE") {
        let dir_path = PathBuf::from(path);
        let updater = dir.join("updater.o");
        assert!(
            Command::new("xcrun")
                .args([
                    "clang",
                    "-target",
                    &format!("{arch}-apple-macosx14.4"),
                    "-fobjc-arc",
                    "-F"
                ])
                .arg(&dir_path)
                .args(["-c", "native/macos/Updater.m", "-o"])
                .arg(&updater)
                .status()
                .unwrap()
                .success()
        );
        println!("cargo:rustc-cfg=sparkle");
        println!("cargo:rustc-link-arg-bin=catcher={}", updater.display());
        println!("cargo:rustc-link-arg-bin=catcher=-F{}", dir_path.display());
        println!(
            "cargo:rustc-link-arg-bin=catcher=-Wl,-framework,Sparkle,-rpath,@executable_path/../Frameworks"
        );
    } else {
        println!("cargo:rustc-cfg=catcher_dev");
    }
    println!("cargo:rustc-link-lib=framework=ServiceManagement");
    for file in ["Drop", "Startup"] {
        let drop_object = dir.join(format!("{file}.o"));
        assert!(
            Command::new("xcrun")
                .args([
                    "clang",
                    "-target",
                    &format!("{arch}-apple-macosx14.4"),
                    "-fobjc-arc",
                    "-c",
                    &format!("native/macos/{file}.m"),
                    "-o"
                ])
                .arg(&drop_object)
                .status()
                .unwrap()
                .success()
        );
        println!("cargo:rustc-link-arg-bin=catcher={}", drop_object.display());
    }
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
