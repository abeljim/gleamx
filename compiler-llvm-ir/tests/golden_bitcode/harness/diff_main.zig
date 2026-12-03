//! Differential harness for the Rust `print` and `toBitcode` port: builds
//! each oracle case (plus `extra.zig`) with the reference builder
//! (`oracle/reference/Builder.zig`: Zig 0.17.1 plus Roc's additions) and
//! writes `<name>.dump` (the builder state print and toBitcode read),
//! `<name>.ll` (reference print) and `<name>.bc` (reference toBitcode).
//! Like `oracle/main.zig`, it prints before writing the bitcode.

const std = @import("std");
const Builder = @import("reference/Builder.zig");

const areas = .{
    @import("cases/module.zig"),
    @import("cases/globals.zig"),
    @import("cases/types.zig"),
    @import("cases/attributes.zig"),
    @import("cases/constants.zig"),
    @import("cases/instructions.zig"),
    @import("cases/intrinsics.zig"),
    @import("cases/debug.zig"),
    @import("cases/combined.zig"),
    @import("cases/extra.zig"),
};

const Case = struct {
    name: []const u8,
    build: *const fn (std.mem.Allocator) anyerror!Builder,
};

const all: []const Case = blk: {
    @setEvalBranchQuota(100_000);
    var list: []const Case = &.{};
    for (areas) |area| {
        for (@typeInfo(area).@"struct".decl_names) |decl_name| {
            const build = struct {
                fn build(gpa: std.mem.Allocator) anyerror!Builder {
                    return @field(area, decl_name)(gpa);
                }
            }.build;
            list = list ++ [_]Case{.{ .name = decl_name, .build = &build }};
        }
    }
    break :blk list;
};

pub const producer: Builder.Producer = .{
    .name = "gleam-llvm-ir-oracle",
    .version = .{ .major = 1, .minor = 0, .patch = 0 },
};

fn word(x: anytype) u64 {
    const T = @TypeOf(x);
    return switch (@typeInfo(T)) {
        .int, .comptime_int => @intCast(x),
        .bool => @intFromBool(x),
        .@"enum" => @intCast(@intFromEnum(x)),
        .@"struct" => |s| if (s.layout == .@"packed")
            @as(@Int(.unsigned, @bitSizeOf(T)), @bitCast(x))
        else
            @compileError("unsupported struct " ++ @typeName(T)),
        else => @compileError("unsupported " ++ @typeName(T)),
    };
}

fn line(w: *std.Io.Writer, name: []const u8, items: anytype) !void {
    try w.print("{s}", .{name});
    for (items) |item| try w.print(" {d}", .{word(item)});
    try w.writeAll("\n");
}

fn scalar(w: *std.Io.Writer, name: []const u8, x: anytype) !void {
    try w.print("{s} {d}\n", .{ name, word(x) });
}

