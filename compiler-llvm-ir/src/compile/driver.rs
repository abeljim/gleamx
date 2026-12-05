//! Compiling through an external LLVM tool, without linking LLVM.
//!
//! [`Driver`] writes the module (bitcode or textual IR) to a work directory
//! and runs `clang` or `llc` on it to produce an object file, assembly, an
//! executable or a shared library. `clang` links executables and shared
//! libraries itself; with `llc`, the object it emits is linked by a C compiler
//! driver ([`DriverOptions::linker`], `cc` by default).
//!
//! The tool is found on `PATH` (`clang`/`clang-22`, `llc`/`llc-22`) unless
//! [`DriverOptions::tool_path`] names it. [`Driver::new`] runs it with
//! `--version` and refuses anything older than LLVM [`MIN_LLVM_MAJOR`], the
//! release the bitcode targets.
//!
//! ```no_run
//! use gleam_llvm_ir::compile::driver::{Driver, DriverOptions, Input, OutputKind};
//! # fn words() -> Vec<u32> { Vec::new() }
//! let driver = Driver::new(DriverOptions::default())?;
//! driver.compile(Input::BitcodeWords(&words()), OutputKind::Executable, "hello".as_ref())?;
//! # Ok::<(), gleam_llvm_ir::compile::driver::DriverError>(())
//! ```
//!
//! On targets without processes (`wasm32`) every entry point returns
//! [`DriverError::Unsupported`].

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{CodeModel, MIN_LLVM_MAJOR, OptLevel, RelocModel, bitcode_bytes};

/// Which LLVM tool compiles the module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ToolKind {
    /// `clang`: runs the optimisation pipeline for [`DriverOptions::opt_level`]
    /// and can link.
    #[default]
    Clang,
    /// `llc`: code generation only (no IR optimisation passes); linking goes
    /// through [`DriverOptions::linker`].
    Llc,
}

impl ToolKind {
    /// The program names searched for on `PATH`, in order.
    pub fn program_names(self) -> &'static [&'static str] {
        match self {
            ToolKind::Clang => &["clang", "clang-22"],
            ToolKind::Llc => &["llc", "llc-22"],
        }
    }
}

impl fmt::Display for ToolKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ToolKind::Clang => "clang",
            ToolKind::Llc => "llc",
        })
    }
}

/// What to produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputKind {
    /// A relocatable object file.
    Object,
    /// Target assembly.
    Assembly,
    /// A linked executable.
    Executable,
    /// A linked shared library. Code is compiled as PIC unless
    /// [`DriverOptions::reloc_model`] says otherwise.
    SharedLibrary,
}

