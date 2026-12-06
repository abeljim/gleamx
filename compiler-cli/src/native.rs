//! Linking programs for the native target with clang.
//!
//! `gleam build --target native` writes one LLVM bitcode file per module, the
//! packages' C FFI files and the C runtime into the build directory (see
//! `PackageCompiler::perform_native_codegen`). `gleam run` and `gleam test`
//! then write an entry module calling the main function, link everything into
//! an executable with clang, and run it; `gleam export native-executable`
//! links it without running it.
//!
//! The bitcode has no target triple, so it is linked for any supported
//! target: the host's, or `--triple`'s (see "Cross-compilation" in the design
//! document).

use std::collections::HashMap;

use camino::Utf8PathBuf;
use ecow::EcoString;
use gleam_core::{
    build::{Built, Mode, Origin, Target},
    config::NativeConfig,
    error::{Error, FileIoAction, FileKind, ShellCommandFailureReason},
    io::{Command, CommandExecutor, Stdio},
    native,
    paths::{self, ProjectPaths},
    type_::{PRELUDE_MODULE_NAME, Type, ValueConstructorVariant},
};
use gleam_llvm_ir::compile::{MIN_LLVM_MAJOR, driver::ToolVersion};

use crate::{
    NativeOptions,
    fs::{self, ProjectIO},
};

/// Environment variables naming the clang to link with, checked in order.
const CLANG_ENVIRONMENT_VARIABLES: [&str; 2] = ["GLEAM_CLANG", "CLANG"];

/// The programs tried, in order, when no environment variable names one.
const CLANG_PROGRAMS: [&str; 2] = ["clang", "clang-22"];

/// Set to `0` to link without link-time optimisation.
const LTO_ENVIRONMENT_VARIABLE: &str = "GLEAM_NATIVE_LTO";

/// A command line running executables, which `gleam run` and `gleam test`
/// put before the executable and its arguments: an emulator for another
/// target's, such as `qemu-aarch64 -L /usr/aarch64-linux-gnu`.
const RUNNER_ENVIRONMENT_VARIABLE: &str = "GLEAM_NATIVE_RUNNER";

/// Links the module `module`, whose `main` function is run, and returns the
/// command running the executable with `arguments`, through
/// `GLEAM_NATIVE_RUNNER` if set.
pub fn link_and_run_command(
    paths: &ProjectPaths,
    built: &Built,
    root_package: &str,
    module: &str,
    arguments: Vec<String>,
    native: &NativeOptions,
) -> Result<Command, Error> {
    let executable = link_executable(paths, built, root_package, module, native)?;
    let runner = std::env::var(RUNNER_ENVIRONMENT_VARIABLE).unwrap_or_default();
    let (program, args) = run_command(&runner, executable.to_string(), arguments);
    Ok(Command {
        program,
        args,
        env: vec![],
        cwd: None,
        stdio: Stdio::Inherit,
    })
}

/// The program and arguments running `executable` with `arguments` through
/// `runner`, a whitespace-separated command line (none when empty).
fn run_command(runner: &str, executable: String, arguments: Vec<String>) -> (String, Vec<String>) {
    let mut runner = runner.split_whitespace().map(String::from);
    match runner.next() {
        Some(program) => {
            let args = runner.chain([executable]).chain(arguments).collect();
            (program, args)
        }
        None => (executable, arguments),
    }
}

