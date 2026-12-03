//! Module target options and LLVM target triples (Builder.zig 82-383).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use std::collections::BTreeSet;
use std::fmt::Write as _;

/// `Builder.Options`.
///
/// Upstream's `allocator` field is dropped (the port uses the global
/// allocator), and `target` has no default: Zig defaults it to
/// `&builtin.target`, the compilation host, which has no Rust equivalent here.
#[derive(Clone, Copy, Debug)]
pub struct Options<'a> {
    /// Zig default: `true`.
    pub strip: bool,
    /// Zig default: empty.
    pub name: &'a [u8],
    pub target: &'a Target,
    /// Overrides the target triple derived from `target` when non-empty.
    /// Zig default: empty.
    // zig: reference/Builder.zig:115 Options.triple (Roc addition)
    pub triple: &'a [u8],
    /// Overrides the data layout derived from `target` when non-empty.
    /// Zig default: empty.
    // zig: reference/Builder.zig:117 Options.data_layout (Roc addition)
    pub data_layout: &'a [u8],
    /// DWARF source language code for compile units. Upstream hardcodes C99;
    /// Roc uses 0x49 (DW_LANG_Roc).
    /// Zig default: `std.dwarf.LANG.C99` ([`DW_LANG_C99`]).
    // zig: reference/Builder.zig:120 Options.dwarf_source_language (Roc addition)
    pub dwarf_source_language: u16,
}

/// `std.dwarf.LANG.C99`, the default `Options.dwarf_source_language`.
pub const DW_LANG_C99: u16 = 0x0c;