/// The module to compile.
#[derive(Clone, Copy, Debug)]
pub enum Input<'a> {
    /// Bitcode bytes.
    Bitcode(&'a [u8]),
    /// Bitcode as the little-endian words `Builder::to_bitcode` returns.
    BitcodeWords(&'a [u32]),
    /// Textual IR, as `Builder::print` writes it.
    Ir(&'a str),
    /// A `.bc` or `.ll` file already on disk (both tools detect which).
    File(&'a Path),
}

/// Options for [`Driver`]. `Default` gives clang from `PATH` at `-O2`.
#[derive(Clone, Debug, Default)]
pub struct DriverOptions {
    /// The tool that compiles the module.
    pub tool: ToolKind,
    /// Explicit path of the tool. `None` searches `PATH` for
    /// [`ToolKind::program_names`].
    pub tool_path: Option<PathBuf>,
    /// Target triple. `None` keeps the module's triple (or the tool's default
    /// when the module has none).
    pub triple: Option<String>,
    /// Target CPU (`-target-cpu` for clang, `-mcpu` for llc).
    pub cpu: Option<String>,
    /// LLVM target feature string, such as `+avx2,-sse4a`.
    pub features: Option<String>,
    pub opt_level: OptLevel,
    pub reloc_model: RelocModel,
    pub code_model: CodeModel,
    /// Extra arguments for the tool, after the ones the driver adds.
    pub extra_args: Vec<OsString>,
    /// Extra arguments for the link step (executables and shared libraries
    /// only): libraries, `-L` paths, linker flags.
    pub link_args: Vec<OsString>,
    /// The C compiler driver that links `llc`'s object. `None` uses `cc` from
    /// `PATH`. Unused with clang, which links itself.
    pub linker: Option<PathBuf>,
    /// Directory for the intermediate files (the written module, `llc`'s
    /// object), which are kept. `None` uses a fresh directory under the
    /// system temporary directory and removes it afterwards.
    pub work_dir: Option<PathBuf>,
}

/// The version an LLVM tool reports with `--version`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// The `--version` line the numbers were read from.
    pub line: String,
}

impl ToolVersion {
    /// Reads the version from `clang --version` (`clang version 22.1.8`),
    /// `llc --version` (`LLVM version 22.1.8`) or `ld.lld --version`
    /// (`LLD 22.1.8 (compatible with GNU linkers)`) output.
    pub fn parse(output: &str) -> Option<ToolVersion> {
        output.lines().find_map(|line| {
            let (_, rest) = line
                .split_once("clang version ")
                .or_else(|| line.split_once("LLVM version "))
                .or_else(|| line.split_once("LLD "))?;
            let mut parts = rest.split_whitespace().next()?.split('.').map(|part| {
                let digits =
                    part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                part[..digits].parse::<u32>().ok()
            });
            let major = parts.next()??;
            let minor = parts.next().flatten().unwrap_or(0);
            let patch = parts.next().flatten().unwrap_or(0);
            Some(ToolVersion {
                major,
                minor,
                patch,
                line: line.trim().to_owned(),
            })
        })
    }
}

impl fmt::Display for ToolVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// A located LLVM tool whose version was checked.
#[derive(Clone, Debug)]
pub struct Tool {
    kind: ToolKind,
    path: PathBuf,
    version: ToolVersion,
}

impl Tool {
    /// Finds `kind` on `PATH` and checks its version.
    pub fn find(kind: ToolKind) -> Result<Tool, DriverError> {
        ensure_processes()?;
        let names = kind.program_names();
        let path = names
            .iter()
            .find_map(|name| find_on_path(name))
            .ok_or_else(|| DriverError::NotFound {
                tool: kind.to_string(),
                searched: names.join(", "),
            })?;
        Tool::at(kind, path)
    }

    /// Uses the tool at `path` (a bare name is looked up on `PATH` by the
    /// operating system) and checks its version.
    pub fn at(kind: ToolKind, path: impl Into<PathBuf>) -> Result<Tool, DriverError> {
        ensure_processes()?;
        let path = path.into();
        let output = Command::new(&path)
            .arg("--version")
            .output()
            .map_err(|source| {
                if source.kind() == io::ErrorKind::NotFound {
                    DriverError::ToolMissing { path: path.clone() }
                } else {
                    DriverError::Spawn {
                        path: path.clone(),
                        source,
                    }
                }
            })?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let version = ToolVersion::parse(&stdout).ok_or_else(|| DriverError::UnknownVersion {
            path: path.clone(),
            output: format!("{stdout}{}", String::from_utf8_lossy(&output.stderr)),
        })?;
        if version.major < MIN_LLVM_MAJOR {
            return Err(DriverError::TooOld { path, version });
        }
        Ok(Tool {
            kind,
            path,
            version,
        })
    }

    pub fn kind(&self) -> ToolKind {
        self.kind
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn version(&self) -> &ToolVersion {
        &self.version
    }
}

/// The result of a successful [`Driver::compile`].
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The output file.
    pub path: PathBuf,
    /// Every command that ran, as shell-like text.
    pub commands: Vec<String>,
    /// What the commands wrote to stderr (warnings).
    pub stderr: String,
}

/// Errors from [`Driver`] and [`Tool`].
#[derive(Debug, thiserror::Error)]
pub enum DriverError {
    #[error(
        "compiling with an external LLVM tool needs processes, which this platform does not have"
    )]
    Unsupported,
    #[error(
        "{tool} was not found on PATH (looked for {searched}); install LLVM {MIN_LLVM_MAJOR} or newer, or set DriverOptions::tool_path"
    )]
    NotFound { tool: String, searched: String },
    #[error(
        "{} does not exist; install LLVM {MIN_LLVM_MAJOR} or newer, or correct DriverOptions::tool_path",
        path.display()
    )]
    ToolMissing { path: PathBuf },
    #[error("no linker for llc's object: cc was not found on PATH; set DriverOptions::linker")]
    LinkerNotFound,
    #[error("could not run {}: {source}", path.display())]
    Spawn { path: PathBuf, source: io::Error },
    #[error(
        "could not read the LLVM version of {} from its `--version` output:\n{output}",
        path.display()
    )]
    UnknownVersion { path: PathBuf, output: String },
    #[error(
        "{} is LLVM {version} (`{}`), but the bitcode targets LLVM {MIN_LLVM_MAJOR}; install LLVM {MIN_LLVM_MAJOR} or newer",
        path.display(),
        version.line
    )]
    TooOld { path: PathBuf, version: ToolVersion },
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("`{command}` failed ({status}):\n{stderr}")]
    Failed {
        command: String,
        status: String,
        stderr: String,
    },
}

