//// Borrowing: parameters read without a reference, getters returning
//// borrowed fields, fields read while their record is alive (lent), and a
//// value passed to an owned and a borrowed parameter of the same call.
import exec_io

pub type Owner {
  Owner(name: String, age: Int)
}

pub type Account {
  Account(id: Int, balance: Int, owner: Owner)
}

fn owner(account: Account) -> Owner {
  account.owner
}

fn name(account: Account) -> String {
  owner(account).name
}

fn age_or_zero(account: Account, flag: Bool) -> Int {
  case flag {
    True -> account.owner.age
    False -> 0
  }
}

fn len(list: List(a)) -> Int {
  case list {
    [] -> 0
    [_, ..rest] -> 1 + len(rest)
  }
}

fn last(list: List(a), default: a) -> a {
  case list {
    [] -> default
    [x] -> x
    [_, ..rest] -> last(rest, default)
  }
}

/// `list` is owned (its first cell is reset and reused), `other` borrowed.
fn bump(list: List(Int), other: List(Int)) -> List(Int) {
  case list {
    [x, ..rest] -> [x + len(other), ..rest]
    [] -> []
  }
}

fn build(n: Int, acc: List(Int)) -> List(Int) {
  case n {
    0 -> acc
    _ -> build(n - 1, [n, ..acc])
  }
}

/// A field read before a `case` and used in its continuation.
fn total(account: Account, flag: Bool) -> Int {
  let balance = account.balance
  let extra = case flag {
    True -> account.owner.age
    False -> 1
  }
  balance + extra
}

/// A field used after its record is moved into another.
fn wrap(account: Account) -> #(Account, Int) {
  let balance = account.balance
  let wrapped = #(account, 0)
  #(wrapped.0, balance * 2)
}

pub fn main() {
  let alice = Account(1, 100, Owner("alice", 41))
  let bob = Account(2, 250, Owner("bob", 67))

  exec_io.println(owner(alice).name)
  exec_io.println(name(bob))
  exec_io.println(exec_io.int(age_or_zero(bob, True) + age_or_zero(bob, False)))
  // Through a function value: the owned wrapper.
  let get = owner
  let o = get(alice)
  exec_io.println(o.name <> " " <> exec_io.int(o.age))
  // The result outlives the record it was read from.
  let kept = owner(Account(3, 0, Owner("carol", 30)))
  exec_io.println(kept.name)

  let xs = build(5, [])
  exec_io.println(exec_io.int(last(xs, 0)) <> " " <> exec_io.int(last([], 7)))
  exec_io.println(last([Owner("a", 1), Owner("b", 2)], Owner("none", 0)).name)

  // The same list as the owned and the borrowed argument.
  let ys = build(3, [])
  exec_io.println(exec_io.ints(bump(ys, ys)))
  exec_io.println(exec_io.ints(ys))
  let zs = build(3, [])
  exec_io.println(exec_io.ints(bump(zs, zs)))

  exec_io.println(exec_io.int(total(alice, True) + total(bob, False)))
  let #(account, doubled) = wrap(bob)
  exec_io.println(exec_io.int(account.id) <> " " <> exec_io.int(doubled))
}
