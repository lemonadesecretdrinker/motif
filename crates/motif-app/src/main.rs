//! The Motif macOS app.
//!
//! Milestone 1 shell: open a Motif folder or an Archi `.archimate` file and
//! look through its views. The canvas draws the same display list as SVG
//! export (`motif_render::Scene`), through AppKit drawing for now; a
//! wgpu/Metal canvas can replace it without touching anything else.

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() {
    // Finder on older macOS passes a `-psn_…` process number; it is not a model.
    let path = std::env::args_os()
        .nth(1)
        .filter(|a| !a.to_string_lossy().starts_with("-psn"));
    mac::run(path.map(std::path::PathBuf::from));
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("The Motif app runs on macOS. Use the `motif` command elsewhere.");
    std::process::exit(1);
}