impl<'a> Options<'a> {
    /// `.{ .target = target }`: the options with every Zig field default
    /// (`strip = true`, no name, no triple or data layout override, C99 as
    /// the DWARF source language). Override fields with struct update syntax:
    /// `Options { strip: false, ..Options::new(&target) }`.
    pub fn new(target: &'a Target) -> Options<'a> {
        Options {
            strip: true,
            name: &[],
            target,
            triple: &[],
            data_layout: &[],
            dwarf_source_language: DW_LANG_C99,
        }
    }
}

impl Builder {
    // zig: Builder.zig:89 subArchName
    pub(crate) fn sub_arch_name(
        target: &Target,
        family: TargetCpuArchFamily,
        mappings: &[(&str, &'static str)],
    ) -> Option<&'static str> {
        for mapping in mappings {
            if target.cpu.has(family, mapping.0) {
                return Some(mapping.1);
            }
        }

        None
    }

    // zig: Builder.zig:97 tripleForTarget
    pub fn triple_for_target(target: &Target) -> Vec<u8> {
        let mut llvm_triple = std::string::String::new();

        use TargetCpuArch as A;
        let llvm_arch = match target.cpu.arch {
            A::Arm => "arm",
            A::Armeb => "armeb",
            A::Aarch64 => {
                if target.abi == TargetAbi::Ilp32 {
                    "aarch64_32"
                } else {
                    "aarch64"
                }
            }
            A::Aarch64Be => "aarch64_be",
            A::Arc => "arc",
            A::Avr => "avr",
            A::Bpfel => "bpfel",
            A::Bpfeb => "bpfeb",
            A::Csky => "csky",
            A::Hexagon => "hexagon",
            A::Loongarch32 => "loongarch32",
            A::Loongarch64 => "loongarch64",
            A::M68k => "m68k",
            // MIPS sub-architectures are a bit irregular, so we handle them manually here.
            A::Mips => {
                if target.cpu.has(TargetCpuArchFamily::Mips, "mips32r6") {
                    "mipsisa32r6"
                } else {
                    "mips"
                }
            }
            A::Mipsel => {
                if target.cpu.has(TargetCpuArchFamily::Mips, "mips32r6") {
                    "mipsisa32r6el"
                } else {
                    "mipsel"
                }
            }
            A::Mips64 => {
                if target.cpu.has(TargetCpuArchFamily::Mips, "mips64r6") {
                    "mipsisa64r6"
                } else {
                    "mips64"
                }
            }
            A::Mips64el => {
                if target.cpu.has(TargetCpuArchFamily::Mips, "mips64r6") {
                    "mipsisa64r6el"
                } else {
                    "mips64el"
                }
            }
            A::Msp430 => "msp430",
            A::Powerpc => "powerpc",
            A::Powerpcle => "powerpcle",
            A::Powerpc64 => "powerpc64",
            A::Powerpc64le => "powerpc64le",
            A::Amdgcn => "amdgcn",
            A::Riscv32 => "riscv32",
            A::Riscv32be => "riscv32be",
            A::Riscv64 => "riscv64",
            A::Riscv64be => "riscv64be",
            A::Sparc => "sparc",
            A::Sparc64 => "sparc64",
            A::S390x => "s390x",
            A::Thumb => "thumb",
            A::Thumbeb => "thumbeb",
            A::X86 => "i386",
            A::X86_64 => "x86_64",
            A::Xcore => "xcore",
            A::Xtensa => "xtensa",
            A::Nvptx => "nvptx",
            A::Nvptx64 => "nvptx64",
            A::Spirv32 => match target.os.tag {
                TargetOsTag::Vulkan | TargetOsTag::Opengl => "spirv",
                _ => "spirv32",
            },
            A::Spirv64 => "spirv64",
            A::Lanai => "lanai",
            A::Wasm32 => "wasm32",
            A::Wasm64 => "wasm64",
            A::Ve => "ve",

            A::Alpha
            | A::Arceb
            | A::Ez80
            | A::Hppa
            | A::Hppa64
            | A::Kalimba
            | A::Kvx
            | A::M88k
            | A::Microblaze
            | A::Microblazeel
            | A::Or1k
            | A::Propeller
            | A::Sh
            | A::Sheb
            | A::Spork8
            | A::X86_16
            | A::Xtensaeb => unreachable!(), // Gated by hasLlvmSupport().
        };

        llvm_triple.push_str(llvm_arch);

        let llvm_sub_arch: Option<&'static str> = match target.cpu.arch {
            A::Arm | A::Armeb | A::Thumb | A::Thumbeb => Builder::sub_arch_name(
                target,
                TargetCpuArchFamily::Arm,
                &[
                    ("v4t", "v4t"),
                    ("v5t", "v5t"),
                    ("v5te", "v5te"),
                    ("v5tej", "v5tej"),
                    ("v6", "v6"),
                    ("v6k", "v6k"),
                    ("v6kz", "v6kz"),
                    ("v6m", "v6m"),
                    ("v6t2", "v6t2"),
                    ("v7a", "v7a"),
                    ("v7em", "v7em"),
                    ("v7m", "v7m"),
                    ("v7r", "v7r"),
                    ("v7ve", "v7ve"),
                    ("v8a", "v8a"),
                    ("v8_1a", "v8.1a"),
                    ("v8_2a", "v8.2a"),
                    ("v8_3a", "v8.3a"),
                    ("v8_4a", "v8.4a"),
                    ("v8_5a", "v8.5a"),
                    ("v8_6a", "v8.6a"),
                    ("v8_7a", "v8.7a"),
                    ("v8_8a", "v8.8a"),
                    ("v8_9a", "v8.9a"),
                    ("v8m", "v8m.base"),
                    ("v8m_main", "v8m.main"),
                    ("v8_1m_main", "v8.1m.main"),
                    ("v8r", "v8r"),
                    ("v9a", "v9a"),
                    ("v9_1a", "v9.1a"),
                    ("v9_2a", "v9.2a"),
                    ("v9_3a", "v9.3a"),
                    ("v9_4a", "v9.4a"),
                    ("v9_5a", "v9.5a"),
                    ("v9_6a", "v9.6a"),
                    ("v9_7a", "v9.7a"),
                ],
            ),
            A::Powerpc => {
                Builder::sub_arch_name(target, TargetCpuArchFamily::Powerpc, &[("spe", "spe")])
            }
            A::Spirv32 | A::Spirv64 => Builder::sub_arch_name(
                target,
                TargetCpuArchFamily::Spirv,
                &[
                    ("v1_6", "1.6"),
                    ("v1_5", "1.5"),
                    ("v1_4", "1.4"),
                    ("v1_3", "1.3"),
                    ("v1_2", "1.2"),
                    ("v1_1", "1.1"),
                ],
            ),
            _ => None,
        };

        if let Some(sub) = llvm_sub_arch {
            llvm_triple.push_str(sub);
        }
        llvm_triple.push('-');

        use TargetOsTag as O;
        llvm_triple.push_str(match target.os.tag {
            O::Driverkit
            | O::Ios
            | O::Maccatalyst
            | O::Macos
            | O::Tvos
            | O::Visionos
            | O::Watchos => "apple",
            O::Ps4 | O::Ps5 => "scei",
            O::Amdhsa | O::Amdpal => "amd",
            O::Cuda | O::Nvcl => "nvidia",
            O::Mesa3d => "mesa",
            _ => "unknown",
        });
        llvm_triple.push('-');

        let llvm_os = match target.os.tag {
            O::Dragonfly => "dragonfly",
            O::Freebsd => "freebsd",
            O::Fuchsia => "fuchsia",
            O::Linux => "linux",
            O::Netbsd => "netbsd",
            O::Openbsd => "openbsd",
            O::Illumos => "solaris",
            O::Windows | O::Uefi => "windows",
            O::Haiku => "haiku",
            O::Rtems => "rtems",
            O::Cuda => "cuda",
            O::Nvcl => "nvcl",
            O::Amdhsa => "amdhsa",
            O::Ps3 => "lv2",
            O::Ps4 => "ps4",
            O::Ps5 => "ps5",
            O::Mesa3d => "mesa3d",
            O::Amdpal => "amdpal",
            O::Hermit => "hermit",
            O::Hurd => "hurd",
            O::Wasi => "wasi",
            O::Emscripten => "emscripten",
            O::Macos => "macosx",
            O::Ios | O::Maccatalyst => "ios",
            O::Tvos => "tvos",
            O::Watchos => "watchos",
            O::Driverkit => "driverkit",
            O::Visionos => "xros",
            O::Serenity => "serenity",
            O::Vulkan => "vulkan",
            O::Managarm => "managarm",

            O::Contiki
            | O::Freestanding
            | O::Opencl // https://llvm.org/docs/SPIRVUsage.html#target-triples
            | O::Opengl
            | O::Other
            | O::Plan9
            | O::Psx
            | O::Psp
            | O::Vita
            | O::Tios
            | O::ThreeDs
            | O::Wiiu
            | O::Switch
            | O::Gba
            | O::Ashetos => "unknown",
        };
        llvm_triple.push_str(llvm_os);

        match target.os.version_range() {
            TargetOsVersionRange::None | TargetOsVersionRange::Windows(_) => {}
            TargetOsVersionRange::Semver(ver) => {
                if target.os.tag == O::Wasi && ver.min.major == 0 {
                    write!(llvm_triple, "p{}", ver.min.minor).unwrap();
                } else if target.os.tag != O::Amdhsa {
                    write!(
                        llvm_triple,
                        "{}.{}.{}",
                        ver.min.major, ver.min.minor, ver.min.patch
                    )
                    .unwrap();
                }
            }
            TargetOsVersionRange::Linux(ver) => {
                let min = ver.range.min;
                write!(llvm_triple, "{}.{}.{}", min.major, min.minor, min.patch).unwrap();
            }
            TargetOsVersionRange::Hurd(ver) => {
                let min = ver.range.min;
                write!(llvm_triple, "{}.{}.{}", min.major, min.minor, min.patch).unwrap();
            }
        }
        llvm_triple.push('-');

        use TargetAbi as Abi;
        let llvm_abi = match target.abi {
            Abi::None => {
                if target.os.tag == O::Maccatalyst {
                    "macabi"
                } else {
                    "unknown"
                }
            }
            Abi::Gnu => "gnu",
            Abi::Gnuabin32 => "gnuabin32",
            Abi::Gnuabi64 => "gnuabi64",
            Abi::Gnueabi => "gnueabi",
            Abi::Gnueabihf => "gnueabihf",
            Abi::Gnuf32 => "gnuf32",
            Abi::Gnusf => "gnusf",
            Abi::Gnux32 => "gnux32",
            Abi::Ilp32 => "unknown",
            Abi::Eabi => "eabi",
            Abi::Eabihf => "eabihf",
            Abi::Abin32 => "unknown",
            Abi::X32 => "muslx32", // https://github.com/ziglang/zig/issues/25649
            Abi::Android => "android",
            Abi::Androideabi => "androideabi",
            Abi::Musl => match target.os.tag {
                // For WASI/Emscripten, "musl" refers to the libc, not really the ABI.
                // "unknown" provides better compatibility with LLVM-based tooling for these targets.
                O::Wasi | O::Emscripten => "unknown",
                _ => "musl",
            },
            Abi::Muslabin32 => "muslabin32",
            Abi::Muslabi64 => "muslabi64",
            Abi::Musleabi => "musleabi",
            Abi::Musleabihf => "musleabihf",
            Abi::Muslf32 => "muslf32",
            Abi::Muslsf => "muslsf",
            Abi::Muslx32 => "muslx32",
            Abi::Msvc => "msvc",
            Abi::Itanium => "itanium",
            Abi::Simulator => "simulator",
            Abi::Ohos | Abi::Ohoseabi => "ohos",
            Abi::Call0 => "unknown",
        };
        llvm_triple.push_str(llvm_abi);

        match target.os.version_range() {
            TargetOsVersionRange::None
            | TargetOsVersionRange::Semver(_)
            | TargetOsVersionRange::Windows(_) => {}
            TargetOsVersionRange::Hurd(ver) => {
                if target.abi.is_gnu() {
                    let glibc = ver.glibc;
                    write!(
                        llvm_triple,
                        "{}.{}.{}",
                        glibc.major, glibc.minor, glibc.patch
                    )
                    .unwrap();
                }
            }
            TargetOsVersionRange::Linux(ver) => {
                if target.abi.is_gnu() {
                    let glibc = ver.glibc;
                    write!(
                        llvm_triple,
                        "{}.{}.{}",
                        glibc.major, glibc.minor, glibc.patch
                    )
                    .unwrap();
                } else if target.abi.is_android() {
                    write!(llvm_triple, "{}", ver.android).unwrap();
                }
            }
        }

        llvm_triple.into_bytes()
    }
}

// Rust model of the subset of `std.Target` (Zig 0.17.1, `lib/std/Target.zig`)
// read by `tripleForTarget`, `subArchName` and `DataLayout.stringForTarget`.

/// `std.Target` (the fields the builder reads).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Target {
    pub cpu: TargetCpu,
    pub os: TargetOs,
    pub abi: TargetAbi,
    pub ofmt: TargetObjectFormat,
}

