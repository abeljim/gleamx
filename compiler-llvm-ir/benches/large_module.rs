//! Build, `print` and `to_bitcode` throughput and peak memory on a large
//! generated module. `oracle/bench/large_module.zig` builds the same module
//! with the Zig reference builder; `oracle/bench/run.sh` compares the two and
//! checks that both write byte-identical text and bitcode. See BENCHMARKS.md.
//!
//! - `cargo bench -p compiler-llvm-ir --bench large_module`: criterion
//!   timings of each phase.
//! - `cargo bench -p compiler-llvm-ir --bench large_module -- --report
//!   [--iterations N] [--write DIR]`: the table `large_module.zig` prints
//!   (median/min per phase, peak live heap, max RSS), optionally writing
//!   `DIR/rust.ll` and `DIR/rust.bc`.
//!
//! The generator below mirrors `large_module.zig` statement for statement:
//! the PRNG draws and the order in which types, constants and metadata are
//! interned must match for the outputs to be identical.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use criterion::{BatchSize, Criterion};
use gleam_llvm_ir::builder::*;

/// While `COUNTING` is set, counts live heap bytes (requested sizes) and
/// their high-water mark. Timed runs leave it off, so the counter does not
/// slow them down.
struct Counting;

static COUNTING: AtomicBool = AtomicBool::new(false);
static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);

fn grow(bytes: usize) {
    if COUNTING.load(Ordering::Relaxed) {
        let bytes = bytes as isize;
        let live = LIVE.fetch_add(bytes, Ordering::Relaxed) + bytes;
        PEAK.fetch_max(live, Ordering::Relaxed);
    }
}

fn shrink(bytes: usize) {
    if COUNTING.load(Ordering::Relaxed) {
        LIVE.fetch_sub(bytes as isize, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        shrink(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            shrink(layout.size());
            grow(new_size);
        }
        new
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const TRIPLE: &[u8] = b"x86_64-unknown-linux-gnu";
const DATA_LAYOUT: &[u8] =
    b"e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";
const PRODUCER: Producer<'static> = Producer {
    name: b"gleam-llvm-ir-bench",
    version: SemanticVersion {
        major: 1,
        minor: 0,
        patch: 0,
    },
};

/// The module's size. Must match `large_module.zig`'s `Params`.
#[derive(Clone, Copy)]
struct Params {
    functions: u32,
    globals: u32,
    /// Straight-line operations in each function's loop body.
    ops: u32,
    files: u32,
}

const FULL: Params = Params {
    functions: 3000,
    globals: 4000,
    ops: 64,
    files: 16,
};

/// Used when the bench binary runs as a test (`cargo test --benches`), so the
/// debug build stays quick.
const SMALL: Params = Params {
    functions: 30,
    globals: 40,
    ops: 16,
    files: 4,
};

/// splitmix64.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn below_i64(&mut self, n: u64) -> i64 {
        self.below(n) as i64
    }
}

fn ms(b: &mut Builder, text: &str) -> MetadataString {
    b.metadata_string(text.as_bytes())
}

fn flag(b: &mut Builder, behavior: i64, name: &str, value: i64) -> Metadata {
    let behavior = b.int_const(Type::I32, behavior);
    let behavior = b.metadata_constant(behavior);
    let name = ms(b, name).to_metadata();
    let value = b.int_const(Type::I32, value);
    let value = b.metadata_constant(value);
    b.metadata_tuple(&[behavior, name, value])
}

fn loc(line: u32, column: u32, sp: Metadata) -> DebugLocation {
    DebugLocation::Location(DebugLocationLocation {
        line,
        column,
        scope: sp.to_optional(),
        inlined_at: MetadataOptional::NONE,
    })
}

/// `call void @llvm.dbg.{value,declare}(metadata <value>, metadata <var>,
/// metadata !DIExpression())`.
fn debug_call(
    wip: &mut WipFunction<'_>,
    id: Intrinsic,
    value: Value,
    variable: Metadata,
    expression: Metadata,
) {
    let value = wip.debug_value(value).to_value();
    wip.call_intrinsic(
        FastMathKind::Normal,
        FunctionAttributes::NONE,
        id,
        &[],
        &[value, variable.to_value(), expression.to_value()],
        b"",
    );
}

#[derive(Clone, Copy)]
struct Global {
    variable: VariableIndex,
    is_array: bool,
}

