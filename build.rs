//! Gives the Windows program its icon and version, and tells it where to look for libraries.

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows");
    #[cfg(windows)]
    {
        let number = |name: String| std::env::var(name).unwrap_or_default();
        let parts = ["MAJOR", "MINOR", "PATCH"].map(|p| number(format!("CARGO_PKG_VERSION_{p}")));
        let macros = [
            format!("VERSION_NUMBERS={},0", parts.join(",")),
            format!("VERSION_TEXT=\"{}\"", parts.join(".")),
        ];
        // GPUI adds the manifest, and there can't be two.
        embed_resource::compile("packaging/windows/boomrust.rc", macros)
            .manifest_required()
            .expect("the Windows resources could not be compiled");
        // Only from the system's folder, never from where boomrust is.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        // Only the recorder needs these, and some editions of Windows don't have them.
        for library in ["mfplat.dll", "mfreadwrite.dll"] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{library}");
        }
        println!("cargo:rustc-link-arg=delayimp.lib");
        // The general part of the C library belongs to Windows. Only the compiler's own part is
        // built in, because that comes with a separate download.
        println!("cargo:rustc-link-arg=/NODEFAULTLIB:libucrt.lib");
        println!("cargo:rustc-link-arg=/DEFAULTLIB:ucrt.lib");
    }
}