impl Target {
    /// `x86_64-linux-gnu` with Zig's default OS version range for that target
    /// (Linux 5.10.0, glibc 2.31.0) and no CPU features consulted by the builder.
    pub fn x86_64_linux_gnu() -> Target {
        Target {
            cpu: TargetCpu {
                arch: TargetCpuArch::X86_64,
                features: BTreeSet::new(),
            },
            os: TargetOs {
                tag: TargetOsTag::Linux,
                version_range: TargetOsVersionRange::Linux(TargetOsLinuxVersionRange {
                    range: SemanticVersionRange {
                        min: SemanticVersion::new(5, 10, 0),
                        max: SemanticVersion::new(7, 2, 0),
                    },
                    glibc: SemanticVersion::new(2, 31, 0),
                    android: 29,
                }),
            },
            abi: TargetAbi::Gnu,
            ofmt: TargetObjectFormat::Elf,
        }
    }
}

/// `std.Target.Cpu`. Features are modelled as the set of enabled feature tag
/// names (`@tagName` of the arch family's `Feature` enum, e.g. `"v7a"`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TargetCpu {
    pub arch: TargetCpuArch,
    pub features: BTreeSet<std::string::String>,
}

impl TargetCpu {
    /// `Cpu.has`: true if `feature` (a feature tag name of `family`) is enabled.
    pub fn has(&self, family: TargetCpuArchFamily, feature: &str) -> bool {
        if family != self.arch.family() {
            return false;
        }
        self.features.contains(feature)
    }
}

