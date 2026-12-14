//! BRC-006 disposable experiment. Invokes only built-in fixtures.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
fn main() -> std::io::Result<()> {
    macos::run()
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("blocked: macOS probe requires macOS");
    std::process::exit(1);
}