fn dump(b: *Builder, w: *std.Io.Writer) !void {
    try scalar(w, "strip", b.strip);
    try scalar(w, "dwarf_source_language", b.dwarf_source_language);
    try scalar(w, "source_filename", b.source_filename);
    try scalar(w, "target_triple", b.target_triple);
    try scalar(w, "data_layout", b.data_layout.string_repr);
    try line(w, "module_asm", b.module_asm.items);
    try line(w, "string_indices", b.string_indices.items);
    try line(w, "string_bytes", b.string_bytes.items);
    try line(w, "type_items", b.type_items.items);
    try line(w, "type_extra", b.type_extra.items);
    {
        try w.writeAll("attributes");
        for (b.attributes.keys()) |key| try w.print(" {d} {d}", .{ word(key.kind), key.value });
        try w.writeAll("\n");
    }
    try line(w, "attributes_indices", b.attributes_indices.items);
    try line(w, "attributes_extra", b.attributes_extra.items);
    try line(w, "function_attributes_set", b.function_attributes_set.keys());
    try line(w, "strtab_string_indices", b.strtab_string_indices.items);
    try line(w, "strtab_string_bytes", b.strtab_string_bytes.items);
    try line(w, "constant_tags", b.constant_items.items(.tag));
    try line(w, "constant_datas", b.constant_items.items(.data));
    try line(w, "constant_extra", b.constant_extra.items);
    try line(w, "constant_limbs", b.constant_limbs.items);
    try line(w, "alignment_forward_references", b.alignment_forward_references.items);
    try scalar(w, "metadata_map_count", b.metadata_map.count());
    try line(w, "metadata_tags", b.metadata_items.items(.tag));
    try line(w, "metadata_datas", b.metadata_items.items(.data));
    try line(w, "metadata_extra", b.metadata_extra.items);
    try line(w, "metadata_limbs", b.metadata_limbs.items);
    try line(w, "metadata_forward_references", b.metadata_forward_references.items);
    {
        try w.writeAll("metadata_named");
        for (b.metadata_named.keys(), b.metadata_named.values()) |key, value|
            try w.print(" {d} {d} {d}", .{ word(key), value.len, value.index });
        try w.writeAll("\n");
    }
    try scalar(w, "metadata_string_map_count", b.metadata_string_map.count());
    try line(w, "metadata_string_indices", b.metadata_string_indices.items);
    try line(w, "metadata_string_bytes", b.metadata_string_bytes.items);
    {
        try w.writeAll("globals");
        for (b.globals.keys(), b.globals.values()) |key, g| {
            const kind_tag: u32, const kind_data: u32 = switch (g.kind) {
                .alias => |x| .{ 0, @intFromEnum(x) },
                .variable => |x| .{ 1, @intFromEnum(x) },
                .function => |x| .{ 2, @intFromEnum(x) },
                .replaced => |x| .{ 3, @intFromEnum(x) },
            };
            try w.print(" {d} {d} {d} {d} {d} {d} {d} {d} {d} {d} {d} {d} {d}", .{
                word(key),                  word(g.linkage),     word(g.preemption),
                word(g.visibility),         word(g.dll_storage_class), word(g.unnamed_addr),
                word(g.addr_space),         word(g.externally_initialized), word(g.type),
                word(g.partition),          word(g.dbg),         kind_tag,
                kind_data,
            });
        }
        try w.writeAll("\n");
    }
    {
        try w.writeAll("variables");
        for (b.variables.items) |v| try w.print(" {d} {d} {d} {d} {d} {d} {d}", .{
            word(v.global), word(v.thread_local), word(v.mutability),
            word(v.init),   word(v.section),      word(v.comdat),
            word(v.alignment),
        });
        try w.writeAll("\n");
    }
    {
        try w.writeAll("comdats");
        for (b.comdats.items) |c| try w.print(" {d} {d}", .{ word(c.name), word(c.selection_kind) });
        try w.writeAll("\n");
    }
    {
        try w.writeAll("aliases");
        for (b.aliases.items) |a| try w.print(" {d} {d} {d}", .{ word(a.global), word(a.thread_local), word(a.aliasee) });
        try w.writeAll("\n");
    }
    for (b.functions.items) |f| {
        const len = f.instructions.len;
        try w.print("function {d} {d} {d} {d} {d} {d} {d}\n", .{
            word(f.global), word(f.call_conv), word(f.attributes), word(f.section), word(f.comdat), word(f.alignment),
            // `strip` is undefined for declarations made by `addFunction`.
            if (len == 0) 1 else word(f.strip),
        });
        try w.writeAll("blocks");
        for (f.blocks) |blk| try w.print(" {d}", .{word(blk.instruction)});
        try w.writeAll("\n");
        try line(w, "instruction_tags", f.instructions.items(.tag));
        try line(w, "instruction_datas", f.instructions.items(.data));
        try line(w, "names", f.names[0..len]);
        try line(w, "value_indices", f.value_indices[0..len]);
        try w.writeAll("debug_locations");
        var it = f.debug_locations.iterator();
        while (it.next()) |entry| switch (entry.value_ptr.*) {
            .no_location => try w.print(" {d} 0 0 0 0 0", .{word(entry.key_ptr.*)}),
            .location => |loc| try w.print(" {d} 1 {d} {d} {d} {d}", .{
                word(entry.key_ptr.*), loc.line, loc.column, word(loc.scope), word(loc.inlined_at),
            }),
        };
        try w.writeAll("\n");
        try line(w, "debug_values", f.debug_values);
        try line(w, "extra", f.extra);
    }
}

pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(init.arena.allocator());

    const cwd = std.Io.Dir.cwd();
    try cwd.createDirPath(io, args[1]);
    var out_dir = try cwd.openDir(io, args[1], .{});
    defer out_dir.close(io);

    var list: std.Io.Writer.Allocating = .init(gpa);
    defer list.deinit();

    for (all) |case| {
        var builder = try case.build(gpa);
        defer builder.deinit();
        var name_buf: [256]u8 = undefined;

        var aw: std.Io.Writer.Allocating = .init(gpa);
        defer aw.deinit();
        try dump(&builder, &aw.writer);
        try out_dir.writeFile(io, .{
            .sub_path = try std.fmt.bufPrint(&name_buf, "{s}.dump", .{case.name}),
            .data = aw.written(),
        });

        try builder.printToFilePath(io, out_dir, try std.fmt.bufPrint(&name_buf, "{s}.ll", .{case.name}));

        const words = try builder.toBitcode(gpa, producer);
        defer gpa.free(words);
        const bytes = try gpa.alloc(u8, words.len * 4);
        defer gpa.free(bytes);
        for (words, 0..) |w, i| std.mem.writeInt(u32, bytes[i * 4 ..][0..4], w, .little);
        try out_dir.writeFile(io, .{
            .sub_path = try std.fmt.bufPrint(&name_buf, "{s}.bc", .{case.name}),
            .data = bytes,
        });
        try list.writer.print("{s}\n", .{case.name});
    }
    try out_dir.writeFile(io, .{ .sub_path = "cases.txt", .data = list.written() });
}
