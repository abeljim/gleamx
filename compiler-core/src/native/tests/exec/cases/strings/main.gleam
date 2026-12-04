import exec_io.{bool, println}

fn describe(s: String) -> String {
  case s {
    "" -> "empty"
    "héllo" -> "accented hello"
    "😀" -> "grinning face"
    "a\"b" -> "quote"
    "tab\there" -> "tab"
    _ -> "other: " <> s
  }
}

fn repeat(s: String, times: Int, acc: String) -> String {
  case times {
    0 -> acc
    _ -> repeat(s, times - 1, acc <> s)
  }
}

pub fn main() -> Nil {
  println("plain")
  println("quote \" backslash \\ tab [\t] carriage [\r]")
  println("form feed [\f] newline [\n]")
  println("unicode escapes: \u{48}\u{49} \u{e9} \u{1F600} \u{10FFFF}")
  println("literal unicode: héllo wörld 日本語 😀")
  println("nul [\u{0}] byte")
  println("" <> "" <> "concat" <> "" <> "!")
  println(describe(""))
  println(describe("h" <> "éllo"))
  println(describe("\u{1F600}"))
  println(describe("a\"b"))
  println(describe("tab\there"))
  println(describe("nothing"))
  println(bool("abc" == "abc") <> " " <> bool("abc" == "abd"))
  println(bool("abc" != "ab") <> " " <> bool("" == ""))
  println(bool("é" == "\u{e9}") <> " " <> bool("e\u{301}" == "\u{e9}"))
  let long = repeat("ab", 5000, "")
  println(bool(long == repeat("a", 1, "") <> repeat("ba", 4999, "") <> "b"))
  println(repeat("xyz", 4, ">"))
  let multi =
    "line one
line two"
  println(multi)
}