/// `std.Target.Os` with its version range already tagged (`Os.versionRange()`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TargetOs {
    pub tag: TargetOsTag,
    pub version_range: TargetOsVersionRange,
}

impl TargetOs {
    /// `Os.versionRange`.
    pub fn version_range(&self) -> TargetOsVersionRange {
        self.version_range
    }
}

/// `std.SemanticVersion` (only the numeric part).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SemanticVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemanticVersion {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

/// `std.SemanticVersion.Range`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SemanticVersionRange {
    pub min: SemanticVersion,
    pub max: SemanticVersion,
}

/// `std.Target.Os.HurdVersionRange`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TargetOsHurdVersionRange {
    pub range: SemanticVersionRange,
    pub glibc: SemanticVersion,
}

/// `std.Target.Os.LinuxVersionRange`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TargetOsLinuxVersionRange {
    pub range: SemanticVersionRange,
    pub glibc: SemanticVersion,
    /// Android API level.
    pub android: u32,
}

/// `std.Target.Os.WindowsVersion.Range` (versions as their `u32` values).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TargetOsWindowsVersionRange {
    pub min: u32,
    pub max: u32,
}

/// `std.Target.Os.TaggedVersionRange`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TargetOsVersionRange {
    None,
    Semver(SemanticVersionRange),
    Hurd(TargetOsHurdVersionRange),
    Linux(TargetOsLinuxVersionRange),
    Windows(TargetOsWindowsVersionRange),
}

