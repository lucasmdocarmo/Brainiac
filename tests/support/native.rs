use brainiac_core::toolchain::{Tool, Toolchain};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};
pub fn command_path(program: &str, args: &[&str]) -> PathBuf {
    let out = Command::new(program).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
}
pub fn tools() -> Toolchain {
    static TOOLS: OnceLock<Toolchain> = OnceLock::new();
    TOOLS
        .get_or_init(|| {
            let rustc = command_path("rustup", &["which", "rustc"]);
            let cargo = command_path("rustup", &["which", "cargo"]);
            let rustroot = rustc.parent().unwrap().parent().unwrap();
            let clt = Path::new("/Library/Developer/CommandLineTools");
            let cmake = Path::new("/opt/homebrew/bin/cmake").canonicalize().unwrap();
            let cmakeroot = cmake.parent().unwrap().parent().unwrap();
            let sdk = command_path("xcrun", &["--show-sdk-path"])
                .canonicalize()
                .unwrap();
            let mut tools = BTreeMap::new();
            for (name, p) in [
                ("cargo", cargo.clone()),
                ("rustc", rustc.clone()),
                ("rustdoc", rustroot.join("bin/rustdoc")),
                ("cmake", cmake.clone()),
                ("ctest", cmakeroot.join("bin/ctest")),
                ("cc", clt.join("usr/bin/clang")),
                ("cxx", clt.join("usr/bin/clang++")),
                ("make", clt.join("usr/bin/make")),
                ("gnumake", clt.join("usr/bin/gnumake")),
                ("bash", PathBuf::from("/bin/bash")),
                ("ld", clt.join("usr/bin/ld")),
                ("ar", clt.join("usr/bin/ar")),
                ("ranlib", clt.join("usr/bin/ranlib")),
                ("shell", PathBuf::from("/bin/sh")),
            ] {
                // A refusal names the tool: these paths are this machine's, and another machine
                // (a CI runner) can hold a different file there.
                let tool = Tool::inspect(&p).unwrap_or_else(|e| {
                    let about = std::fs::metadata(&p)
                        .map(|m| format!("{} bytes, regular file: {}", m.len(), m.is_file()))
                        .unwrap_or_else(|e| format!("cannot be read: {e}"));
                    panic!("tool `{name}` at {}: {e} ({about})", p.display())
                });
                tools.insert(name.into(), tool);
            }
            Toolchain {
                api_version: "brainiac-toolchain/v1".into(),
                tools,
                read_roots: vec![
                    rustroot.to_owned(),
                    clt.to_owned(),
                    cmakeroot.to_owned(),
                    PathBuf::from("/private/etc/ssl/openssl.cnf"),
                ],
                environment: BTreeMap::from([
                    ("SDKROOT".into(), sdk.display().to_string()),
                    ("OPENSSL_CONF".into(), "/dev/null".into()),
                    ("CC".into(), clt.join("usr/bin/clang").display().to_string()),
                    (
                        "CXX".into(),
                        clt.join("usr/bin/clang++").display().to_string(),
                    ),
                    (
                        "CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER".into(),
                        clt.join("usr/bin/clang").display().to_string(),
                    ),
                ]),
                rust_channel: Some("1.96.0".into()),
            }
        })
        .clone()
}