/// Runs `clang` or `llc` on modules. See the module documentation.
#[derive(Clone, Debug)]
pub struct Driver {
    tool: Tool,
    options: DriverOptions,
}

impl Driver {
    /// Locates the tool the options select and checks its version.
    pub fn new(options: DriverOptions) -> Result<Driver, DriverError> {
        let tool = match &options.tool_path {
            Some(path) => Tool::at(options.tool, path.clone())?,
            None => Tool::find(options.tool)?,
        };
        Ok(Driver { tool, options })
    }

    pub fn tool(&self) -> &Tool {
        &self.tool
    }

    pub fn options(&self) -> &DriverOptions {
        &self.options
    }

    /// Compiles `input` into `output` (a path that is created or replaced).
    pub fn compile(
        &self,
        input: Input<'_>,
        kind: OutputKind,
        output: &Path,
    ) -> Result<Compiled, DriverError> {
        ensure_processes()?;
        let work = WorkDir::new(self.options.work_dir.as_deref())?;
        let input_path = match input {
            Input::Bitcode(bytes) => work.write("input.bc", bytes)?,
            Input::BitcodeWords(words) => work.write("input.bc", &bitcode_bytes(words))?,
            Input::Ir(text) => work.write("input.ll", text.as_bytes())?,
            Input::File(path) => path.to_path_buf(),
        };
        let mut compiled = Compiled {
            path: output.to_path_buf(),
            commands: Vec::new(),
            stderr: String::new(),
        };
        match self.tool.kind {
            ToolKind::Clang => {
                let args = self.clang_args(&input_path, kind, output);
                run(&self.tool.path, &args, &mut compiled)?;
            }
            ToolKind::Llc => match kind {
                OutputKind::Object | OutputKind::Assembly => {
                    let args = self.llc_args(&input_path, kind, output);
                    run(&self.tool.path, &args, &mut compiled)?;
                }
                OutputKind::Executable | OutputKind::SharedLibrary => {
                    let object = work.path.join("output.o");
                    let args = self.llc_args(&input_path, kind, &object);
                    run(&self.tool.path, &args, &mut compiled)?;
                    let linker = match &self.options.linker {
                        Some(linker) => linker.clone(),
                        None => find_on_path("cc").ok_or(DriverError::LinkerNotFound)?,
                    };
                    let mut args: Vec<OsString> = vec![object.into()];
                    if kind == OutputKind::SharedLibrary {
                        args.push("-shared".into());
                    }
                    args.push("-o".into());
                    args.push(output.into());
                    args.extend(self.options.link_args.iter().cloned());
                    run(&linker, &args, &mut compiled)?;
                }
            },
        }
        Ok(compiled)
    }

    /// The reloc model to compile with: PIC for anything that is linked when
    /// the options leave the model to the target, since the linker may build
    /// a PIE or a shared library.
    fn reloc_model(&self, kind: OutputKind) -> RelocModel {
        match (self.options.reloc_model, kind) {
            (RelocModel::Default, OutputKind::SharedLibrary) => RelocModel::Pic,
            (RelocModel::Default, OutputKind::Executable) if self.tool.kind == ToolKind::Llc => {
                RelocModel::Pic
            }
            (model, _) => model,
        }
    }