crate::zig_enum! {
    /// `std.Target.Cpu.Arch`.
    pub enum TargetCpuArch: u8, bits = 6 {
        Aarch64 = 0 => "aarch64",
        Aarch64Be = 1 => "aarch64_be",
        Alpha = 2 => "alpha",
        Amdgcn = 3 => "amdgcn",
        Arc = 4 => "arc",
        Arceb = 5 => "arceb",
        Arm = 6 => "arm",
        Armeb = 7 => "armeb",
        Avr = 8 => "avr",
        Bpfeb = 9 => "bpfeb",
        Bpfel = 10 => "bpfel",
        Csky = 11 => "csky",
        Ez80 = 12 => "ez80",
        Hexagon = 13 => "hexagon",
        Hppa = 14 => "hppa",
        Hppa64 = 15 => "hppa64",
        Kalimba = 16 => "kalimba",
        Kvx = 17 => "kvx",
        Lanai = 18 => "lanai",
        Loongarch32 = 19 => "loongarch32",
        Loongarch64 = 20 => "loongarch64",
        M68k = 21 => "m68k",
        M88k = 22 => "m88k",
        Microblaze = 23 => "microblaze",
        Microblazeel = 24 => "microblazeel",
        Mips = 25 => "mips",
        Mipsel = 26 => "mipsel",
        Mips64 = 27 => "mips64",
        Mips64el = 28 => "mips64el",
        Msp430 = 29 => "msp430",
        Nvptx = 30 => "nvptx",
        Nvptx64 = 31 => "nvptx64",
        Or1k = 32 => "or1k",
        Powerpc = 33 => "powerpc",
        Powerpcle = 34 => "powerpcle",
        Powerpc64 = 35 => "powerpc64",
        Powerpc64le = 36 => "powerpc64le",
        Propeller = 37 => "propeller",
        Riscv32 = 38 => "riscv32",
        Riscv32be = 39 => "riscv32be",
        Riscv64 = 40 => "riscv64",
        Riscv64be = 41 => "riscv64be",
        S390x = 42 => "s390x",
        Sh = 43 => "sh",
        Sheb = 44 => "sheb",
        Sparc = 45 => "sparc",
        Sparc64 = 46 => "sparc64",
        Spork8 = 47 => "spork8",
        Spirv32 = 48 => "spirv32",
        Spirv64 = 49 => "spirv64",
        Thumb = 50 => "thumb",
        Thumbeb = 51 => "thumbeb",
        Ve = 52 => "ve",
        Wasm32 = 53 => "wasm32",
        Wasm64 = 54 => "wasm64",
        X86_16 = 55 => "x86_16",
        X86 = 56 => "x86",
        X86_64 = 57 => "x86_64",
        Xcore = 58 => "xcore",
        Xtensa = 59 => "xtensa",
        Xtensaeb = 60 => "xtensaeb",
    }
}