/// A load of a random global (through a GEP for arrays).
fn load_global(wip: &mut WipFunction<'_>, rng: &mut Rng, globals: &[Global], arr4: Type) -> Value {
    let global = globals[rng.below(globals.len() as u64) as usize];
    let ptr = global.variable.to_value(wip.builder);
    let align = Alignment::from_byte_units(8);
    if global.is_array {
        let zero = wip.builder.int_value(Type::I64, 0);
        let index = rng.below_i64(4);
        let index = wip.builder.int_value(Type::I64, index);
        let elem = wip.gep(
            ConstantGetElementPtrKind::Inbounds,
            arr4,
            ptr,
            &[zero, index],
            b"",
        );
        wip.load(MemoryAccessKind::Normal, Type::I64, elem, align, b"")
    } else {
        wip.load(MemoryAccessKind::Normal, Type::I64, ptr, align, b"")
    }
}

/// Builds the benchmark module. Mirrors `large_module.zig`'s `build`.
fn build(p: Params) -> Builder {
    use FunctionInstructionTag as T;

    let target = Target::x86_64_linux_gnu();
    let mut builder = Builder::init(Options {
        strip: false,
        name: b"large_module",
        triple: TRIPLE,
        data_layout: DATA_LAYOUT,
        ..Options::new(&target)
    });
    let mut rng = Rng(42);
    let b = &mut builder;
    let align8 = Alignment::from_byte_units(8);

    // Debug info shared by every function.
    let mut files = Vec::new();
    for k in 0..p.files {
        let name = ms(b, &format!("file{k}.gleam"));
        let dir = ms(b, "/src/bench");
        files.push(b.debug_file(Some(name), Some(dir)));
    }
    let producer = ms(b, "gleam-bench");
    let cu = b.debug_compile_unit(
        Some(files[0]),
        Some(producer),
        None,
        None,
        MetadataCompileUnitOptions { optimized: false },
    );
    let name = b.string(b"llvm.dbg.cu");
    b.add_named_metadata(name, &[cu]);
    let debug_info_version = flag(b, 2, "Debug Info Version", 3);
    let dwarf_version = flag(b, 7, "Dwarf Version", 4);
    let name = b.string(b"llvm.module.flags");
    b.add_named_metadata(name, &[debug_info_version, dwarf_version]);
    let int_name = ms(b, "Int");
    let int_di = b.debug_signed_type(Some(int_name), 64);
    let types = b.metadata_tuple(&[int_di, int_di, int_di]);
    let sub_ty = b.debug_subroutine_type(Some(types));
    let empty_expr = b.debug_expression(&[]);

    // Types.
    let arr4 = b.array_type(4, Type::I64);
    let fn_ty = b.fn_type(Type::I64, &[Type::I64, Type::I64], TypeFunctionKind::Normal);

    // Globals: alternating `i64` scalars and internal `[4 x i64]` arrays.
    let mut globals = Vec::with_capacity(p.globals as usize);
    for k in 0..p.globals {
        let is_array = k % 2 == 1;
        let (name, ty) = if is_array {
            (b.strtab_string(format!("a{k}").as_bytes()), arr4)
        } else {
            (b.strtab_string(format!("g{k}").as_bytes()), Type::I64)
        };
        let variable = b.add_variable(name, ty, AddrSpace::DEFAULT);
        let init = if is_array {
            let mut elems = Vec::with_capacity(4);
            for _ in 0..4 {
                let value = rng.below_i64(1000);
                elems.push(b.int_const(Type::I64, value));
            }
            b.array_const(arr4, &elems)
        } else {
            let value = rng.below_i64(1_000_000);
            b.int_const(Type::I64, value)
        };
        variable.set_initializer(init, b);
        if is_array {
            let global = variable.ptr_const(b).global;
            global.set_linkage(Linkage::Internal, b);
        }
        if k % 5 == 0 {
            variable.set_alignment(Alignment::from_byte_units(16), b);
        }
        globals.push(Global { variable, is_array });
    }

    // Function declarations first, so calls can go anywhere.
    let mut functions = Vec::with_capacity(p.functions as usize);
    for i in 0..p.functions {
        let name = b.strtab_string(format!("f{i}").as_bytes());
        let f = b.add_function(fn_ty, name, AddrSpace::DEFAULT);
        if i % 3 == 0 {
            f.set_linkage(Linkage::Internal, b);
        }
        functions.push(f);
    }

    for i in 0..p.functions {
        let f = functions[i as usize];
        let file = files[(i % p.files) as usize];
        let base = 10 + (i / p.files) * (p.ops + 20);
        let sp_name = ms(b, &format!("f{i}"));
        let sp = b.debug_subprogram(
            Some(file),
            Some(sp_name),
            None,
            base,
            base,
            Some(sub_ty),
            MetadataSubprogramOptions {
                di_flags: MetadataDIFlags {
                    prototyped: true,
                    ..MetadataDIFlags::default()
                },
                sp_flags: MetadataSubprogramDISPFlags {
                    definition: true,
                    ..MetadataSubprogramDISPFlags::default()
                },
            },
            Some(cu),
        );
        f.set_subprogram(sp, b);
        let n_name = ms(b, "n");
        let p_n = b.debug_parameter(Some(n_name), Some(file), Some(sp), base, Some(int_di), 1);
        let seed_name = ms(b, "seed");
        let p_seed =
            b.debug_parameter(Some(seed_name), Some(file), Some(sp), base, Some(int_di), 2);
        let slot_name = ms(b, "slot");
        let v_slot = b.debug_local_var(
            Some(slot_name),
            Some(file),
            Some(sp),
            base + 1,
            Some(int_di),
        );
        let acc_name = ms(b, "acc");
        let v_acc = b.debug_local_var(Some(acc_name), Some(file), Some(sp), base + 1, Some(int_di));

        let mut wip = WipFunction::init(
            b,
            WipFunctionInitOptions {
                function: f,
                strip: false,
            },
        );
        let entry = wip.block(0, b"entry");
        let loop_ = wip.block(2, b"loop");
        let c0 = wip.block(1, b"c0");
        let c1 = wip.block(1, b"c1");
        let c2 = wip.block(1, b"c2");
        let latch = wip.block(4, b"latch");
        let exit = wip.block(1, b"exit");
        let n = wip.arg(0);
        let seed = wip.arg(1);

        // entry: spill `seed` and describe both parameters.
        wip.cursor = WipFunctionCursor {
            block: entry,
            instruction: 0,
        };
        wip.debug_location = loc(base, 1, sp);
        debug_call(&mut wip, Intrinsic::DbgValue, n, p_n, empty_expr);
        debug_call(&mut wip, Intrinsic::DbgValue, seed, p_seed, empty_expr);
        let slot = wip.alloca(
            FunctionInstructionAllocaKind::Normal,
            Type::I64,
            Value::NONE,
            align8,
            AddrSpace::DEFAULT,
            b"slot",
        );
        wip.store(MemoryAccessKind::Normal, seed, slot, align8);
        debug_call(&mut wip, Intrinsic::DbgDeclare, slot, v_slot, empty_expr);
        wip.br(loop_);

        // loop: a long chain of random operations on `acc`.
        wip.cursor = WipFunctionCursor {
            block: loop_,
            instruction: 0,
        };
        wip.debug_location = loc(base + 1, 3, sp);
        let i_phi = wip.phi(Type::I64, b"i");
        let acc_phi = wip.phi(Type::I64, b"acc");
        let iv = i_phi.to_value();
        let mut cur = acc_phi.to_value();
        for k in 0..p.ops {
            wip.debug_location = loc(base + 2 + k, 5, sp);
            let op = rng.below(16);
            let operand = match rng.below(4) {
                0 => iv,
                1 => {
                    let value = rng.below_i64(1000) + 1;
                    wip.builder.int_value(Type::I64, value)
                }
                2 => load_global(&mut wip, &mut rng, &globals, arr4),
                _ => wip.load(MemoryAccessKind::Normal, Type::I64, slot, align8, b""),
            };
            cur = match op {
                0..=2 => wip.bin(T::Add, cur, operand, b""),
                3 | 4 => wip.bin(T::Sub, cur, operand, b""),
                5 | 6 => wip.bin(T::Mul, cur, operand, b""),
                7 => wip.bin(T::Xor, cur, operand, b""),
                8 => wip.bin(T::And, cur, operand, b""),
                9 => wip.bin(T::Or, cur, operand, b""),
                10..=12 => {
                    let mask = wip.builder.int_value(Type::I64, 63);
                    let amount = wip.bin(T::And, operand, mask, b"");
                    let tag = match op {
                        10 => T::Shl,
                        11 => T::Lshr,
                        _ => T::Ashr,
                    };
                    wip.bin(tag, cur, amount, b"")
                }
                13 => {
                    let less = wip.icmp(IntegerCondition::Ult, cur, operand, b"");
                    wip.select(FastMathKind::Normal, less, cur, operand, b"")
                }
                14 => {
                    let count = wip.call_intrinsic(
                        FastMathKind::Normal,
                        FunctionAttributes::NONE,
                        Intrinsic::Ctpop,
                        &[Type::I64],
                        &[cur],
                        b"",
                    );
                    wip.bin(T::Add, count, operand, b"")
                }
                _ => {
                    wip.store(MemoryAccessKind::Normal, cur, slot, align8);
                    wip.bin(T::Add, cur, operand, b"")
                }
            };
            if k % 16 == 15 {
                debug_call(&mut wip, Intrinsic::DbgValue, cur, v_acc, empty_expr);
            }
        }
        wip.debug_location = loc(base + 2 + p.ops, 3, sp);
        let four = wip.builder.int_value(Type::I64, 4);
        let sel = wip.bin(T::Urem, cur, four, b"sel");
        let mut sw = wip.switch(sel, latch, 3, FunctionInstructionBrCondWeights::NONE);
        for (value, dest) in [(0, c0), (1, c1), (2, c2)] {
            let value = wip.builder.int_const(Type::I64, value);
            sw.add_case(value, dest, &mut wip);
        }
        sw.finish(&mut wip);

        // c0: call a random function.
        wip.cursor = WipFunctionCursor {
            block: c0,
            instruction: 0,
        };
        wip.debug_location = loc(base + 3 + p.ops, 5, sp);
        let callee = functions[rng.below(u64::from(p.functions)) as usize];
        let callee = callee.to_value(wip.builder);
        let v0 = wip.call(
            FunctionInstructionCallKind::Normal,
            CallConv::CCC,
            FunctionAttributes::NONE,
            fn_ty,
            callee,
            &[cur, iv],
            b"call",
        );
        wip.br(latch);

        // c1: max(cur, i).
        wip.cursor = WipFunctionCursor {
            block: c1,
            instruction: 0,
        };
        wip.debug_location = loc(base + 4 + p.ops, 5, sp);
        let greater = wip.icmp(IntegerCondition::Ugt, cur, iv, b"");
        let v1 = wip.select(FastMathKind::Normal, greater, cur, iv, b"max");
        wip.br(latch);

        // c2: reload the spill slot.
        wip.cursor = WipFunctionCursor {
            block: c2,
            instruction: 0,
        };
        wip.debug_location = loc(base + 5 + p.ops, 5, sp);
        let v2 = wip.load(MemoryAccessKind::Normal, Type::I64, slot, align8, b"reload");
        wip.br(latch);

        // latch: merge, count, loop.
        wip.cursor = WipFunctionCursor {
            block: latch,
            instruction: 0,
        };
        wip.debug_location = loc(base + 6 + p.ops, 3, sp);
        let acc2 = wip.phi(Type::I64, b"acc2");
        acc2.finish(&[cur, v0, v1, v2], &[loop_, c0, c1, c2], &mut wip);
        let one = wip.builder.int_value(Type::I64, 1);
        let next_i = wip.bin(T::Add, iv, one, b"next_i");
        let more = wip.icmp(IntegerCondition::Ult, next_i, n, b"more");
        wip.br_cond(more, loop_, exit, WipFunctionBrCondWeights::None);
        let zero = wip.builder.int_value(Type::I64, 0);
        i_phi.finish(&[zero, next_i], &[entry, latch], &mut wip);
        acc_phi.finish(&[seed, acc2.to_value()], &[entry, latch], &mut wip);

        // exit
        wip.cursor = WipFunctionCursor {
            block: exit,
            instruction: 0,
        };
        wip.debug_location = loc(base + 7 + p.ops, 3, sp);
        wip.ret(acc2.to_value());
        wip.finish();
        wip.deinit();
    }

    // A custom named metadata list: (name, index) for every 64th function.
    let mut tags = Vec::new();
    for i in (0..p.functions).step_by(64) {
        let name = ms(b, &format!("f{i}")).to_metadata();
        let index = b.int_const(Type::I32, i64::from(i));
        let index = b.metadata_constant(index);
        tags.push(b.metadata_tuple(&[name, index]));
    }
    let name = b.string(b"bench.functions");
    b.add_named_metadata(name, &tags);

    builder
}

