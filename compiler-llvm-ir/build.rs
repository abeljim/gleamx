//! Build script. Does nothing unless the `llvm-compile` feature is on; then it
//! compiles the vendored C++ shim (`llvm-shim/zig_llvm.cpp`) against LLVM 22
//! and links the LLVM libraries, both located with `llvm-config` (the
//! `LLVM_CONFIG` environment variable overrides which one). This mirrors how
//! Roc's `build.zig` builds `zig_llvm.cpp` into a static `zig_llvm` library
//! (`zigLlvmLibrary`, `addStaticLlvmOptionsToModule`).
//!
//! LLVM is linked the way `llvm-config --shared-mode` says it was built
//! (shared `libLLVM` or static component libraries); set `LLVM_LINK_STATIC=1`
//! to force the static libraries.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "llvm-compile")]
    llvm::build();
}

#[cfg(feature = "llvm-compile")]
mod llvm {
    use std::env;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// The LLVM release the bitcode, and the shim's use of LLVM's C++ API,
    /// target.
    const LLVM_MAJOR: u32 = 22;

    pub fn build() {
        println!("cargo:rerun-if-env-changed=LLVM_CONFIG");
        println!("cargo:rerun-if-env-changed=LLVM_LINK_STATIC");
        println!("cargo:rerun-if-env-changed=CXXSTDLIB");
        println!("cargo:rerun-if-changed=llvm-shim/zig_llvm.cpp");
        println!("cargo:rerun-if-changed=llvm-shim/zig_llvm.h");

        let llvm_config = env::var_os("LLVM_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("llvm-config"));

        let version = llvm_config_output(&llvm_config, &["--version"]);
        let major: u32 = version
            .split('.')
            .next()
            .and_then(|major| major.parse().ok())
            .unwrap_or_else(|| {
                panic!("could not read the LLVM version from `llvm-config --version`: {version}")
            });
        if major < LLVM_MAJOR {
            panic!(
                "the llvm-compile feature needs LLVM {LLVM_MAJOR}, but {} is LLVM {version}; \
                 point LLVM_CONFIG at LLVM {LLVM_MAJOR}'s llvm-config",
                llvm_config.display()
            );
        }
        if major > LLVM_MAJOR {
            println!(
                "cargo:warning=building the LLVM shim against LLVM {version}; only LLVM {LLVM_MAJOR} is tested"
            );
        }

        let link_static = env::var_os("LLVM_LINK_STATIC").is_some_and(|value| value != "0")
            || llvm_config_output(&llvm_config, &["--shared-mode"]) != "shared";
        let link_mode = if link_static {
            "--link-static"
        } else {
            "--link-shared"
        };
        let lib_dir = llvm_config_output(&llvm_config, &["--libdir"]);
        let cxxflags = llvm_config_output(&llvm_config, &["--cxxflags"]);
        let libs = llvm_config_output(&llvm_config, &[link_mode, "--libs"]);
        let system_libs = llvm_config_output(&llvm_config, &[link_mode, "--system-libs"]);

        let target = env::var("TARGET").unwrap_or_default();
        let msvc = target.contains("msvc");

        // The flags Roc's build.zig compiles zig_llvm.cpp with (`exe_cflags`
        // plus `-DNDEBUG=1`), on top of LLVM's own (include path, language
        // standard, defines).
        let mut build = cc::Build::new();
        build
            .cpp(true)
            .file("llvm-shim/zig_llvm.cpp")
            .include("llvm-shim")
            .warnings(false)
            .extra_warnings(false)
            .cpp_link_stdlib(None);
        for flag in cxxflags.split_whitespace() {
            build.flag(flag);
        }
        if !cxxflags.contains("NDEBUG") {
            build.define("NDEBUG", "1");
        }
        if !msvc {
            for flag in [
                "-fno-exceptions",
                "-fno-rtti",
                "-fno-stack-protector",
                "-fvisibility-inlines-hidden",
                "-Wno-type-limits",
                "-Wno-missing-braces",
                "-Wno-comment",
            ] {
                build.flag_if_supported(flag);
            }
        }
        build.compile("gleam_llvm_ir_zig_llvm");

        println!("cargo:rustc-link-search=native={lib_dir}");
        for lib in libs.split_whitespace() {
            link_lib(lib);
        }
        for lib in system_libs.split_whitespace() {
            link_lib(lib);
        }
        // After LLVM, which needs it too.
        if let Some(stdlib) = cxx_stdlib(&target) {
            println!("cargo:rustc-link-lib={stdlib}");
        }
        // Lets this package's tests and examples find a shared libLLVM
        // without LD_LIBRARY_PATH. Dependents add their own.
        if !link_static && !target.contains("windows") {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{lib_dir}");
        }
    }

    fn llvm_config_output(llvm_config: &Path, args: &[&str]) -> String {
        let output = Command::new(llvm_config)
            .args(args)
            .output()
            .unwrap_or_else(|error| {
                panic!(
                    "the llvm-compile feature needs LLVM {LLVM_MAJOR}'s llvm-config, on PATH or \
                     named by LLVM_CONFIG; could not run {}: {error}",
                    llvm_config.display()
                )
            });
        if !output.status.success() {
            panic!(
                "`{} {}` failed ({}):\n{}",
                llvm_config.display(),
                args.join(" "),
                output.status,
                String::from_utf8_lossy(&output.stderr)
            );
        }
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    /// Links one library as `llvm-config` names it: `-lfoo`, `foo.lib`
    /// (MSVC), or a path to a library file.
    fn link_lib(lib: &str) {
        if let Some(name) = lib.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={name}");
        } else if let Some(name) = lib.strip_suffix(".lib") {
            println!("cargo:rustc-link-lib={name}");
        } else {
            let path = Path::new(lib);
            let name = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(|stem| stem.strip_prefix("lib").unwrap_or(stem));
            match (path.parent(), name) {
                (Some(dir), Some(name)) if path.is_absolute() => {
                    println!("cargo:rustc-link-search=native={}", dir.display());
                    println!("cargo:rustc-link-lib={name}");
                }
                _ => println!("cargo:warning=ignoring LLVM link flag {lib}"),
            }
        }
    }

    /// The C++ standard library LLVM and the shim need, as the `cc` crate
    /// chooses it (`CXXSTDLIB` overrides).
    fn cxx_stdlib(target: &str) -> Option<String> {
        if let Ok(stdlib) = env::var("CXXSTDLIB") {
            return (!stdlib.is_empty()).then_some(stdlib);
        }
        if target.contains("msvc") {
            None
        } else if target.contains("apple")
            || target.contains("freebsd")
            || target.contains("openbsd")
            || target.contains("android")
        {
            Some("c++".into())
        } else {
            Some("stdc++".into())
        }
    }
}
