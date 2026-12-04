import config.{type Level, High, Low}
import derived
import exec_io.{bool, float, int, ints, list, println}

const local_numbers = [10, 20]

const local_nested = #(local_numbers, #(local_numbers, "local"))

const local_imported = [config.answer, config.answer]

const local_functions = [config.double, local_double]

const local_pair = derived.answer_twice

fn local_double(x: Int) -> Int {
  x * 2
}

fn level(level: Level) -> String {
  case level {
    Low -> "Low"
    High(amount) -> "High(" <> int(amount) <> ")"
  }
}

fn setting(setting: config.Setting) -> String {
  setting.name <> " " <> level(setting.level) <> " " <> ints(setting.values)
}

fn apply_all(functions: List(fn(Int) -> Int), x: Int) -> String {
  ints(map(functions, fn(f) { f(x) }))
}

fn map(list: List(a), f: fn(a) -> b) -> List(b) {
  case list {
    [] -> []
    [first, ..rest] -> [f(first), ..map(rest, f)]
  }
}

pub fn main() -> Nil {
  // Scalars, local and imported.
  println(int(config.answer) <> " " <> float(config.pi) <> " " <> config.name)
  println(config.greeting <> " / " <> derived.message)

  // Compound constants of this module, of another module, and of a module
  // built from another module's constants.
  println(ints(local_numbers) <> " " <> ints(local_nested.1.0) <> local_nested.1.1)
  println(ints(local_imported))
  println(ints(config.numbers) <> " " <> ints(config.empty))
  println(config.pair.0 <> " " <> float(config.pair.1))
  let #(numbers, pairs, #(answer, #(name))) = config.nested
  println(ints(numbers) <> int(list_length(pairs)) <> int(answer) <> name)
  println(int(local_pair.0 + local_pair.1))
  println(list(derived.all_numbers, ints))
  println(ints(derived.more))
  println(int({ derived.nested_again.0 }.2.0) <> " " <> { derived.nested_again.1 }.0)
  println(list(derived.levels, level))
  println(level(config.low) <> " " <> level(config.high))
  println(setting(config.setting) <> " / " <> setting(derived.wrapped))
  println(list(config.settings, setting))
  println(list({ derived.all_settings }.0, setting))
  println(setting(derived.first_setting()))
  println(ints({ derived.revealed }.0) <> " " <> { config.reveal }.1)

  // Function references in constants, including private functions of
  // another module and constructors.
  println(int(config.double_ref(5)) <> " " <> int(config.triple_ref(5)))
  println(apply_all(config.operations, 10))
  println(apply_all(derived.operations, 100))
  println(apply_all(derived.functions, 1))
  println(apply_all(local_functions, 3))
  println(list(derived.tagged, fn(t) { t.0 <> "=" <> int(t.1(7)) }))
  println(level(config.make_high(1)) <> " " <> level(derived.maker(2)))

  // Equality between copies of the same constant.
  println(bool(config.numbers == [1, 2, 3]) <> " " <> bool(derived.wrapped.values == config.numbers))
  println(bool(derived.levels == [Low, High(7), High(3)]))
  println(bool(derived.all_settings.1 == config.setting))

  // Imported constants in guards.
  let other = config.Setting("x", High(1), [])
  println(guard(Low, other) <> " " <> guard(High(7), other))
  println(guard(High(1), config.setting) <> " " <> guard(High(2), derived.wrapped))
  println(guard(High(2), other))
}

fn guard(level: Level, setting: config.Setting) -> String {
  case level {
    _ if level == config.low -> "low"
    _ if level == config.high -> "high"
    _ if setting == config.setting -> "the setting"
    _ if setting.values == config.numbers -> "the numbers"
    _ -> "other"
  }
}

fn list_length(list: List(a)) -> Int {
  case list {
    [] -> 0
    [_, ..rest] -> 1 + list_length(rest)
  }
}