/// Writes the entry module and links the program running `module.main` for
/// `native`'s target, returning the path of the executable:
/// `build/dev/native/<root package>/_exe/[<triple>/]<module>`, with `/` in
/// the module name replaced by `@`.
pub fn link_executable(
    paths: &ProjectPaths,
    built: &Built,
    root_package: &str,
    module: &str,
    native: &NativeOptions,
) -> Result<Utf8PathBuf, Error> {
    let clang = find_clang()?;
    let target_directory = paths.build_directory_for_target(Mode::Dev, Target::Native);
    let entry_directory = paths
        .build_directory_for_package(Mode::Dev, Target::Native, root_package)
        .join("_exe");
    let executable_directory = match &native.triple {
        Some(triple) => entry_directory.join(triple_directory(triple)),
        None => entry_directory.clone(),
    };
    fs::mkdir(&executable_directory)?;

    // The entry module is the same for every target.
    let name = module.replace('/', "@");
    let entry = entry_directory.join(format!("{name}.entry.bc"));
    let tests = test_functions(paths, built, root_package);
    let main_returns_float = built
        .module_interfaces
        .get(module)
        .and_then(|interface| interface.values.get("main"))
        .is_some_and(|main| returns_float(&main.type_));
    fs::write_bytes(
        &entry,
        &native::entry_bitcode(module, main_returns_float, &tests),
    )?;
    let executable = executable_directory.join(&name);

    // `-g`: the C runtime and FFI files get debug info like the modules
    // (see "Debug info" in the design document).
    let libraries = library_flags(paths, built, native.triple.is_none())?;
    let mut args = vec!["-O2".into(), "-g".into(), "-Wno-override-module".into()];
    args.extend(target_flags(native));
    args.extend(libraries.compile);
    args.extend(lto_flags(&clang, native.triple.as_deref())?);
    args.extend(
        bitcode_files(paths, built)
            .into_iter()
            .map(|path| path.to_string()),
    );
    args.push(entry.to_string());
    args.extend(
        ffi_files(paths, built)
            .into_iter()
            .map(|path| path.to_string()),
    );
    args.push(
        target_directory
            .join(native::RUNTIME_C_FILE_NAME)
            .to_string(),
    );
    args.push(format!("-I{target_directory}"));
    args.push("-o".into());
    args.push(executable.to_string());
    args.extend(libraries.link);
    args.push("-lm".into());
    // The scheduler's monitor thread (see "Processes" in the design document).
    args.push("-pthread".into());

    let status = ProjectIO::new().exec(Command {
        program: clang.clone(),
        args,
        env: vec![],
        cwd: None,
        stdio: Stdio::Inherit,
    })?;
    if status != 0 {
        return Err(Error::ShellCommand {
            program: clang,
            reason: ShellCommandFailureReason::Unknown,
        });
    }
    Ok(executable)
}

/// Environment variable naming the pkg-config to run (`pkg-config` if
/// unset): for another target's libraries, a cross pkg-config.
const PKG_CONFIG_ENVIRONMENT_VARIABLE: &str = "PKG_CONFIG";

/// The flags for the libraries the packages' C files use.
#[derive(Debug, Default, PartialEq)]
struct LibraryFlags {
    /// For compiling the C files: include directories and definitions.
    compile: Vec<String>,
    /// For linking, after the files.
    link: Vec<String>,
}

/// The flags for the libraries the `[native]` sections of the packages in
/// the build ask for (see "Linking libraries" in the design document): each
/// package's pkg-config packages' `--cflags --libs`, or its `libraries` if
/// pkg-config fails for them (as when it is not installed). For the host
/// (`host`), the executable looks for libraries in pkg-config's library
/// directories when it runs (`-rpath`), as they may not be the system's,
/// such as Nix's or Homebrew's.
fn library_flags(paths: &ProjectPaths, built: &Built, host: bool) -> Result<LibraryFlags, Error> {
    let mut packages: Vec<&EcoString> = built
        .module_interfaces
        .values()
        .filter(|interface| interface.name != PRELUDE_MODULE_NAME)
        .map(|interface| &interface.package)
        .collect();
    packages.sort();
    packages.dedup();

    let mut flags = LibraryFlags::default();
    for package in packages {
        let path = artefact_directory(paths, package).join(native::LINK_CONFIG_FILE_NAME);
        if !path.is_file() {
            continue;
        }
        let config: NativeConfig =
            toml::from_str(&fs::read(&path)?).map_err(|error| Error::FileIo {
                kind: FileKind::File,
                action: FileIoAction::Parse,
                path: path.clone(),
                err: Some(error.to_string()),
            })?;
        let package_flags = match pkg_config_flags(&config.pkg_config) {
            Some(package_flags) => package_flags,
            None => LibraryFlags {
                compile: vec![],
                link: config
                    .libraries
                    .iter()
                    .map(|library| format!("-l{library}"))
                    .collect(),
            },
        };
        for flag in package_flags.compile {
            if !flags.compile.contains(&flag) {
                flags.compile.push(flag);
            }
        }
        for flag in package_flags.link {
            let rpath = match flag.strip_prefix("-L") {
                Some(directory) if host => Some(format!("-Wl,-rpath,{directory}")),
                _ => None,
            };
            for flag in std::iter::once(flag).chain(rpath) {
                if !flags.link.contains(&flag) {
                    flags.link.push(flag);
                }
            }
        }
    }
    Ok(flags)
}

