// Modified for Canopy.
//! Embeds the default mods (defaults/mods/**), the program icons
//! (defaults/icons/*) and the frame's mods (defaults/frame/**) so Herdr can
//! install them.
//!
//! Worktrees may share one target dir, and with it this script and its output.
//! So nothing here names this checkout: paths are relative to the package and
//! the generated code includes files through the compiling crate's
//! `CARGO_MANIFEST_DIR`.

use std::path::Path;

fn walk(dir: &Path, base: &Path, root: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.file_name().is_some_and(|name| name == ".DS_Store") { continue; }
        if p.is_dir() {
            walk(&p, base, root, out);
        } else {
            let path = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            println!("cargo:rerun-if-changed={path}");
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push(format!("    ({rel:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/{path}\"))),"));
        }
    }
}

fn embed(base: &Path, folder: &str, name: &str, file: &str) {
    println!("cargo:rerun-if-changed={folder}");
    let mut lines = Vec::new();
    let root = base.join(folder);
    walk(&root, base, &root, &mut lines);
    if folder == "defaults/mods" {
        // Retain the dialog source while the remote features are paused.
        lines.retain(|line| !line.starts_with("    (\"machine-add/"));
    }
    if folder == "defaults/frame" {
        // Settings reads shipped keys without copying their source of truth.
        for name in ["keys.json", "keys.macos.json"] {
            println!("cargo:rerun-if-changed=defaults/{name}");
            lines.push(format!("    (\"settings/{name}\", include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/defaults/{name}\"))),"));
        }
    }
    let code = format!("pub const {name}: &[(&str, &[u8])] = &[\n{}\n];\n", lines.join("\n"));
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join(file), code).unwrap();
}

/// The commit the sources are at, for `canopy -V`: empty without git or outside a checkout (a
/// source archive). The same commit always gives the same build.
fn commit(base: &Path) -> String {
    // Without its own `.git`, git would answer for whatever repository holds the unpacked sources.
    if !base.join(".git").exists() { return String::new(); }
    let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(base).args(args).output().ok()
        .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    // The reflog moves on every commit and checkout.
    // shortcut: worktrees sharing a target dir can keep the other's commit until a watched file changes; touch build.rs.
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]).map(|p| base.join(p)).filter(|p| p.is_file()) {
        println!("cargo:rerun-if-changed={}", log.display());
    }
    git(&["rev-parse", "--short=12", "HEAD"]).unwrap_or_default()
}

/// Apple dictation (src/voice/apple.swift), the app's only Swift. The app runs on macOS versions
/// without the Speech module or parts of the Swift runtime, so both are linked weakly and by hand:
/// the compiler's own link hints would make them required.
#[cfg(target_os = "macos")]
fn speech() {
    println!("cargo:rerun-if-changed=src/voice/apple.swift");
    let run = |args: &[&str]| {
        let out = std::process::Command::new("xcrun").args(args).output().expect("xcrun runs");
        assert!(out.status.success(), "building src/voice/apple.swift needs Xcode 26 or later (or its command line tools):\n{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let sdk = run(&["--sdk", "macosx", "--show-sdk-path"]);
    let out = std::env::var("OUT_DIR").unwrap();
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() { Ok("aarch64") => "arm64", _ => "x86_64" };
    let (target, library) = (format!("{arch}-apple-macosx11.0"), format!("{out}/libcanopy_speech.a"));
    run(&["--sdk", "macosx", "swiftc", "-parse-as-library", "-emit-library", "-static", "-O", "-swift-version", "6", "-module-name", "CanopySpeech",
        "-target", &target, "-runtime-compatibility-version", "none", "-Xfrontend", "-disable-all-autolinking", "-Xfrontend", "-disable-force-load-symbols",
        "src/voice/apple.swift", "-o", &library]);
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-search=native={sdk}/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=canopy_speech");
    for framework in ["AVFAudio", "CoreMedia"] { println!("cargo:rustc-link-lib=framework={framework}"); }
    for weak in ["-weak_framework,Speech", "-weak-lswiftCore", "-weak-lswift_Concurrency", "-weak-lswiftFoundation", "-rpath,/usr/lib/swift"] {
        println!("cargo:rustc-link-arg=-Wl,{weak}");
    }
}

fn main() {
    let base = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rustc-env=CANOPY_COMMIT={}", commit(&base));
    embed(&base, "defaults/mods", "DEFAULT_MODS", "default_mods.rs");
    embed(&base, "defaults/icons", "DEFAULT_ICONS", "default_icons.rs");
    embed(&base, "defaults/frame", "FRAME_MODS", "frame_mods.rs");

    // Live simulator panes: the helper and host glue in Objective-C (src/sim_live.m).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/sim_live.m");
        println!("cargo:rerun-if-changed=src/android/decode.m");
        #[cfg(target_os = "macos")]
        cc::Build::new().file("src/sim_live.m").file("src/android/decode.m").flag("-fobjc-arc").flag("-fmodules").warnings(true).compile("canopy_sim_live");
        for framework in ["Foundation", "AVFoundation", "IOSurface", "IOKit", "CoreVideo", "VideoToolbox", "CoreMedia", "CoreGraphics", "ImageIO"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        #[cfg(target_os = "macos")]
        speech();
    }

    // Windows takes the window, taskbar and Start menu icon from the program file.
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/icons/canopy.ico");
        winresource::WindowsResource::new().set_icon("assets/icons/canopy.ico").compile().expect("cannot embed the icon");
    }
}