fn print_text(b: &mut Builder) -> std::string::String {
    let mut text = std::string::String::new();
    b.print(&mut text).unwrap();
    text
}

fn bitcode(b: &mut Builder) -> Vec<u32> {
    b.to_bitcode(PRODUCER)
}

fn benches(c: &mut Criterion, p: Params) {
    let mut group = c.benchmark_group("large_module");
    group.sample_size(10);
    // print and total take about a second per iteration.
    group.measurement_time(Duration::from_secs(15));
    group.bench_function("build", |bench| bench.iter(|| build(p)));
    group.bench_function("print", |bench| {
        bench.iter_batched_ref(|| build(p), print_text, BatchSize::PerIteration)
    });
    group.bench_function("to_bitcode", |bench| {
        bench.iter_batched_ref(|| build(p), bitcode, BatchSize::PerIteration)
    });
    group.bench_function("total", |bench| {
        bench.iter(|| {
            let mut b = build(p);
            (print_text(&mut b), bitcode(&mut b))
        })
    });
    group.finish();
}

/// FNV-1a, so both programs can print a digest of their outputs.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The process's peak resident set size in bytes (`VmHWM`), Linux only.
fn max_rss() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

struct Sample {
    build: Duration,
    print: Duration,
    bitcode: Duration,
}