    fn clang_args(&self, input: &Path, kind: OutputKind, output: &Path) -> Vec<OsString> {
        let options = &self.options;
        let mut args: Vec<OsString> = Vec::new();
        if let Some(triple) = &options.triple {
            args.push(format!("--target={triple}").into());
        }
        // `-target-cpu`/`-target-feature` are the cc1 options behind every
        // target's `-march`/`-mcpu` spelling, so they take LLVM's names on
        // any target, as the in-process target machine does.
        if let Some(cpu) = &options.cpu {
            args.extend(["-Xclang", "-target-cpu", "-Xclang"].map(OsString::from));
            args.push(cpu.into());
        }
        for feature in feature_list(options.features.as_deref()) {
            args.extend(["-Xclang", "-target-feature", "-Xclang"].map(OsString::from));
            args.push(feature.into());
        }
        args.push(options.opt_level.clang_flag().into());
        args.extend(
            self.reloc_model(kind)
                .clang_flags()
                .iter()
                .map(OsString::from),
        );
        if let Some(model) = options.code_model.name() {
            args.push(format!("-mcmodel={model}").into());
        }
        match kind {
            OutputKind::Object => args.push("-c".into()),
            OutputKind::Assembly => args.push("-S".into()),
            OutputKind::Executable => {}
            OutputKind::SharedLibrary => args.push("-shared".into()),
        }
        // `-x ir` reads both textual IR and bitcode whatever the extension;
        // `-x none` restores detection for inputs in `link_args`.
        args.extend(["-x", "ir"].map(OsString::from));
        args.push(input.into());
        args.extend(["-x", "none", "-o"].map(OsString::from));
        args.push(output.into());
        args.extend(options.extra_args.iter().cloned());
        if matches!(kind, OutputKind::Executable | OutputKind::SharedLibrary) {
            args.extend(options.link_args.iter().cloned());
        }
        args
    }

    fn llc_args(&self, input: &Path, kind: OutputKind, output: &Path) -> Vec<OsString> {
        let options = &self.options;
        let mut args: Vec<OsString> = Vec::new();
        if let Some(triple) = &options.triple {
            args.push(format!("-mtriple={triple}").into());
        }
        if let Some(cpu) = &options.cpu {
            args.push(format!("-mcpu={cpu}").into());
        }
        if let Some(features) = &options.features {
            args.push(format!("-mattr={features}").into());
        }
        args.push(format!("-O{}", options.opt_level.codegen_level()).into());
        if let Some(model) = self.reloc_model(kind).llc_name() {
            args.push(format!("--relocation-model={model}").into());
        }
        if let Some(model) = options.code_model.name() {
            args.push(format!("--code-model={model}").into());
        }
        args.push(
            match kind {
                OutputKind::Assembly => "-filetype=asm",
                _ => "-filetype=obj",
            }
            .into(),
        );
        args.push(input.into());
        args.push("-o".into());
        args.push(output.into());
        args.extend(options.extra_args.iter().cloned());
        args
    }
}

/// The comma-separated entries of an LLVM feature string.
fn feature_list(features: Option<&str>) -> impl Iterator<Item = &str> {
    features
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|feature| !feature.is_empty())
}

fn ensure_processes() -> Result<(), DriverError> {
    if cfg!(target_family = "wasm") {
        Err(DriverError::Unsupported)
    } else {
        Ok(())
    }
}

/// Runs `program args`, recording the command and its stderr in `compiled`.
fn run(program: &Path, args: &[OsString], compiled: &mut Compiled) -> Result<(), DriverError> {
    let command = command_line(program, args);
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|source| DriverError::Spawn {
            path: program.to_path_buf(),
            source,
        })?;
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        return Err(DriverError::Failed {
            command,
            status: output.status.to_string(),
            stderr,
        });
    }
    compiled.commands.push(command);
    compiled.stderr.push_str(&stderr);
    Ok(())
}

fn command_line(program: &Path, args: &[OsString]) -> String {
    let mut line = quote(program.as_os_str());
    for arg in args {
        line.push(' ');
        line.push_str(&quote(arg));
    }
    line
}