impl TargetCpuArch {
    /// `Arch.family`.
    pub fn family(self) -> TargetCpuArchFamily {
        use TargetCpuArch as A;
        use TargetCpuArchFamily as F;
        match self {
            A::Aarch64 | A::Aarch64Be => F::Aarch64,
            A::Alpha => F::Alpha,
            A::Amdgcn => F::Amdgcn,
            A::Arc | A::Arceb => F::Arc,
            A::Arm | A::Armeb | A::Thumb | A::Thumbeb => F::Arm,
            A::Avr => F::Avr,
            A::Bpfeb | A::Bpfel => F::Bpf,
            A::Csky => F::Csky,
            A::Ez80 => F::Z80,
            A::Hexagon => F::Hexagon,
            A::Hppa | A::Hppa64 => F::Hppa,
            A::Kalimba => F::Kalimba,
            A::Kvx => F::Kvx,
            A::Lanai => F::Lanai,
            A::Loongarch32 | A::Loongarch64 => F::Loongarch,
            A::M68k => F::M68k,
            A::M88k => F::M88k,
            A::Microblaze | A::Microblazeel => F::Microblaze,
            A::Mips | A::Mipsel | A::Mips64 | A::Mips64el => F::Mips,
            A::Msp430 => F::Msp430,
            A::Or1k => F::Or1k,
            A::Nvptx | A::Nvptx64 => F::Nvptx,
            A::Powerpc | A::Powerpcle | A::Powerpc64 | A::Powerpc64le => F::Powerpc,
            A::Propeller => F::Propeller,
            A::Riscv32 | A::Riscv32be | A::Riscv64 | A::Riscv64be => F::Riscv,
            A::S390x => F::S390x,
            A::Sh | A::Sheb => F::Sh,
            A::Sparc | A::Sparc64 => F::Sparc,
            A::Spirv32 | A::Spirv64 => F::Spirv,
            A::Ve => F::Ve,
            A::Wasm32 | A::Wasm64 => F::Wasm,
            A::X86_16 | A::X86 | A::X86_64 => F::X86,
            A::Xcore => F::Xcore,
            A::Xtensa | A::Xtensaeb => F::Xtensa,
            A::Spork8 => F::Spork8,
        }
    }
}

crate::zig_enum! {
    /// `std.Target.Cpu.Arch.Family`.
    pub enum TargetCpuArchFamily: u8, bits = 6 {
        Aarch64 = 0 => "aarch64",
        Alpha = 1 => "alpha",
        Amdgcn = 2 => "amdgcn",
        Arc = 3 => "arc",
        Arm = 4 => "arm",
        Avr = 5 => "avr",
        Bpf = 6 => "bpf",
        Csky = 7 => "csky",
        Hexagon = 8 => "hexagon",
        Hppa = 9 => "hppa",
        Kalimba = 10 => "kalimba",
        Kvx = 11 => "kvx",
        Lanai = 12 => "lanai",
        Loongarch = 13 => "loongarch",
        M68k = 14 => "m68k",
        M88k = 15 => "m88k",
        Microblaze = 16 => "microblaze",
        Mips = 17 => "mips",
        Msp430 = 18 => "msp430",
        Nvptx = 19 => "nvptx",
        Or1k = 20 => "or1k",
        Powerpc = 21 => "powerpc",
        Propeller = 22 => "propeller",
        Riscv = 23 => "riscv",
        S390x = 24 => "s390x",
        Sh = 25 => "sh",
        Sparc = 26 => "sparc",
        Spirv = 27 => "spirv",
        Ve = 28 => "ve",
        Wasm = 29 => "wasm",
        X86 = 30 => "x86",
        Xcore = 31 => "xcore",
        Xtensa = 32 => "xtensa",
        Z80 = 33 => "z80",
        Spork8 = 34 => "spork8",
    }
}

crate::zig_enum! {
    /// `std.Target.Os.Tag`.
    pub enum TargetOsTag: u8, bits = 6 {
        Freestanding = 0 => "freestanding",
        Other = 1 => "other",
        Contiki = 2 => "contiki",
        Fuchsia = 3 => "fuchsia",
        Hermit = 4 => "hermit",
        Managarm = 5 => "managarm",
        Haiku = 6 => "haiku",
        Hurd = 7 => "hurd",
        Illumos = 8 => "illumos",
        Linux = 9 => "linux",
        Plan9 = 10 => "plan9",
        Rtems = 11 => "rtems",
        Serenity = 12 => "serenity",
        Dragonfly = 13 => "dragonfly",
        Freebsd = 14 => "freebsd",
        Netbsd = 15 => "netbsd",
        Openbsd = 16 => "openbsd",
        Driverkit = 17 => "driverkit",
        Ios = 18 => "ios",
        Maccatalyst = 19 => "maccatalyst",
        Macos = 20 => "macos",
        Tvos = 21 => "tvos",
        Visionos = 22 => "visionos",
        Watchos = 23 => "watchos",
        Windows = 24 => "windows",
        Uefi = 25 => "uefi",
        /// Zig `@"3ds"`.
        ThreeDs = 26 => "3ds",
        Wiiu = 27 => "wiiu",
        Switch = 28 => "switch",
        Gba = 29 => "gba",
        Psx = 30 => "psx",
        Ps3 = 31 => "ps3",
        Ps4 = 32 => "ps4",
        Ps5 = 33 => "ps5",
        Psp = 34 => "psp",
        Vita = 35 => "vita",
        Emscripten = 36 => "emscripten",
        Wasi = 37 => "wasi",
        Amdhsa = 38 => "amdhsa",
        Amdpal = 39 => "amdpal",
        Cuda = 40 => "cuda",
        Mesa3d = 41 => "mesa3d",
        Nvcl = 42 => "nvcl",
        Opencl = 43 => "opencl",
        Opengl = 44 => "opengl",
        Vulkan = 45 => "vulkan",
        Tios = 46 => "tios",
        Ashetos = 47 => "ashetos",
    }
}

