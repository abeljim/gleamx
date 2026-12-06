//// Parallelism: 64 processes building and folding dicts at once (allocating
//// from the memory the threads share), then sending their results back.
//// Compare `GLEAM_RT_SCHEDULERS=1` with the default, a scheduler per core.

import gleam/dict
import gleam/int
import gleam/io
import gleam/native/process.{type Subject}

const workers = 64

pub fn main() {
  let parent = process.new_subject()
  int.range(from: 0, to: workers, with: Nil, run: fn(_, worker) {
    process.spawn(fn() { process.send(parent, dicts(worker)) })
    Nil
  })
  io.println(int.to_string(sum(parent, workers, 0)))
}

fn sum(inbox: Subject(Int), n: Int, total: Int) -> Int {
  case n {
    0 -> total
    _ -> sum(inbox, n - 1, total + process.receive_forever(inbox))
  }
}

fn dicts(worker: Int) -> Int {
  int.range(from: 0, to: 20, with: 0, run: fn(total, round) {
    let d =
      int.range(from: 0, to: 20_000, with: dict.new(), run: fn(d, i) {
        dict.insert(d, i * worker + round, int.to_string(i))
      })
    dict.fold(d, total, fn(total, key, _) { total + key % 7 })
  })
}
