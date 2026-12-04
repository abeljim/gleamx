pub fn length(s: String) -> Int {
  case s {
    "" -> 0
    _ -> 1
  }
}

/// Tail calls between two modules, through a private function.
pub fn bounce(n: Int, label: String) -> Int {
  case n {
    0 -> length(label)
    _ -> back(n - 1, label, n)
  }
}

fn back(n: Int, label: String, _previous: Int) -> Int {
  bounce(n, label)
}