impl TargetOsTag {
    /// `Os.Tag.isDarwin`.
    pub fn is_darwin(self) -> bool {
        matches!(
            self,
            TargetOsTag::Driverkit
                | TargetOsTag::Ios
                | TargetOsTag::Maccatalyst
                | TargetOsTag::Macos
                | TargetOsTag::Tvos
                | TargetOsTag::Visionos
                | TargetOsTag::Watchos
        )
    }
}

crate::zig_enum! {
    /// `std.Target.Abi`.
    pub enum TargetAbi: u8, bits = 5 {
        None = 0 => "none",
        Gnu = 1 => "gnu",
        Gnuabin32 = 2 => "gnuabin32",
        Gnuabi64 = 3 => "gnuabi64",
        Gnueabi = 4 => "gnueabi",
        Gnueabihf = 5 => "gnueabihf",
        Gnuf32 = 6 => "gnuf32",
        Gnusf = 7 => "gnusf",
        Gnux32 = 8 => "gnux32",
        Eabi = 9 => "eabi",
        Eabihf = 10 => "eabihf",
        Abin32 = 11 => "abin32",
        X32 = 12 => "x32",
        Ilp32 = 13 => "ilp32",
        Android = 14 => "android",
        Androideabi = 15 => "androideabi",
        Musl = 16 => "musl",
        Muslabin32 = 17 => "muslabin32",
        Muslabi64 = 18 => "muslabi64",
        Musleabi = 19 => "musleabi",
        Musleabihf = 20 => "musleabihf",
        Muslf32 = 21 => "muslf32",
        Muslsf = 22 => "muslsf",
        Muslx32 = 23 => "muslx32",
        Msvc = 24 => "msvc",
        Itanium = 25 => "itanium",
        Simulator = 26 => "simulator",
        Ohos = 27 => "ohos",
        Ohoseabi = 28 => "ohoseabi",
        Call0 = 29 => "call0",
    }
}

impl TargetAbi {
    /// `Abi.isGnu`.
    pub fn is_gnu(self) -> bool {
        matches!(
            self,
            TargetAbi::Gnu
                | TargetAbi::Gnuabin32
                | TargetAbi::Gnuabi64
                | TargetAbi::Gnueabi
                | TargetAbi::Gnueabihf
                | TargetAbi::Gnuf32
                | TargetAbi::Gnusf
                | TargetAbi::Gnux32
        )
    }

    /// `Abi.isAndroid`.
    pub fn is_android(self) -> bool {
        matches!(self, TargetAbi::Android | TargetAbi::Androideabi)
    }
}

crate::zig_enum! {
    /// `std.Target.ObjectFormat`.
    pub enum TargetObjectFormat: u8, bits = 4 {
        /// C source code.
        C = 0 => "c",
        /// The Common Object File Format used by Windows and UEFI.
        Coff = 1 => "coff",
        /// The Executable and Linkable Format used by many Unixes.
        Elf = 2 => "elf",
        /// The Intel HEX format for storing binary code in ASCII text.
        Hex = 3 => "hex",
        /// The Mach object format used by macOS and other Apple platforms.
        Macho = 4 => "macho",
        /// The a.out format used by Plan 9 from Bell Labs.
        Plan9 = 5 => "plan9",
        /// Machine code with no metadata.
        Raw = 6 => "raw",
        /// The Khronos Group's Standard Portable Intermediate Representation V.
        Spirv = 7 => "spirv",
        /// The WebAssembly binary format.
        Wasm = 8 => "wasm",
    }
}

