//// Patterns binding literals (`1 as n`), whole values (`[..] as all`) and
//// the same subject twice; guards on escaped strings.

import exec_io.{bool, float, int, ints, println}

fn literal_ints(n: Int) -> String {
  case n {
    1 as one | 2 as one -> "small " <> int(one)
    -7 as minus_seven -> "minus " <> int(minus_seven)
    0x10 as sixteen -> "hex " <> int(sixteen)
    other -> "other " <> int(other)
  }
}

fn literal_strings(s: String) -> String {
  case s {
    "tab\there" as matched -> "escaped: [" <> matched <> "]"
    "😀" as face -> "face " <> face
    "" as empty -> "empty [" <> empty <> "]"
    other if other == "new\nline" -> "a newline"
    other -> "other " <> other
  }
}

fn literal_floats(x: Float) -> String {
  case x {
    1.5 as y -> "one and a half " <> float(y)
    1.0e3 as y -> "a thousand " <> float(y)
    -0.25 as y -> "negative quarter " <> float(y)
    1. as y -> "one " <> float(y)
    _ -> "other"
  }
}

fn same_subject_twice(list: List(Int)) -> String {
  case list, list {
    [], _ -> "empty"
    [x], [y] -> "one " <> int(x + y)
    [x, ..], [_, y, ..] -> "first and second " <> int(x) <> " " <> int(y)
    _, _ -> "impossible"
  }
}

fn whole(values: #(List(Int), Bool)) -> String {
  case values {
    #([first, ..] as list, True) as all ->
      int(first) <> ints(list) <> bool(all.1)
    #(list, flag) -> ints(list) <> bool(flag)
  }
}

pub fn main() -> Nil {
  println(exec_io.list([1, 2, -7, 16, 3], literal_ints))
  println(
    exec_io.list(["tab\there", "😀", "", "new\nline", "x"], literal_strings),
  )
  println(exec_io.list([1.5, 1000.0, -0.25, 1.0, 2.0], literal_floats))
  println(same_subject_twice([]))
  println(same_subject_twice([4]))
  println(same_subject_twice([4, 5, 6]))
  println(whole(#([1, 2], True)) <> " " <> whole(#([], False)))
}