/// pkg-config's flags for `packages`: `None` if there are none, or
/// pkg-config is missing or fails.
fn pkg_config_flags(packages: &[EcoString]) -> Option<LibraryFlags> {
    if packages.is_empty() {
        return None;
    }
    let program = std::env::var(PKG_CONFIG_ENVIRONMENT_VARIABLE)
        .ok()
        .filter(|program| !program.is_empty())
        .unwrap_or_else(|| "pkg-config".into());
    let run = |option: &str| {
        let output = std::process::Command::new(&program)
            .arg(option)
            .args(packages.iter().map(|package| package.as_str()))
            .output()
            .ok()
            .filter(|output| output.status.success())?;
        Some(
            String::from_utf8_lossy(&output.stdout)
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )
    };
    let flags = LibraryFlags {
        compile: run("--cflags")?,
        link: run("--libs")?,
    };
    tracing::trace!(?packages, ?flags, "pkg_config");
    Some(flags)
}

/// clang's flags for linking for `native`'s target and sysroot.
fn target_flags(native: &NativeOptions) -> Vec<String> {
    let triple = native
        .triple
        .iter()
        .map(|triple| format!("--target={triple}"));
    let sysroot = native
        .sysroot
        .iter()
        .map(|sysroot| format!("--sysroot={sysroot}"));
    triple.chain(sysroot).collect()
}

/// Checks that the native target supports `native`'s triple, before
/// building anything.
pub fn check_options(native: &NativeOptions) -> Result<(), Error> {
    match &native.triple {
        Some(triple) if !supported_triple(triple) => Err(Error::UnsupportedNativeTriple {
            triple: triple.clone(),
        }),
        _ => Ok(()),
    }
}

/// Whether the native target supports `triple`'s architecture: x86_64 or
/// aarch64. Words hold pointers and object headers are stored as
/// little-endian words, so it must be 64-bit and little-endian, and Gleam
/// functions rely on `tailcc` tail calls, which LLVM's other 64-bit backends
/// do not guarantee (RISC-V rejects `tailcc`, LoongArch, PowerPC and MIPS
/// compile such calls as ordinary calls).
fn supported_triple(triple: &str) -> bool {
    let architecture = triple.split('-').next().unwrap_or_default();
    matches!(
        architecture,
        "x86_64" | "amd64" | "aarch64" | "arm64" | "arm64e"
    )
}

/// The directory of `triple`'s executables: the triple, keeping only the
/// characters of a triple.
pub fn triple_directory(triple: &str) -> String {
    triple
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' if triple != ".." => c,
            _ => '_',
        })
        .collect()
}

/// Whether a function type returns a `Float`: such a function returns an
/// unboxed `Float`, and the entry module calls its `$boxed` wrapper.
fn returns_float(type_: &Type) -> bool {
    match type_ {
        Type::Fn { return_, .. } => return_.is_float(),
        _ => false,
    }
}