crate::zig_enum! {
    /// `std.lang.Endian`.
    pub enum Endian: u8, bits = 1 {
        Big = 0 => "big",
        Little = 1 => "little",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(
        arch: TargetCpuArch,
        features: &[&str],
        tag: TargetOsTag,
        version_range: TargetOsVersionRange,
        abi: TargetAbi,
        ofmt: TargetObjectFormat,
    ) -> Target {
        Target {
            cpu: TargetCpu {
                arch,
                features: features.iter().map(|f| f.to_string()).collect(),
            },
            os: TargetOs { tag, version_range },
            abi,
            ofmt,
        }
    }

    fn semver(min: SemanticVersion, max: SemanticVersion) -> TargetOsVersionRange {
        TargetOsVersionRange::Semver(SemanticVersionRange { min, max })
    }

    // Expected strings come from running upstream Zig 0.17.1's
    // `Builder.tripleForTarget` / `DataLayout.stringForTarget` on the resolved
    // targets.

    #[test]
    fn triple_x86_64_linux_gnu() {
        let t = Target::x86_64_linux_gnu();
        assert_eq!(
            Builder::triple_for_target(&t),
            b"x86_64-unknown-linux5.10.0-gnu2.31.0"
        );
        assert_eq!(
            DataLayout::string_for_target(&t),
            b"e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
        );
    }

    #[test]
    fn triple_other_targets() {
        let macos = target(
            TargetCpuArch::Aarch64,
            &[],
            TargetOsTag::Macos,
            semver(
                SemanticVersion::new(15, 0, 0),
                SemanticVersion::new(26, 0, 0),
            ),
            TargetAbi::None,
            TargetObjectFormat::Macho,
        );
        assert_eq!(
            Builder::triple_for_target(&macos),
            b"aarch64-apple-macosx15.0.0-unknown"
        );
        assert_eq!(
            DataLayout::string_for_target(&macos),
            b"e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-n32:64-S128-Fn32"
        );

        let wasi = target(
            TargetCpuArch::Wasm32,
            &[],
            TargetOsTag::Wasi,
            semver(SemanticVersion::new(0, 1, 0), SemanticVersion::new(0, 2, 0)),
            TargetAbi::Musl,
            TargetObjectFormat::Wasm,
        );
        assert_eq!(
            Builder::triple_for_target(&wasi),
            b"wasm32-unknown-wasip1-unknown"
        );
        assert_eq!(
            DataLayout::string_for_target(&wasi),
            b"e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-i128:128-n32:64-S128-ni:1:10:20"
        );

        let mut android = Target::x86_64_linux_gnu();
        android.cpu = TargetCpu {
            arch: TargetCpuArch::Thumb,
            features: ["v7a".to_string(), "thumb_mode".to_string()]
                .into_iter()
                .collect(),
        };
        android.abi = TargetAbi::Androideabi;
        assert_eq!(
            Builder::triple_for_target(&android),
            b"thumbv7a-unknown-linux5.10.0-androideabi29"
        );
        assert_eq!(
            DataLayout::string_for_target(&android),
            b"e-m:e-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
        );

        let windows = target(
            TargetCpuArch::X86_64,
            &[],
            TargetOsTag::Windows,
            TargetOsVersionRange::Windows(TargetOsWindowsVersionRange { min: 0, max: 0 }),
            TargetAbi::Msvc,
            TargetObjectFormat::Coff,
        );
        assert_eq!(
            Builder::triple_for_target(&windows),
            b"x86_64-unknown-windows-msvc"
        );
        assert_eq!(
            DataLayout::string_for_target(&windows),
            b"e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
        );
    }

    #[test]
    fn cpu_has_checks_family() {
        let mut t = Target::x86_64_linux_gnu();
        t.cpu.features.insert("spe".to_string());
        assert!(!t.cpu.has(TargetCpuArchFamily::Powerpc, "spe"));
        assert!(t.cpu.has(TargetCpuArchFamily::X86, "spe"));
        assert_eq!(
            Builder::sub_arch_name(&t, TargetCpuArchFamily::X86, &[("v1", "a"), ("spe", "b")]),
            Some("b")
        );
    }
}
