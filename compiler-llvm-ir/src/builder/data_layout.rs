//! `DataLayout`: parsing and querying LLVM data layout strings (Builder.zig 383-863).
//!
//! Ported from the Zig compiler's `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1),
//! https://codeberg.org/ziglang/zig, MIT licensed. See `UPSTREAM.md`.

use super::*;

use crate::intern::IndexMap;

/// `DataLayout`: a parsed LLVM data layout string.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DataLayout {
    pub endian: Option<Endian>,
    pub int_specs: DataLayoutPrimitiveSpecMap,
    pub float_specs: DataLayoutPrimitiveSpecMap,
    pub vector_specs: DataLayoutPrimitiveSpecMap,
    pub pointer_specs: DataLayoutPointerSpecMap,
    pub struct_abi_align: Alignment,
    pub struct_pref_align: Alignment,
    pub string_repr: String,
}

crate::packed_struct! {
    /// `DataLayout.PrimitiveSpec`.
    pub struct DataLayoutPrimitiveSpec: u32 {
        pub bit_width: DataLayoutPrimitiveSpecBitWidth => 20,
        pub abi_align: Alignment,
        pub pref_align: Alignment,
    }
}

/// `DataLayout.PrimitiveSpec.BitWidth` (`u20`).
pub type DataLayoutPrimitiveSpecBitWidth = u32;

/// `DataLayout.PrimitiveSpec.Map`: `std.array_hash_map.Custom(PrimitiveSpec,
/// void, Context, false)`, whose keys are identified by `bit_width` alone
/// (see [`DataLayoutPrimitiveSpecContext`]). Modelled as an insertion-ordered
/// map from `bit_width` to the full spec; `keys()` upstream is `values()` here.
pub type DataLayoutPrimitiveSpecMap =
    IndexMap<DataLayoutPrimitiveSpecBitWidth, DataLayoutPrimitiveSpec>;

/// `DataLayout.PrimitiveSpec.Context`. Unused: the `bit_width` key of
/// [`DataLayoutPrimitiveSpecMap`] hashes and compares exactly as it does.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct DataLayoutPrimitiveSpecContext;

#[allow(dead_code)]
impl DataLayoutPrimitiveSpecContext {
    // zig: Builder.zig:403 hash
    pub fn hash(&self, spec: DataLayoutPrimitiveSpec) -> u32 {
        crate::intern::hash_of(&spec.bit_width) as u32
    }

    // zig: Builder.zig:407 eql
    pub fn eql(
        &self,
        lhs_spec: DataLayoutPrimitiveSpec,
        rhs_spec: DataLayoutPrimitiveSpec,
        _: usize,
    ) -> bool {
        lhs_spec.bit_width == rhs_spec.bit_width
    }
}

/// `DataLayout.PointerSpec`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DataLayoutPointerSpec {
    pub bit_width: DataLayoutPointerSpecBitWidth,
    pub index_bit_width: DataLayoutPointerSpecBitWidth,
    pub flags: DataLayoutPointerSpecFlags,
    pub addr_space_name: String,
}

crate::packed_struct! {
    /// The anonymous `DataLayout.PointerSpec.flags` packed struct.
    pub struct DataLayoutPointerSpecFlags: u32 {
        pub abi_align: Alignment,
        pub pref_align: Alignment,
        pub has_unstable_repr: bool,
        pub has_external_state: bool,
        pub null_ptr_repr: DataLayoutPointerSpecNullPtrRepr,
        /// Zig default: `0`.
        pub unused: u32 => 17,
    }
}

/// `DataLayout.PointerSpec.BitWidth`.
pub type DataLayoutPointerSpecBitWidth = u32;

crate::zig_enum! {
    /// `DataLayout.PointerSpec.NullPtrRepr`.
    pub enum DataLayoutPointerSpecNullPtrRepr: u8, bits = 1 {
        AllZeros = 0 => "all_zeros",
        AllOnes = 1 => "all_ones",
    }
}

/// `DataLayout.PointerSpec.Map`.
pub type DataLayoutPointerSpecMap = IndexMap<AddrSpace, DataLayoutPointerSpec>;

/// A `PrimitiveSpec` with byte alignments given as their log2
/// (`Alignment.fromByteUnits` of a power of two), for the `default_*_specs`
/// tables.
const fn data_layout_default_spec(
    bit_width: u32,
    abi_log2: u8,
    pref_log2: u8,
) -> DataLayoutPrimitiveSpec {
    DataLayoutPrimitiveSpec {
        bit_width,
        abi_align: Alignment(abi_log2),
        pref_align: Alignment(pref_log2),
    }
}

