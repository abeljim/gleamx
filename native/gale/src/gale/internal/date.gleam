//// HTTP dates (RFC 9110 5.6.7): `Sun, 06 Nov 1994 08:49:37 GMT`.

import gleam/int
import gleam/list
import gleam/string

const weekdays = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"]

const months = [
  "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
  "Dec",
]

/// The HTTP date of `seconds` since 1970-01-01 00:00 UTC.
pub fn format(seconds: Int) -> String {
  let days = floor_divide(seconds, 86_400)
  let in_day = seconds - days * 86_400
  let #(year, month, day) = civil_from_days(days)
  let assert Ok(weekday) = at(weekdays, modulo(days, 7))
  let assert Ok(month_name) = at(months, month - 1)
  weekday
  <> ", "
  <> pad(day, 2)
  <> " "
  <> month_name
  <> " "
  <> pad(year, 4)
  <> " "
  <> pad(in_day / 3600, 2)
  <> ":"
  <> pad(in_day % 3600 / 60, 2)
  <> ":"
  <> pad(in_day % 60, 2)
  <> " GMT"
}

/// The seconds since 1970-01-01 00:00 UTC of an HTTP date in its preferred
/// format (the one `format` makes, and browsers send back).
pub fn parse(date: String) -> Result(Int, Nil) {
  case string.split(date, " ") {
    [_weekday, day, month, year, time, "GMT"] -> {
      use day <- try_int(day)
      use year <- try_int(year)
      use month <- try(index_of(months, month, 1))
      case string.split(time, ":") {
        [hours, minutes, seconds] -> {
          use hours <- try_int(hours)
          use minutes <- try_int(minutes)
          use seconds <- try_int(seconds)
          case
            day >= 1 && day <= 31 && hours < 24 && minutes < 60 && seconds < 61
          {
            True ->
              Ok(
                days_from_civil(year, month, day)
                * 86_400
                + hours
                * 3600
                + minutes
                * 60
                + seconds,
              )
            False -> Error(Nil)
          }
        }
        _ -> Error(Nil)
      }
    }
    _ -> Error(Nil)
  }
}

fn try_int(text: String, then: fn(Int) -> Result(Int, Nil)) -> Result(Int, Nil) {
  case int.parse(text) {
    Ok(value) if value >= 0 -> then(value)
    _ -> Error(Nil)
  }
}

fn try(
  result: Result(Int, Nil),
  then: fn(Int) -> Result(Int, Nil),
) -> Result(Int, Nil) {
  case result {
    Ok(value) -> then(value)
    Error(Nil) -> Error(Nil)
  }
}

fn index_of(items: List(String), item: String, index: Int) -> Result(Int, Nil) {
  case items {
    [] -> Error(Nil)
    [first, ..] if first == item -> Ok(index)
    [_, ..rest] -> index_of(rest, item, index + 1)
  }
}

fn at(items: List(String), index: Int) -> Result(String, Nil) {
  list.drop(items, index) |> list.first
}

fn pad(value: Int, width: Int) -> String {
  string.pad_start(int.to_string(value), width, "0")
}

fn floor_divide(a: Int, b: Int) -> Int {
  case a >= 0 {
    True -> a / b
    False -> { a - b + 1 } / b
  }
}

fn modulo(a: Int, b: Int) -> Int {
  a - floor_divide(a, b) * b
}

/// The year, month and day of a day since 1970-01-01 (Howard Hinnant's
/// civil_from_days).
fn civil_from_days(days: Int) -> #(Int, Int, Int) {
  let z = days + 719_468
  let era = floor_divide(z, 146_097)
  let day_of_era = z - era * 146_097
  let year_of_era =
    {
      day_of_era
      - day_of_era
      / 1460
      + day_of_era
      / 36_524
      - day_of_era
      / 146_096
    }
    / 365
  let day_of_year =
    day_of_era - { 365 * year_of_era + year_of_era / 4 - year_of_era / 100 }
  let shifted_month = { 5 * day_of_year + 2 } / 153
  let day = day_of_year - { 153 * shifted_month + 2 } / 5 + 1
  let month = case shifted_month < 10 {
    True -> shifted_month + 3
    False -> shifted_month - 9
  }
  let year = year_of_era + era * 400
  let year = case month <= 2 {
    True -> year + 1
    False -> year
  }
  #(year, month, day)
}

/// The day since 1970-01-01 of a year, month and day (days_from_civil).
fn days_from_civil(year: Int, month: Int, day: Int) -> Int {
  let year = case month <= 2 {
    True -> year - 1
    False -> year
  }
  let era = floor_divide(year, 400)
  let year_of_era = year - era * 400
  let shifted_month = case month > 2 {
    True -> month - 3
    False -> month + 9
  }
  let day_of_year = { 153 * shifted_month + 2 } / 5 + day - 1
  let day_of_era =
    year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year
  era * 146_097 + day_of_era - 719_468
}