/// The public functions taking no arguments of the root package's test
/// modules, as (module, function, whether it returns a `Float`), in a stable
/// order. The entry module lists
/// them in `gleam_rt_tests` for test runners, as Erlang and JavaScript test
/// runners find them by reflection.
///
/// A module's `origin` is not kept in the build cache, so test modules are
/// found by their path.
fn test_functions(
    paths: &ProjectPaths,
    built: &Built,
    root_package: &str,
) -> Vec<(EcoString, EcoString, bool)> {
    let test_directory = paths.test_directory();
    let mut tests: Vec<_> = built
        .module_interfaces
        .values()
        .filter(|interface| {
            interface.package == root_package && interface.src_path.starts_with(&test_directory)
        })
        .flat_map(|interface| {
            interface.values.values().filter_map(|value| {
                if !value.publicity.is_importable() {
                    return None;
                }
                match &value.variant {
                    ValueConstructorVariant::ModuleFn {
                        name,
                        module,
                        arity: 0,
                        external_native: None,
                        ..
                    } if *module == interface.name => {
                        Some((module.clone(), name.clone(), returns_float(&value.type_)))
                    }
                    _ => None,
                }
            })
        })
        .collect();
    tests.sort();
    tests
}

/// The bitcode of every module in the build, in a stable order. Only modules
/// that are part of this build are linked, so stale files left in the build
/// directory by deleted modules are ignored.
fn bitcode_files(paths: &ProjectPaths, built: &Built) -> Vec<Utf8PathBuf> {
    let mut files: Vec<_> = built
        .module_interfaces
        .values()
        .filter(|interface| interface.name != PRELUDE_MODULE_NAME)
        .map(|interface| {
            artefact_directory(paths, &interface.package)
                .join(native::bitcode_file_name(&interface.name))
        })
        .collect();
    files.sort();
    files
}

