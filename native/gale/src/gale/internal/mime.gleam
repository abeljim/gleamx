//// Media types of files, by their extension.

import gleam/string

/// The media type of a file at `path` (`application/octet-stream` when its
/// extension is not known). Text types are UTF-8.
pub fn of(path: String) -> String {
  let name = case string.split(path, "/") |> last {
    Ok(name) -> name
    Error(Nil) -> path
  }
  case string.split(name, ".") {
    [_, _, ..] as parts ->
      case last(parts) {
        Ok(extension) -> of_extension(string.lowercase(extension))
        Error(Nil) -> default
      }
    _ -> default
  }
}

const default = "application/octet-stream"

fn last(items: List(String)) -> Result(String, Nil) {
  case items {
    [] -> Error(Nil)
    [item] -> Ok(item)
    [_, ..rest] -> last(rest)
  }
}

fn of_extension(extension: String) -> String {
  case extension {
    // Text
    "html" | "htm" -> "text/html; charset=utf-8"
    "css" -> "text/css; charset=utf-8"
    "js" | "mjs" | "cjs" -> "text/javascript; charset=utf-8"
    "txt" | "text" | "log" -> "text/plain; charset=utf-8"
    "md" | "markdown" -> "text/markdown; charset=utf-8"
    "csv" -> "text/csv; charset=utf-8"
    "tsv" -> "text/tab-separated-values; charset=utf-8"
    "xml" -> "application/xml"
    "ics" -> "text/calendar; charset=utf-8"
    "vtt" -> "text/vtt; charset=utf-8"
    "json" | "map" -> "application/json"
    "jsonld" -> "application/ld+json"
    "webmanifest" -> "application/manifest+json"
    "yaml" | "yml" -> "application/yaml"
    "toml" -> "application/toml"
    "gleam" -> "text/x-gleam; charset=utf-8"
    // Images
    "png" -> "image/png"
    "jpg" | "jpeg" | "jfif" -> "image/jpeg"
    "gif" -> "image/gif"
    "webp" -> "image/webp"
    "avif" -> "image/avif"
    "svg" | "svgz" -> "image/svg+xml"
    "ico" -> "image/vnd.microsoft.icon"
    "bmp" -> "image/bmp"
    "tif" | "tiff" -> "image/tiff"
    "apng" -> "image/apng"
    // Fonts
    "woff" -> "font/woff"
    "woff2" -> "font/woff2"
    "ttf" -> "font/ttf"
    "otf" -> "font/otf"
    "eot" -> "application/vnd.ms-fontobject"
    // Audio and video
    "mp3" -> "audio/mpeg"
    "wav" -> "audio/wav"
    "ogg" | "oga" -> "audio/ogg"
    "opus" -> "audio/opus"
    "flac" -> "audio/flac"
    "aac" -> "audio/aac"
    "m4a" -> "audio/mp4"
    "weba" -> "audio/webm"
    "mid" | "midi" -> "audio/midi"
    "mp4" | "m4v" -> "video/mp4"
    "webm" -> "video/webm"
    "ogv" -> "video/ogg"
    "mov" -> "video/quicktime"
    "avi" -> "video/x-msvideo"
    "mpeg" | "mpg" -> "video/mpeg"
    "mkv" -> "video/x-matroska"
    "ts" -> "video/mp2t"
    "m3u8" -> "application/vnd.apple.mpegurl"
    // Other
    "wasm" -> "application/wasm"
    "pdf" -> "application/pdf"
    "zip" -> "application/zip"
    "gz" | "tgz" -> "application/gzip"
    "tar" -> "application/x-tar"
    "bz2" -> "application/x-bzip2"
    "xz" -> "application/x-xz"
    "zst" -> "application/zstd"
    "7z" -> "application/x-7z-compressed"
    "rtf" -> "application/rtf"
    "epub" -> "application/epub+zip"
    "doc" -> "application/msword"
    "docx" ->
      "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    "xls" -> "application/vnd.ms-excel"
    "xlsx" ->
      "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    "ppt" -> "application/vnd.ms-powerpoint"
    "pptx" ->
      "application/vnd.openxmlformats-officedocument.presentationml.presentation"
    _ -> default
  }
}
