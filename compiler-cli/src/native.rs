//! Linking programs for the native target with clang.
//!
//! `gleam build --target native` writes one LLVM bitcode file per module, the
//! packages' C FFI files and the C runtime into the build directory (see
//! `PackageCompiler::perform_native_codegen`). `gleam run` and `gleam test`
//! then write an entry module calling the main function, link everything into
//! an executable with clang, and run it.

use camino::Utf8PathBuf;
use ecow::EcoString;
use gleam_core::{
    build::{Built, Mode, Target},
    error::{Error, ShellCommandFailureReason},
    io::{Command, CommandExecutor, Stdio},
    native,
    paths::{self, ProjectPaths},
    type_::{PRELUDE_MODULE_NAME, Type, ValueConstructorVariant},
};
use gleam_llvm_ir::compile::{MIN_LLVM_MAJOR, driver::ToolVersion};

use crate::fs::{self, ProjectIO};

/// Environment variables naming the clang to link with, checked in order.
const CLANG_ENVIRONMENT_VARIABLES: [&str; 2] = ["GLEAM_CLANG", "CLANG"];

/// The programs tried, in order, when no environment variable names one.
const CLANG_PROGRAMS: [&str; 2] = ["clang", "clang-22"];

/// Set to `0` to link without link-time optimisation.
const LTO_ENVIRONMENT_VARIABLE: &str = "GLEAM_NATIVE_LTO";

/// Links the module `module`, whose `main` function is run, and returns the
/// command running the executable with `arguments`.
pub fn link_and_run_command(
    paths: &ProjectPaths,
    built: &Built,
    root_package: &str,
    module: &str,
    arguments: Vec<String>,
) -> Result<Command, Error> {
    let clang = find_clang()?;
    let executable = link(paths, built, &clang, root_package, module)?;
    Ok(Command {
        program: executable.to_string(),
        args: arguments,
        env: vec![],
        cwd: None,
        stdio: Stdio::Inherit,
    })
}

/// Writes the entry module and links the program running `module.main`,
/// returning the path of the executable:
/// `build/dev/native/<root package>/_exe/<module>`, with `/` in the module
/// name replaced by `@`.
fn link(
    paths: &ProjectPaths,
    built: &Built,
    clang: &str,
    root_package: &str,
    module: &str,
) -> Result<Utf8PathBuf, Error> {
    let target_directory = paths.build_directory_for_target(Mode::Dev, Target::Native);
    let executable_directory = paths
        .build_directory_for_package(Mode::Dev, Target::Native, root_package)
        .join("_exe");
    fs::mkdir(&executable_directory)?;

    let name = module.replace('/', "@");
    let entry = executable_directory.join(format!("{name}.entry.bc"));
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
    let mut args = vec!["-O2".into(), "-g".into(), "-Wno-override-module".into()];
    args.extend(lto_flags(clang)?);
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
    args.push("-lm".into());

    let status = ProjectIO::new().exec(Command {
        program: clang.into(),
        args,
        env: vec![],
        cwd: None,
        stdio: Stdio::Inherit,
    })?;
    if status != 0 {
        return Err(Error::ShellCommand {
            program: clang.into(),
            reason: ShellCommandFailureReason::Unknown,
        });
    }
    Ok(executable)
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
fn ffi_files(paths: &ProjectPaths, built: &Built) -> Vec<Utf8PathBuf> {
    let mut packages: Vec<_> = built
        .module_interfaces
        .values()
        .filter(|interface| interface.name != PRELUDE_MODULE_NAME)
        .map(|interface| &interface.package)
        .collect();
    packages.sort();
    packages.dedup();

    let mut files: Vec<_> = packages
        .into_iter()
        .flat_map(|package| {
            fs::native_files(&artefact_directory(paths, package))
                .filter(|path| path.extension() == Some("c"))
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
fn lto_flags(clang: &str) -> Result<Vec<String>, Error> {
    let setting = std::env::var(LTO_ENVIRONMENT_VARIABLE).unwrap_or_default();
    if setting == "0" {
        return Ok(vec![]);
    }
    let lld = match std::process::Command::new(clang)
        .arg(format!("-print-prog-name={}", lld_program()))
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
            program: format!("{} (LLVM {MIN_LLVM_MAJOR} or newer)", lld_program()),
            os: fs::get_os(),
        }),
        _ => Ok(vec![]),
    }
}

/// The name of the lld clang runs for `-fuse-ld=lld` on this platform.
fn lld_program() -> &'static str {
    if cfg!(target_os = "macos") {
        "ld64.lld"
    } else if cfg!(windows) {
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