fn quote(arg: &OsStr) -> String {
    let text = arg.to_string_lossy();
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=+,:@".contains(c))
    {
        text.into_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// Searches `PATH` for an executable called `name` (plus `.exe` on Windows).
pub fn find_on_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths).find_map(|dir| {
        let candidates = [
            dir.join(name),
            dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
        ];
        candidates.into_iter().find(|path| is_executable(path))
    })
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// The directory holding the intermediate files of one compile. A directory
/// the driver created is removed when this is dropped.
struct WorkDir {
    path: PathBuf,
    owned: bool,
}

impl WorkDir {
    fn new(dir: Option<&Path>) -> Result<WorkDir, DriverError> {
        if let Some(dir) = dir {
            std::fs::create_dir_all(dir).map_err(|source| DriverError::Io {
                path: dir.to_path_buf(),
                source,
            })?;
            return Ok(WorkDir {
                path: dir.to_path_buf(),
                owned: false,
            });
        }
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        loop {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.subsec_nanos())
                .unwrap_or(0);
            let path = base.join(format!(
                "gleam-llvm-ir-{}-{nanos}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(WorkDir { path, owned: true }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(source) => return Err(DriverError::Io { path, source }),
            }
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, DriverError> {
        let path = self.path.join(name);
        std::fs::write(&path, bytes).map_err(|source| DriverError::Io {
            path: path.clone(),
            source,
        })?;
        Ok(path)
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        if self.owned {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clang_version() {
        let output =
            "clang version 22.1.8\nTarget: x86_64-unknown-linux-gnu\nThread model: posix\n";
        let version = ToolVersion::parse(output).unwrap();
        assert_eq!((version.major, version.minor, version.patch), (22, 1, 8));
        assert_eq!(version.line, "clang version 22.1.8");
    }

    #[test]
    fn parses_llc_version() {
        let output = "LLVM (http://llvm.org/):\n  LLVM version 22.1.0git\n  Optimized build.\n";
        let version = ToolVersion::parse(output).unwrap();
        assert_eq!((version.major, version.minor, version.patch), (22, 1, 0));
    }

    #[test]
    fn parses_lld_version() {
        let output = "LLD 22.1.8 (compatible with GNU linkers)\n";
        let version = ToolVersion::parse(output).unwrap();
        assert_eq!((version.major, version.minor, version.patch), (22, 1, 8));
        let homebrew = "Homebrew LLD 22.1.0\n";
        assert_eq!(ToolVersion::parse(homebrew).unwrap().major, 22);
    }

    #[test]
    fn parses_vendor_versions() {
        let apple =
            "Apple clang version 17.0.0 (clang-1700.0.13.5)\nTarget: arm64-apple-darwin24.5.0\n";
        assert_eq!(ToolVersion::parse(apple).unwrap().major, 17);
        let debian = "Debian clang version 22.0.0-++20251201+1 (1~exp1)\n";
        assert_eq!(ToolVersion::parse(debian).unwrap().major, 22);
        assert_eq!(ToolVersion::parse("gcc (GCC) 15.3.0\n"), None);
    }

    #[test]
    fn splits_features() {
        let features: Vec<_> = feature_list(Some("+avx2, -sse4a,,+bmi")).collect();
        assert_eq!(features, ["+avx2", "-sse4a", "+bmi"]);
        assert_eq!(feature_list(None).count(), 0);
    }

    #[test]
    fn quotes_command_lines() {
        let args = [
            OsString::from("-O2"),
            OsString::from("a b"),
            OsString::from("it's"),
        ];
        assert_eq!(
            command_line(Path::new("/usr/bin/clang"), &args),
            r"/usr/bin/clang -O2 'a b' 'it'\''s'"
        );
    }

    #[test]
    fn missing_tool_is_a_clean_error() {
        let error = Tool::at(ToolKind::Clang, "/nonexistent/gleam-llvm-ir/clang").unwrap_err();
        if cfg!(target_family = "wasm") {
            assert!(matches!(error, DriverError::Unsupported));
        } else {
            assert!(matches!(error, DriverError::ToolMissing { .. }), "{error}");
        }
    }
}
