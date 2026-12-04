//// Constants built from another module's constants: each is inlined from
//// the module interface.

import config.{type Setting, Setting}

pub const answer_twice = #(config.answer, config.answer)

pub const all_numbers = [config.numbers, config.empty, [4]]

pub const more = [0, config.answer]

pub const nested_again = #(config.nested, config.pair)

pub const levels = [config.low, config.high, config.High(3)]

pub const wrapped = Setting("wrapped", config.high, config.numbers)

pub const all_settings = #(config.settings, config.setting)

pub const functions = [config.double_ref, config.triple_ref, config.double]

pub const operations = config.operations

pub const tagged = config.tagged_operations

pub const maker = config.make_high

pub const revealed = config.reveal

pub const message = config.greeting <> "!"

pub fn first_setting() -> Setting {
  let assert [first, ..] = config.settings
  first
}
