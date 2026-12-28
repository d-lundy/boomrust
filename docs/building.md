# Build it yourself

[Back to the README](../README.md)

You need Rust. The results go to `dist`. The scripts print the sizes and fail if something is too big.

| System | Command | Makes | Also needs |
| --- | --- | --- | --- |
| macOS 15.2 or later, Apple silicon | `scripts/package.sh` | App and disk image | Apple's Command Line Tools |
| Linux with glibc 2.39 | `scripts/package-linux.sh` | `.deb` and `.tar.gz` for this processor | The packages in `packaging/linux/build-packages.txt` |
| Windows 10 (2004) or 11 | `scripts/package-windows.ps1` | Installers for x64 and ARM64 | Visual Studio Build Tools with C++ for both, [Inno Setup](https://jrsoftware.org/isinfo.php) 6 |

On Windows, run `rustup target add aarch64-pc-windows-msvc x86_64-pc-windows-msvc` first.

On a Mac, a code signing certificate named `boomrust` in your keychain keeps the Screen Recording permission after a
rebuild. Without one, macOS asks again after every rebuild that changes the program.

How to test it and where things are is in [AGENTS.md](../AGENTS.md). How a release is made is in [releasing.md](releasing.md).