/// Parses a decimal field of a data layout spec (`std.fmt.parseInt(T, s, 10)
/// catch unreachable`), asserting it fits in `bits` bits.
fn data_layout_parse_int(field: &[u8], bits: u32) -> u64 {
    let value: u64 = std::str::from_utf8(field)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| unreachable!());
    assert!(value & !crate::packed::mask(bits) == 0);
    value
}

impl DataLayout {
    /// `default_int_specs`.
    pub(crate) const DEFAULT_INT_SPECS: &'static [DataLayoutPrimitiveSpec] = &[
        data_layout_default_spec(8, 0, 0),  // i8:8:8
        data_layout_default_spec(16, 1, 1), // i16:16:16
        data_layout_default_spec(32, 2, 2), // i32:32:32
        data_layout_default_spec(64, 2, 3), // i64:32:64
    ];
    /// `default_float_specs`.
    pub(crate) const DEFAULT_FLOAT_SPECS: &'static [DataLayoutPrimitiveSpec] = &[
        data_layout_default_spec(16, 1, 1),  // f16:16:16
        data_layout_default_spec(32, 2, 2),  // f32:32:32
        data_layout_default_spec(64, 3, 3),  // f64:64:64
        data_layout_default_spec(128, 4, 4), // f128:128:128
    ];
    /// `default_vector_specs`.
    pub(crate) const DEFAULT_VECTOR_SPECS: &'static [DataLayoutPrimitiveSpec] = &[
        data_layout_default_spec(64, 3, 3),  // v64:64:64
        data_layout_default_spec(128, 4, 4), // v128:128:128
    ];

    // zig: Builder.zig:433 stringForTarget
    pub fn string_for_target(target: &Target) -> &'static [u8] {
        use TargetCpuArch as A;
        let os_tag = target.os.tag;
        let is_windows = os_tag == TargetOsTag::Windows || os_tag == TargetOsTag::Uefi;
        let is_macho = target.ofmt == TargetObjectFormat::Macho;
        let is_coff = target.ofmt == TargetObjectFormat::Coff;
        // These data layouts should match Clang.
        let s: &'static str = match target.cpu.arch {
            A::Arc => {
                "e-m:e-p:32:32-i1:8:32-i8:8:32-i16:16:32-i32:32:32-f32:32:32-i64:32-f64:32-a:0:32-n32"
            }
            A::Xcore => "e-m:e-p:32:32-i1:8:32-i8:8:32-i16:16:32-i64:32-f64:32-a:0:32-n32",
            A::Hexagon => {
                "e-m:e-p:32:32:32-a:0-n16:32-i64:64:64-i32:32:32-i16:16:16-i1:8:8-f32:32:32-f64:64:64-v32:32:32-v64:64:64-v512:512:512-v1024:1024:1024-v2048:2048:2048"
            }
            A::Lanai => "E-m:e-p:32:32-i64:64-a:0:32-n32-S64",
            A::Aarch64 => {
                if is_macho {
                    if is_windows {
                        "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-n32:64-S128-Fn32"
                    } else if target.abi == TargetAbi::Ilp32 {
                        "e-m:o-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-n32:64-S128-Fn32"
                    } else {
                        "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-n32:64-S128-Fn32"
                    }
                } else if is_windows {
                    "e-m:w-p270:32:32-p271:32:32-p272:64:64-p:64:64-i32:32-i64:64-i128:128-n32:64-S128-Fn32"
                } else {
                    "e-m:e-p270:32:32-p271:32:32-p272:64:64-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128-Fn32"
                }
            }
            A::Aarch64Be => {
                "E-m:e-p270:32:32-p271:32:32-p272:64:64-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128-Fn32"
            }
            A::Arm => {
                if is_macho {
                    "e-m:o-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
                } else {
                    "e-m:e-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
                }
            }
            A::Armeb | A::Thumbeb => {
                if is_macho {
                    "E-m:o-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
                } else {
                    "E-m:e-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
                }
            }
            A::Thumb => {
                if is_macho {
                    "e-m:o-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
                } else if is_windows {
                    "e-m:w-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
                } else {
                    "e-m:e-p:32:32-Fi8-i64:64-v128:64:128-a:0:32-n32-S64"
                }
            }
            A::Avr => "e-P1-p:16:8-i8:8-i16:8-i32:8-i64:8-f32:8-f64:8-n8:16-a:8",
            A::Bpfeb => "E-m:e-p:64:64-i64:64-i128:128-n32:64-S128",
            A::Bpfel => "e-m:e-p:64:64-i64:64-i128:128-n32:64-S128",
            A::Msp430 => "e-m:e-p:16:16-i32:16-i64:16-f32:16-f64:16-a:8-n8:16-S16",
            A::Mips => "E-m:m-p:32:32-i8:8:32-i16:16:32-i64:64-n32-S64",
            A::Mipsel => "e-m:m-p:32:32-i8:8:32-i16:16:32-i64:64-n32-S64",
            A::Mips64 => match target.abi {
                TargetAbi::Gnuabin32 | TargetAbi::Muslabin32 | TargetAbi::Abin32 => {
                    "E-m:e-p:32:32-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128"
                }
                _ => "E-m:e-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128",
            },
            A::Mips64el => match target.abi {
                TargetAbi::Gnuabin32 | TargetAbi::Muslabin32 | TargetAbi::Abin32 => {
                    "e-m:e-p:32:32-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128"
                }
                _ => "e-m:e-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128",
            },
            A::M68k => "E-m:e-p:32:16:32-i8:8:8-i16:16:16-i32:16:32-n8:16:32-a:0:16-S16",
            A::Powerpc => "E-m:e-p:32:32-Fn32-i64:64-n32",
            A::Powerpcle => "e-m:e-p:32:32-Fn32-i64:64-n32",
            A::Powerpc64 => match os_tag {
                TargetOsTag::Linux => {
                    "E-m:e-Fn32-i64:64-i128:128-n32:64-S128-v256:256:256-v512:512:512"
                }
                TargetOsTag::Ps3 => "E-m:e-p:32:32-Fi64-i64:64-i128:128-n32:64",
                _ => "E-m:e-Fn32-i64:64-i128:128-n32:64",
            },
            A::Powerpc64le => {
                if os_tag == TargetOsTag::Linux {
                    "e-m:e-Fn32-i64:64-i128:128-n32:64-S128-v256:256:256-v512:512:512"
                } else {
                    "e-m:e-Fn32-i64:64-i128:128-n32:64"
                }
            }
            A::Nvptx => {
                "e-p:32:32-p6:32:32-p7:32:32-i64:64-i128:128-i256:256-v16:16-v32:32-n16:32:64"
            }
            A::Nvptx64 => "e-p6:32:32-i64:64-i128:128-i256:256-v16:16-v32:32-n16:32:64",
            A::Amdgcn => {
                "e-m:e-p:64:64-p1:64:64-p2:32:32-p3:32:32-p4:64:64-p5:32:32-p6:32:32-p7:160:256:256:32-p8:128:128:128:48-p9:192:256:256:32-i64:64-v16:16-v24:32-v32:32-v48:64-v96:128-v192:256-v256:256-v512:512-v1024:1024-v2048:2048-n32:64-S32-A5-G1-ni:7:8:9"
            }
            A::Riscv32 => {
                if target.cpu.has(TargetCpuArchFamily::Riscv, "e") {
                    "e-m:e-p:32:32-i64:64-n32-S32"
                } else {
                    "e-m:e-p:32:32-i64:64-n32-S128"
                }
            }
            A::Riscv32be => {
                if target.cpu.has(TargetCpuArchFamily::Riscv, "e") {
                    "E-m:e-p:32:32-i64:64-n32-S32"
                } else {
                    "E-m:e-p:32:32-i64:64-n32-S128"
                }
            }
            A::Riscv64 => {
                if target.cpu.has(TargetCpuArchFamily::Riscv, "e") {
                    "e-m:e-p:64:64-i64:64-i128:128-n32:64-S64"
                } else {
                    "e-m:e-p:64:64-i64:64-i128:128-n32:64-S128"
                }
            }
            A::Riscv64be => {
                if target.cpu.has(TargetCpuArchFamily::Riscv, "e") {
                    "E-m:e-p:64:64-i64:64-i128:128-n32:64-S64"
                } else {
                    "E-m:e-p:64:64-i64:64-i128:128-n32:64-S128"
                }
            }
            A::Sparc => "E-m:e-p:32:32-i64:64-i128:128-f128:64-n32-S64",
            A::Sparc64 => "E-m:e-i64:64-i128:128-n32:64-S128",
            A::S390x => "E-m:e-i1:8:16-i8:8:16-i64:64-f128:64-v128:64-a:8:16-n32:64",
            A::X86 => {
                if is_windows {
                    match target.abi {
                        TargetAbi::Gnu => {
                            if is_coff {
                                "e-m:x-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:32-n8:16:32-a:0:32-S32"
                            } else {
                                "e-m:e-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:32-n8:16:32-a:0:32-S32"
                            }
                        }
                        _ => {
                            let msvc = matches!(target.abi, TargetAbi::None | TargetAbi::Msvc);

                            if is_coff {
                                if msvc {
                                    "e-m:x-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32-a:0:32-S32"
                                } else {
                                    "e-m:x-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:32-n8:16:32-a:0:32-S32"
                                }
                            } else if msvc {
                                "e-m:e-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32-a:0:32-S32"
                            } else {
                                "e-m:e-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:32-n8:16:32-a:0:32-S32"
                            }
                        }
                    }
                } else if is_macho {
                    "e-m:o-p:32:32-p270:32:32-p271:32:32-p272:64:64-i128:128-f64:32:64-f80:32-n8:16:32-S128"
                } else {
                    "e-m:e-p:32:32-p270:32:32-p271:32:32-p272:64:64-i128:128-f64:32:64-f80:32-n8:16:32-S128"
                }
            }
            A::X86_64 => {
                if os_tag.is_darwin() || is_macho {
                    "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
                } else {
                    match target.abi {
                        TargetAbi::Gnux32 | TargetAbi::Muslx32 | TargetAbi::X32 => {
                            "e-m:e-p:32:32-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
                        }
                        _ => {
                            if is_windows && is_coff {
                                "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
                            } else {
                                "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
                            }
                        }
                    }
                }
            }
            A::Spirv32 => match os_tag {
                TargetOsTag::Vulkan | TargetOsTag::Opengl => {
                    "e-i64:64-v16:16-v24:32-v32:32-v48:64-v96:128-v192:256-v256:256-v512:512-v1024:1024-G1"
                }
                _ => {
                    "e-p:32:32-i64:64-v16:16-v24:32-v32:32-v48:64-v96:128-v192:256-v256:256-v512:512-v1024:1024-G1"
                }
            },
            A::Spirv64 => {
                "e-i64:64-v16:16-v24:32-v32:32-v48:64-v96:128-v192:256-v256:256-v512:512-v1024:1024-G1"
            }
            A::Wasm32 => {
                if os_tag == TargetOsTag::Emscripten {
                    "e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-i128:128-f128:64-n32:64-S128-ni:1:10:20"
                } else {
                    "e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-i128:128-n32:64-S128-ni:1:10:20"
                }
            }
            A::Wasm64 => {
                if os_tag == TargetOsTag::Emscripten {
                    "e-m:e-p:64:64-p10:8:8-p20:8:8-i64:64-i128:128-f128:64-n32:64-S128-ni:1:10:20"
                } else {
                    "e-m:e-p:64:64-p10:8:8-p20:8:8-i64:64-i128:128-n32:64-S128-ni:1:10:20"
                }
            }
            A::Ve => {
                "e-m:e-i64:64-n32:64-S128-v64:64:64-v128:64:64-v256:64:64-v512:64:64-v1024:64:64-v2048:64:64-v4096:64:64-v8192:64:64-v16384:64:64"
            }
            A::Csky => {
                "e-m:e-S32-p:32:32-i32:32:32-i64:32:32-f32:32:32-f64:32:32-v64:32:32-v128:32:32-a:0:32-Fi32-n32"
            }
            A::Loongarch32 => "e-m:e-p:32:32-i64:64-n32-S128",
            A::Loongarch64 => "e-m:e-p:64:64-i64:64-i128:128-n32:64-S128",
            A::Xtensa => "e-m:e-p:32:32-i8:8:32-i16:16:32-i64:64-n32",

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
            | A::X86_16
            | A::Xtensaeb
            | A::Spork8 => unreachable!(),
        };
        s.as_bytes()
    }

    // zig: Builder.zig:605 parseString
    pub fn parse_string(string_repr: String, builder: &mut Builder) -> DataLayout {
        let mut int_specs = DataLayoutPrimitiveSpecMap::default();
        let mut float_specs = DataLayoutPrimitiveSpecMap::default();
        let mut vector_specs = DataLayoutPrimitiveSpecMap::default();
        let mut pointer_specs = DataLayoutPointerSpecMap::default();
        let mut non_integral_addr_spaces: Vec<AddrSpace> = Vec::new();

        for &int_spec in DataLayout::DEFAULT_INT_SPECS {
            assert!(int_specs.insert(int_spec.bit_width, int_spec).is_none());
        }
        for &float_spec in DataLayout::DEFAULT_FLOAT_SPECS {
            assert!(
                float_specs
                    .insert(float_spec.bit_width, float_spec)
                    .is_none()
            );
        }
        for &vector_spec in DataLayout::DEFAULT_VECTOR_SPECS {
            assert!(
                vector_specs
                    .insert(vector_spec.bit_width, vector_spec)
                    .is_none()
            );
        }
        assert!(
            pointer_specs
                .insert(
                    AddrSpace::DEFAULT,
                    DataLayoutPointerSpec {
                        bit_width: 64,
                        index_bit_width: 64,
                        flags: DataLayoutPointerSpecFlags {
                            abi_align: Alignment::from_byte_units(8),
                            pref_align: Alignment::from_byte_units(8),
                            has_unstable_repr: false,
                            has_external_state: false,
                            null_ptr_repr: DataLayoutPointerSpecNullPtrRepr::AllZeros,
                            unused: 0,
                        },
                        addr_space_name: String::NONE,
                    },
                )
                .is_none()
        );

        let mut endian: Option<Endian> = None;
        let mut struct_abi_align = Alignment::from_byte_units(1);
        let mut struct_pref_align = Alignment::from_byte_units(8);
        let repr = string_repr.slice(builder).unwrap().to_vec();
        for spec in repr.split(|&b| b == b'-') {
            match spec[0] {
                b'E' => {
                    assert!(spec.len() == 1);
                    assert!(endian.is_none());
                    endian = Some(Endian::Big);
                }
                b'e' => {
                    assert!(spec.len() == 1);
                    assert!(endian.is_none());
                    endian = Some(Endian::Little);
                }
                b'p' => {
                    let mut field_it = spec[1..].split(|&b| b == b':').peekable();

                    let first = field_it.next().unwrap();
                    let mut has_unstable_repr = false;
                    let mut has_external_state = false;
                    let mut null_ptr_repr: Option<DataLayoutPointerSpecNullPtrRepr> = None;
                    let mut addr_space_name = String::NONE;
                    let mut addr_space: &[u8] = &first[first.len()..];
                    for (as_start, &flag) in first.iter().enumerate() {
                        match flag {
                            b'u' => has_unstable_repr = true,
                            b'e' => has_external_state = true,
                            b'z' => {
                                assert!(null_ptr_repr.is_none());
                                null_ptr_repr = Some(DataLayoutPointerSpecNullPtrRepr::AllZeros);
                            }
                            b'o' => {
                                assert!(null_ptr_repr.is_none());
                                null_ptr_repr = Some(DataLayoutPointerSpecNullPtrRepr::AllOnes);
                            }
                            _ => {
                                if first[first.len() - 1] != b')' {
                                    addr_space = &first[as_start..];
                                    break;
                                }
                                let name_start = as_start
                                    + first[as_start..].iter().position(|&b| b == b'(').unwrap();
                                addr_space_name =
                                    builder.string(&first[name_start + 1..first.len() - 1]);
                                addr_space = &first[as_start..name_start];
                                break;
                            }
                        }
                    }
                    let bit_width = data_layout_parse_int(field_it.next().unwrap(), 32) as u32;
                    let abi_align = Alignment::from_byte_units(exact_div_8(data_layout_parse_int(
                        field_it.next().unwrap(),
                        64,
                    )));
                    let pref_align = match field_it.next() {
                        Some(pref_align) => Alignment::from_byte_units(exact_div_8(
                            data_layout_parse_int(pref_align, 64),
                        )),
                        None => abi_align,
                    };
                    let index_bit_width = match field_it.next() {
                        Some(index_bit_width) => data_layout_parse_int(index_bit_width, 32) as u32,
                        None => bit_width,
                    };
                    assert!(field_it.peek().is_none());

                    pointer_specs.insert(
                        match addr_space.len() {
                            0 => AddrSpace::DEFAULT,
                            _ => AddrSpace(data_layout_parse_int(addr_space, 24) as u32),
                        },
                        DataLayoutPointerSpec {
                            bit_width,
                            index_bit_width,
                            flags: DataLayoutPointerSpecFlags {
                                abi_align,
                                pref_align,
                                has_unstable_repr,
                                has_external_state,
                                null_ptr_repr: null_ptr_repr
                                    .unwrap_or(DataLayoutPointerSpecNullPtrRepr::AllZeros),
                                unused: 0,
                            },
                            addr_space_name,
                        },
                    );
                }
                kind @ (b'i' | b'f' | b'v') => {
                    if spec == b"ve" {
                        vector_specs.clear();
                        continue;
                    }
                    let mut field_it = spec[1..].split(|&b| b == b':').peekable();
                    let bit_width = data_layout_parse_int(field_it.next().unwrap(), 20) as u32;
                    let abi_align = Alignment::from_byte_units(exact_div_8(data_layout_parse_int(
                        field_it.next().unwrap(),
                        64,
                    )));
                    let pref_align = match field_it.next() {
                        Some(pref_align) => Alignment::from_byte_units(exact_div_8(
                            data_layout_parse_int(pref_align, 64),
                        )),
                        None => abi_align,
                    };
                    assert!(field_it.peek().is_none());
                    let specs = match kind {
                        b'i' => &mut int_specs,
                        b'f' => &mut float_specs,
                        b'v' => &mut vector_specs,
                        _ => unreachable!(),
                    };
                    let primitive_spec = DataLayoutPrimitiveSpec {
                        bit_width,
                        abi_align,
                        pref_align,
                    };
                    specs.insert(primitive_spec.bit_width, primitive_spec);
                }
                b'a' => {
                    let mut field_it = spec[1..].split(|&b| b == b':').peekable();
                    assert!(field_it.next().unwrap().is_empty());
                    struct_abi_align = Alignment::from_byte_units(
                        exact_div_8(data_layout_parse_int(field_it.next().unwrap(), 64)).max(1),
                    );
                    struct_pref_align = match field_it.next() {
                        Some(pref_align) => Alignment::from_byte_units(exact_div_8(
                            data_layout_parse_int(pref_align, 64),
                        )),
                        None => struct_abi_align,
                    };
                    assert!(field_it.peek().is_none());
                }
                b'n' => {
                    let mut field_it = spec[1..].split(|&b| b == b':');
                    if field_it.next().unwrap() == b"i" {
                        for non_integral_addr_space in field_it {
                            non_integral_addr_spaces.push(AddrSpace(data_layout_parse_int(
                                non_integral_addr_space,
                                24,
                            )
                                as u32));
                        }
                    } else {
                        for native_bit_width in spec[1..].split(|&b| b == b':') {
                            let _ = data_layout_parse_int(native_bit_width, 20);
                        }
                    }
                }
                _ => {}
            }
        }

        for non_integral_addr_space in non_integral_addr_spaces {
            let default = pointer_specs[&AddrSpace::DEFAULT];
            let pointer_spec = pointer_specs
                .entry(non_integral_addr_space)
                .or_insert(default);
            pointer_spec.flags.has_unstable_repr = true;
            pointer_spec.flags.has_external_state = false;
        }

        int_specs.sort_unstable_by(|_, lhs, _, rhs| lhs.bit_width.cmp(&rhs.bit_width));
        float_specs.sort_unstable_by(|_, lhs, _, rhs| lhs.bit_width.cmp(&rhs.bit_width));
        vector_specs.sort_unstable_by(|_, lhs, _, rhs| lhs.bit_width.cmp(&rhs.bit_width));
        pointer_specs.sort_unstable_by(|lhs, _, rhs, _| lhs.0.cmp(&rhs.0));
        assert!(*pointer_specs.get_index(0).unwrap().0 == AddrSpace::DEFAULT);

        DataLayout {
            endian,
            int_specs,
            float_specs,
            vector_specs,
            pointer_specs,
            struct_abi_align,
            struct_pref_align,
            string_repr,
        }
    }

    // zig: Builder.zig:803 deinit
    pub fn deinit(&mut self) {
        self.int_specs = Default::default();
        self.float_specs = Default::default();
        self.vector_specs = Default::default();
        self.pointer_specs = Default::default();
    }

    // zig: Builder.zig:810 getIntegerSpec
    pub fn get_integer_spec(&self, bit_width: TypeSize) -> DataLayoutPrimitiveSpec {
        let specs: Vec<DataLayoutPrimitiveSpec> = self.int_specs.values().copied().collect();
        let TypeSize::Fixed(fixed) = bit_width else {
            panic!("access of inactive union field");
        };
        // std.sort.lowerBound: the first spec whose bit_width is not less than `fixed`.
        let lower_bound = specs.partition_point(|spec| (spec.bit_width as u64) < fixed);
        specs[lower_bound.min(specs.len() - 1)]
    }

    // zig: Builder.zig:821 getFloatSpec
    pub fn get_float_spec(&self, bit_width: TypeSize) -> DataLayoutPrimitiveSpec {
        let TypeSize::Fixed(fixed) = bit_width else {
            panic!("access of inactive union field");
        };
        let fixed_bit_width = u32::try_from(fixed).unwrap();
        assert!(fixed_bit_width < 1 << 20);
        if let Some(spec) = self.float_specs.get(&fixed_bit_width) {
            return *spec;
        }
        assert!(fixed_bit_width.is_multiple_of(8));
        let default_align =
            Alignment::from_byte_units(ceil_power_of_two_u20(fixed_bit_width / 8) as u64);
        DataLayoutPrimitiveSpec {
            bit_width: fixed_bit_width,
            abi_align: default_align,
            pref_align: default_align,
        }
    }

    // zig: Builder.zig:838 getVectorSpec
    pub fn get_vector_spec(&self, bit_width: TypeSize) -> DataLayoutPrimitiveSpec {
        let known_min = match bit_width {
            TypeSize::Fixed(known_min) | TypeSize::Scalable(known_min) => known_min,
        };
        let known_min_bit_width = u32::try_from(known_min).unwrap();
        assert!(known_min_bit_width < 1 << 20);
        if let Some(spec) = self.vector_specs.get(&known_min_bit_width) {
            return *spec;
        }
        let default_align = Alignment::from_byte_units(ceil_power_of_two_u20(
            known_min_bit_width.div_ceil(8),
        ) as u64);
        DataLayoutPrimitiveSpec {
            bit_width: known_min_bit_width,
            abi_align: default_align,
            pref_align: default_align,
        }
    }

    // zig: Builder.zig:858 getPointerSpec
    pub fn get_pointer_spec(&self, addr_space: AddrSpace) -> DataLayoutPointerSpec {
        match self.pointer_specs.get(&addr_space) {
            Some(spec) => *spec,
            None => *self.pointer_specs.get_index(0).unwrap().1,
        }
    }
}

