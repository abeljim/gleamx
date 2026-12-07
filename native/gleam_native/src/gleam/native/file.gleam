//// Files, without stopping other processes: calls that can wait for the
//// disk run on the runtime's thread pool while the calling process waits,
//// the others running meanwhile. Reads of what is in the system's page
//// cache are made at once.
////
//// An open file belongs to the process that opened it, and closes when
//// that process exits.

import gleam/native/process.{type Pid}
import gleam/result

/// A file open to read.
pub opaque type File {
  File(handle: Int)
}

/// The runtime makes these values: the constructors' order is fixed (see
/// `gleam_native_file.c`).
pub type FileError {
  /// Nothing is at the path (or a directory in it is not one).
  NotFound
  /// The program may not do that with the file.
  PermissionDenied
  /// The path is a directory's.
  IsDirectory
  /// The file is closed.
  Closed
  /// Any other error, as the system words it.
  Failed(reason: String)
}

/// The runtime makes these values: the constructors' order is fixed.
pub type FileKind {
  RegularFile
  Directory
  /// A device, a socket, a FIFO...
  Other
}

/// The runtime makes these values: the fields' order is fixed.
pub type FileInfo {
  FileInfo(
    /// In bytes.
    size: Int,
    kind: FileKind,
    /// When it was last changed, in seconds since 1970-01-01 00:00 UTC.
    modified: Int,
  )
}

/// Opens a file to read. An error (`IsDirectory`) for a directory.
pub fn open(path: String) -> Result(File, FileError) {
  file_open(path) |> result.map(File)
}

/// What an open file is: its size when this is called, and so on.
pub fn info(file: File) -> Result(FileInfo, FileError) {
  file_info(file.handle)
}

/// What the file at `path` is (following symbolic links).
@external(native, "../../gleam_native_file.c", "gleam_native_file_path_info")
pub fn path_info(path: String) -> Result(FileInfo, FileError)

/// Reads up to `count` bytes from `offset`: fewer at the end of the file
/// (none past it).
pub fn read(
  from file: File,
  at offset: Int,
  bytes count: Int,
) -> Result(BitArray, FileError) {
  file_read(file.handle, offset, count)
}

/// Closes a file.
pub fn close(file: File) -> Nil {
  file_close(file.handle)
}

/// Gives a file of the running process to another process, so that it
/// closes when that one exits instead: see `tcp.give`.
pub fn give(file: File, to pid: Pid) -> Result(Nil, Nil) {
  case file_give(file.handle, pid) {
    True -> Ok(Nil)
    False -> Error(Nil)
  }
}

/// The runtime's handle of a file: for the native code of other packages
/// (gleam_rt.h).
@internal
pub fn file_handle(file: File) -> Int {
  file.handle
}

/// The bytes of the file at `path`.
@external(native, "../../gleam_native_file.c", "gleam_native_file_read_file")
pub fn read_file(path: String) -> Result(BitArray, FileError)

/// Makes the file at `path` hold `bytes` (making it if needed).
@external(native, "../../gleam_native_file.c", "gleam_native_file_write_file")
pub fn write_file(path: String, bytes: BitArray) -> Result(Nil, FileError)

/// Deletes the file at `path` (not a directory).
@external(native, "../../gleam_native_file.c", "gleam_native_file_delete")
pub fn delete(path: String) -> Result(Nil, FileError)

@external(native, "../../gleam_native_file.c", "gleam_native_file_open")
fn file_open(path: String) -> Result(Int, FileError)

@external(native, "../../gleam_native_file.c", "gleam_native_file_info")
fn file_info(handle: Int) -> Result(FileInfo, FileError)

@external(native, "../../gleam_native_file.c", "gleam_native_file_read")
fn file_read(
  handle: Int,
  offset: Int,
  count: Int,
) -> Result(BitArray, FileError)

@external(native, "../../gleam_native_file.c", "gleam_native_file_close")
fn file_close(handle: Int) -> Nil

@external(native, "../../gleam_native_tcp.c", "gleam_native_tcp_give")
fn file_give(handle: Int, pid: Pid) -> Bool
