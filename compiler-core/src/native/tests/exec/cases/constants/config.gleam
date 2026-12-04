pub type Level {
  Low
  High(amount: Int)
}

pub type Setting {
  Setting(name: String, level: Level, values: List(Int))
}

pub const answer = 42

pub const pi = 3.14

pub const name = "config"

pub const greeting = name <> " says hi"

pub const empty = []

pub const numbers = [1, 2, 3]

pub const pair = #("pair", 2.5)

pub const nested = #(numbers, [pair, pair], #(answer, #(name)))

pub const low = Low

pub const high = High(7)

pub const setting = Setting("volume", High(11), numbers)

pub const settings = [setting, Setting("bass", Low, [])]

/// Function references: public, private and a constructor.
pub const double_ref = double

pub const triple_ref = triple

pub const make_high = High

pub const operations = [double, triple, increment]

pub const tagged_operations = [#("double", double), #("triple", triple)]

/// A private constant referenced by a public one.
const secret = [100, 200]

pub const reveal = #(secret, "revealed")

pub fn double(x: Int) -> Int {
  x * 2
}

fn triple(x: Int) -> Int {
  x * 3
}

fn increment(x: Int) -> Int {
  x + 1
}
