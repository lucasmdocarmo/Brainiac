//! Embeds the kit (`kit/`) in the binary, so `brainiac init` works from any directory.
//! Writes `$OUT_DIR/kit_files.rs`: one `(path under kit/, bytes, executable)` entry per file,
//! sorted by path. No dependency and no network: the standard library only.
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // `symlink_metadata`: a link is never followed out of the kit.
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            walk(&path, out);
        } else if meta.is_file() && entry.file_name() != ".DS_Store" {
            out.push(path);
        }
    }
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
fn executable(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "sh")
}

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("set by Cargo"));
    let kit = root.join("kit");
    println!("cargo:rerun-if-changed=kit");
    println!("cargo:rerun-if-changed=build.rs");
    let mut files = Vec::new();
    walk(&kit, &mut files);
    files.sort();
    let mut source = String::from("pub(crate) static FILES: &[(&str, &[u8], bool)] = &[\n");
    for file in &files {
        let relative = file
            .strip_prefix(&kit)
            .expect("found under kit/")
            .to_str()
            .expect("kit paths are UTF-8")
            .replace('\\', "/");
        let absolute = file.to_str().expect("kit paths are UTF-8");
        source.push_str(&format!(
            "    ({relative:?}, include_bytes!({absolute:?}), {}),\n",
            executable(file)
        ));
    }
    source.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by Cargo")).join("kit_files.rs");
    fs::write(out, source).expect("write the generated kit table");
}