fn ms_of(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// `--report [--iterations N] [--write DIR] [--small]`: the same table as
/// `large_module.zig`.
fn report(args: &[std::string::String]) {
    let value = |flag: &str| {
        args.iter()
            .position(|arg| arg == flag)
            .map(|i| args[i + 1].clone())
    };
    let iterations: usize = value("--iterations").map_or(10, |n| n.parse().unwrap());
    let p = if args.iter().any(|arg| arg == "--small") {
        SMALL
    } else {
        FULL
    };

    // One untimed run for the outputs and module statistics.
    let mut b = build(p);
    let text = print_text(&mut b);
    let words = bitcode(&mut b);
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let instructions: usize = b.functions.iter().map(|f| f.instructions.len()).sum();
    println!(
        "large_module (rust{}): functions={} globals={} ops={} files={} iterations={iterations}",
        if cfg!(debug_assertions) {
            ", DEBUG BUILD"
        } else {
            ""
        },
        p.functions,
        p.globals,
        p.ops,
        p.files
    );
    println!(
        "module: {} globals ({} functions incl. intrinsics, {} variables), {} instructions, \
         {} types, {} constants, {} metadata items",
        b.globals.len(),
        b.functions.len(),
        b.variables.len(),
        instructions,
        b.type_items.len(),
        b.constant_items.len(),
        b.metadata_items.len(),
    );
    println!(
        "output: text {} bytes (fnv1a {:016x}), bitcode {} bytes (fnv1a {:016x})",
        text.len(),
        fnv1a(text.as_bytes()),
        bytes.len(),
        fnv1a(&bytes)
    );
    if let Some(dir) = value("--write") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(format!("{dir}/rust.ll"), &text).unwrap();
        std::fs::write(format!("{dir}/rust.bc"), &bytes).unwrap();
    }
    drop((b, text, words, bytes));

    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let t0 = Instant::now();
        let mut b = build(p);
        let t1 = Instant::now();
        let text = std::hint::black_box(print_text(&mut b));
        let t2 = Instant::now();
        let words = std::hint::black_box(bitcode(&mut b));
        let t3 = Instant::now();
        drop((b, text, words));
        samples.push(Sample {
            build: t1 - t0,
            print: t2 - t1,
            bitcode: t3 - t2,
        });
    }

    // One more run, counting heap bytes.
    LIVE.store(0, Ordering::Relaxed);
    PEAK.store(0, Ordering::Relaxed);
    COUNTING.store(true, Ordering::Relaxed);
    let mut b = build(p);
    let peak_build = PEAK.load(Ordering::Relaxed);
    let text = std::hint::black_box(print_text(&mut b));
    let words = std::hint::black_box(bitcode(&mut b));
    let peak = PEAK.load(Ordering::Relaxed);
    drop((b, text, words));
    COUNTING.store(false, Ordering::Relaxed);

    println!("phase          median ms      min ms");
    let phase = |name: &str, f: &dyn Fn(&Sample) -> Duration| {
        let mut times: Vec<Duration> = samples.iter().map(f).collect();
        times.sort();
        println!(
            "{name:<12} {:>11.2} {:>11.2}",
            ms_of(times[times.len() / 2]),
            ms_of(times[0])
        );
    };
    phase("build", &|s| s.build);
    phase("print", &|s| s.print);
    phase("to_bitcode", &|s| s.bitcode);
    phase("total", &|s| s.build + s.print + s.bitcode);
    println!(
        "peak live heap: build {:.1} MiB, build+print+to_bitcode {:.1} MiB",
        mib(peak_build as u64),
        mib(peak as u64)
    );
    match max_rss() {
        Some(rss) => println!("max RSS: {:.1} MiB", mib(rss)),
        None => println!("max RSS: n/a"),
    }
}

fn main() {
    let args: Vec<std::string::String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--report") {
        report(&args);
        return;
    }
    // `cargo test --benches` runs this binary once per benchmark in a debug
    // build: keep that quick.
    let p = if cfg!(debug_assertions) { SMALL } else { FULL };
    let mut c = Criterion::default().configure_from_args();
    benches(&mut c, p);
    c.final_summary();
}