/// `@divExact(x, 8)`.
fn exact_div_8(x: u64) -> u64 {
    assert!(x.is_multiple_of(8));
    x / 8
}

/// `std.math.ceilPowerOfTwoAssert(u20, x)`.
fn ceil_power_of_two_u20(x: u32) -> u32 {
    let result = x.next_power_of_two();
    assert!(result < 1 << 20);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_specs_match_byte_units() {
        for spec in DataLayout::DEFAULT_INT_SPECS
            .iter()
            .chain(DataLayout::DEFAULT_FLOAT_SPECS)
            .chain(DataLayout::DEFAULT_VECTOR_SPECS)
        {
            let pref_bytes = spec.bit_width.min(64) as u64 / 8;
            assert_eq!(
                spec.pref_align,
                Alignment::from_byte_units(pref_bytes.max(spec.bit_width as u64 / 8))
            );
        }
        assert_eq!(
            DataLayout::DEFAULT_INT_SPECS[3].abi_align,
            Alignment::from_byte_units(4)
        );
        assert_eq!(
            DataLayout::DEFAULT_INT_SPECS[3].pref_align,
            Alignment::from_byte_units(8)
        );
    }

    #[test]
    fn primitive_spec_layout() {
        let spec = DataLayoutPrimitiveSpec {
            bit_width: 0xabcde,
            abi_align: Alignment(3),
            pref_align: Alignment(0x2a),
        };
        assert_eq!(DataLayoutPrimitiveSpec::BITS, 32);
        assert_eq!(spec.to_bits(), 0xabcde | 3 << 20 | 0x2a << 26);
        assert_eq!(DataLayoutPrimitiveSpec::from_bits(spec.to_bits()), spec);
    }

    #[test]
    fn pointer_spec_flags_layout() {
        let flags = DataLayoutPointerSpecFlags {
            abi_align: Alignment(5),
            pref_align: Alignment(0x3f),
            has_unstable_repr: true,
            has_external_state: false,
            null_ptr_repr: DataLayoutPointerSpecNullPtrRepr::AllOnes,
            unused: 0x1_0001,
        };
        assert_eq!(DataLayoutPointerSpecFlags::BITS, 32);
        assert_eq!(
            flags.to_bits(),
            5 | 0x3f << 6 | 1 << 12 | 1 << 14 | 0x1_0001 << 15
        );
        assert_eq!(
            DataLayoutPointerSpecFlags::from_bits(flags.to_bits()),
            flags
        );
    }

    fn builder() -> Builder {
        let target = Target::x86_64_linux_gnu();
        Builder::init(Options {
            strip: true,
            name: b"",
            ..Options::new(&target)
        })
    }

    #[test]
    fn parse_x86_64_linux_layout() {
        let b = builder();
        let dl = &b.data_layout;
        assert_eq!(dl.endian, Some(Endian::Little));
        assert_eq!(
            dl.int_specs
                .values()
                .map(|s| (s.bit_width, s.abi_align, s.pref_align))
                .collect::<Vec<_>>(),
            [
                (
                    8,
                    Alignment::from_byte_units(1),
                    Alignment::from_byte_units(1)
                ),
                (
                    16,
                    Alignment::from_byte_units(2),
                    Alignment::from_byte_units(2)
                ),
                (
                    32,
                    Alignment::from_byte_units(4),
                    Alignment::from_byte_units(4)
                ),
                (
                    64,
                    Alignment::from_byte_units(8),
                    Alignment::from_byte_units(8)
                ),
                (
                    128,
                    Alignment::from_byte_units(16),
                    Alignment::from_byte_units(16)
                ),
            ]
        );
        assert_eq!(
            dl.float_specs
                .values()
                .map(|s| s.bit_width)
                .collect::<Vec<_>>(),
            [16, 32, 64, 80, 128]
        );
        assert_eq!(
            dl.float_specs[&80].abi_align,
            Alignment::from_byte_units(16)
        );
        assert_eq!(dl.vector_specs.len(), 2);
        assert_eq!(
            dl.pointer_specs.keys().copied().collect::<Vec<_>>(),
            [AddrSpace(0), AddrSpace(270), AddrSpace(271), AddrSpace(272)]
        );
        let p270 = dl.get_pointer_spec(AddrSpace(270));
        assert_eq!((p270.bit_width, p270.index_bit_width), (32, 32));
        assert_eq!(p270.flags.abi_align, Alignment::from_byte_units(4));
        assert_eq!(dl.get_pointer_spec(AddrSpace(7)).bit_width, 64);
        assert_eq!(dl.struct_abi_align, Alignment::from_byte_units(1));
        assert_eq!(dl.struct_pref_align, Alignment::from_byte_units(8));
        assert_eq!(dl.get_integer_spec(TypeSize::Fixed(1)).bit_width, 8);
        assert_eq!(dl.get_integer_spec(TypeSize::Fixed(33)).bit_width, 64);
        assert_eq!(dl.get_integer_spec(TypeSize::Fixed(1000)).bit_width, 128);
        assert_eq!(dl.get_float_spec(TypeSize::Fixed(80)).bit_width, 80);
        let f24 = dl.get_float_spec(TypeSize::Fixed(24));
        assert_eq!(f24.abi_align, Alignment::from_byte_units(4));
        let v96 = dl.get_vector_spec(TypeSize::Scalable(96));
        assert_eq!(v96.abi_align, Alignment::from_byte_units(16));
    }

    #[test]
    fn parse_pointer_flags_and_non_integral() {
        let mut b = builder();
        let repr = b.string(b"E-p:32:32-pz1(global):64:64:64:32-ni:1:3-a:16-ve");
        let dl = DataLayout::parse_string(repr, &mut b);
        assert_eq!(dl.endian, Some(Endian::Big));
        assert!(dl.vector_specs.is_empty());
        assert_eq!(
            dl.pointer_specs.keys().copied().collect::<Vec<_>>(),
            [AddrSpace(0), AddrSpace(1), AddrSpace(3)]
        );
        let p1 = dl.pointer_specs[&AddrSpace(1)];
        assert_eq!((p1.bit_width, p1.index_bit_width), (64, 32));
        assert_eq!(p1.addr_space_name.slice(&b), Some(&b"global"[..]));
        assert!(p1.flags.has_unstable_repr);
        let p3 = dl.pointer_specs[&AddrSpace(3)];
        assert_eq!(p3.bit_width, 32);
        assert!(p3.flags.has_unstable_repr);
        assert_eq!(dl.struct_abi_align, Alignment::from_byte_units(2));
        assert_eq!(dl.struct_pref_align, Alignment::from_byte_units(2));
    }
}