/// The C files copied into the build directory of every package in the build.
/// The C files of every package's externals: the root package's, and the
/// ones in a dependency's `src` directory. A path dependency's `test` and
/// `dev` files are copied to its build directory too, but are not part of
/// it (its test runner's, say, would clash with the root package's).
fn ffi_files(paths: &ProjectPaths, built: &Built) -> Vec<Utf8PathBuf> {
    let mut source_directories: HashMap<&EcoString, Option<Utf8PathBuf>> = HashMap::new();
    for interface in built.module_interfaces.values() {
        if interface.name == PRELUDE_MODULE_NAME {
            continue;
        }
        let directory = source_directories.entry(&interface.package).or_default();
        if directory.is_none() && interface.origin == Origin::Src {
            *directory = interface
                .src_path
                .as_str()
                .strip_suffix(&format!("{}.gleam", interface.name))
                .map(|directory| paths.root().join(directory));
        }
    }
    let mut packages: Vec<_> = source_directories.into_iter().collect();
    packages.sort();

    let mut files: Vec<_> = packages
        .into_iter()
        .flat_map(|(package, source_directory)| {
            let artefacts = artefact_directory(paths, package);
            let root = *package == built.root_package.config.name;
            fs::native_files(&artefacts)
                .filter(|path| path.extension() == Some("c"))
                .filter(|path| {
                    root || source_directory.as_ref().is_none_or(|directory| {
                        path.strip_prefix(&artefacts)
                            .is_ok_and(|relative| directory.join(relative).is_file())
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect();
    files.sort();
    files
}

fn artefact_directory(paths: &ProjectPaths, package: &str) -> Utf8PathBuf {
    paths
        .build_directory_for_package(Mode::Dev, Target::Native, package)
        .join(paths::ARTEFACT_DIRECTORY_NAME)
}

/// The flags for link-time optimisation: `-flto -fuse-ld=lld` when the lld
/// clang would use reports LLVM 22 or newer, as it must read the bitcode,
/// and nothing otherwise. Optimising the whole program at once inlines
/// across modules and into the runtime, and only compiles the code that is
/// reachable from the entry module. `GLEAM_NATIVE_LTO=0` turns it off and
/// `GLEAM_NATIVE_LTO=1` makes a missing lld an error.
fn lto_flags(clang: &str, triple: Option<&str>) -> Result<Vec<String>, Error> {
    let setting = std::env::var(LTO_ENVIRONMENT_VARIABLE).unwrap_or_default();
    if setting == "0" {
        return Ok(vec![]);
    }
    let lld_program = lld_program(triple);
    let lld = match std::process::Command::new(clang)
        .arg(format!("-print-prog-name={lld_program}"))
        .output()
    {
        Ok(output) if output.status.success() => {
            Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        }
        _ => None,
    };
    let version = match &lld {
        Some(lld) => version_output(lld)?.and_then(|output| ToolVersion::parse(&output)),
        None => None,
    };
    tracing::trace!(?lld, ?version, "checking_lld_version");
    match version {
        Some(version) if version.major >= MIN_LLVM_MAJOR => {
            Ok(vec!["-flto".into(), "-fuse-ld=lld".into()])
        }
        _ if setting == "1" => Err(Error::ShellProgramNotFound {
            program: format!("{lld_program} (LLVM {MIN_LLVM_MAJOR} or newer)"),
            os: fs::get_os(),
        }),
        _ => Ok(vec![]),
    }
}

/// The name of the lld clang runs for `-fuse-ld=lld` when linking for
/// `triple` (the host when `None`).
fn lld_program(triple: Option<&str>) -> &'static str {
    let (apple, windows_msvc) = match triple {
        Some(triple) => {
            let os = triple.split('-').skip(1).collect::<Vec<_>>();
            let apple = os.iter().any(|part| {
                ["apple", "darwin", "macos", "ios"]
                    .iter()
                    .any(|name| part.starts_with(name))
            });
            // `x86_64-pc-windows` is MSVC, like `...-windows-msvc`;
            // `...-windows-gnu` (MinGW) uses ld.lld.
            let windows_msvc =
                os.contains(&"windows") && !os.iter().any(|part| part.starts_with("gnu"));
            (apple, windows_msvc)
        }
        None => (cfg!(target_os = "macos"), cfg!(windows)),
    };
    if apple {
        "ld64.lld"
    } else if windows_msvc {
        "lld-link"
    } else {
        "ld.lld"
    }
}

/// Finds a clang that can compile LLVM 22 bitcode: the one named by
/// `GLEAM_CLANG` or `CLANG`, or else the first of `clang` and `clang-22` on
/// `PATH`, checking its `--version`.
fn find_clang() -> Result<String, Error> {
    let from_environment = CLANG_ENVIRONMENT_VARIABLES.iter().find_map(|variable| {
        std::env::var(variable)
            .ok()
            .filter(|value| !value.is_empty())
    });
    let candidates: Vec<String> = match from_environment {
        Some(program) => vec![program],
        None => CLANG_PROGRAMS
            .iter()
            .map(|program| program.to_string())
            .collect(),
    };

    let mut too_old = None;
    for program in candidates {
        let Some(output) = version_output(&program)? else {
            continue;
        };
        match ToolVersion::parse(&output) {
            Some(version) if version.major >= MIN_LLVM_MAJOR => return Ok(program),
            version => {
                // An older `clang` may sit next to a `clang-22`, so keep
                // looking and only report it if nothing newer is found.
                _ = too_old.get_or_insert(Error::UnsupportedClangVersion {
                    program,
                    version: version.map(|version| version.line),
                });
            }
        }
    }

    Err(too_old.unwrap_or_else(|| Error::ShellProgramNotFound {
        program: "clang".into(),
        os: fs::get_os(),
    }))
}

/// The output of `program --version`, or `None` if there is no such program.
fn version_output(program: &str) -> Result<Option<String>, Error> {
    tracing::trace!(program, "checking_version");
    match std::process::Command::new(program)
        .arg("--version")
        .output()
    {
        Ok(output) => Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::ShellCommand {
            program: program.into(),
            reason: ShellCommandFailureReason::IoError(error.kind()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(triple: Option<&str>, sysroot: Option<&str>) -> NativeOptions {
        NativeOptions {
            triple: triple.map(String::from),
            sysroot: sysroot.map(Utf8PathBuf::from),
        }
    }

    #[test]
    fn target_flags_for_the_host() {
        assert!(target_flags(&options(None, None)).is_empty());
    }

    #[test]
    fn target_flags_for_a_triple_and_sysroot() {
        assert_eq!(
            target_flags(&options(Some("aarch64-linux-gnu"), Some("/sysroot"))),
            vec!["--target=aarch64-linux-gnu", "--sysroot=/sysroot"]
        );
    }

    #[test]
    fn lld_programs() {
        assert_eq!(lld_program(Some("aarch64-linux-gnu")), "ld.lld");
        assert_eq!(lld_program(Some("x86_64-unknown-linux-musl")), "ld.lld");
        assert_eq!(lld_program(Some("arm64-apple-macos")), "ld64.lld");
        assert_eq!(lld_program(Some("x86_64-apple-darwin23")), "ld64.lld");
        assert_eq!(lld_program(Some("aarch64-unknown-freebsd")), "ld.lld");
        assert_eq!(lld_program(Some("x86_64-pc-windows-msvc")), "lld-link");
        assert_eq!(lld_program(Some("x86_64-pc-windows")), "lld-link");
        assert_eq!(lld_program(Some("x86_64-w64-windows-gnu")), "ld.lld");
    }

    #[test]
    fn supported_triples() {
        assert!(supported_triple("x86_64-linux-gnu"));
        assert!(supported_triple("aarch64-apple-macos"));
        assert!(supported_triple("arm64-apple-macos"));
        assert!(supported_triple("arm64e-apple-ios"));
        assert!(!supported_triple("riscv64gc-unknown-linux-gnu"));
        assert!(!supported_triple("loongarch64-unknown-linux-gnu"));
        assert!(!supported_triple("powerpc64le-linux-gnu"));
        assert!(!supported_triple("i686-linux-gnu"));
        assert!(!supported_triple("armv7-unknown-linux-gnueabihf"));
        assert!(!supported_triple("arm64_32-apple-watchos"));
        assert!(!supported_triple("aarch64_be-linux-gnu"));
        assert!(!supported_triple("powerpc64-linux-gnu"));
        assert!(!supported_triple("s390x-linux-gnu"));
        assert!(!supported_triple("wasm32-wasi"));
    }

    #[test]
    fn triple_directories() {
        assert_eq!(triple_directory("aarch64-linux-gnu"), "aarch64-linux-gnu");
        assert_eq!(
            triple_directory("x86_64-apple-macos14.0"),
            "x86_64-apple-macos14.0"
        );
        assert_eq!(triple_directory("../x"), ".._x");
        assert_eq!(triple_directory(".."), "__");
    }

    #[test]
    fn run_commands() {
        let arguments = vec!["a".to_string(), "b c".to_string()];
        assert_eq!(
            run_command("", "exe".into(), arguments.clone()),
            ("exe".to_string(), arguments.clone())
        );
        assert_eq!(
            run_command(
                " qemu-aarch64  -L /usr/aarch64-linux-gnu ",
                "exe".into(),
                arguments
            ),
            (
                "qemu-aarch64".to_string(),
                vec![
                    "-L".to_string(),
                    "/usr/aarch64-linux-gnu".to_string(),
                    "exe".to_string(),
                    "a".to_string(),
                    "b c".to_string(),
                ]
            )
        );
    }
}
