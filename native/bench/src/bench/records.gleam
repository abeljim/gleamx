//// Reading records through accessor functions and nested fields: a fold
//// over a list of accounts, each with an owner.
import gleam/int
import gleam/io

pub type Owner {
  Owner(name: String, age: Int)
}

pub type Account {
  Account(id: Int, balance: Int, owner: Owner)
}

fn balance(account: Account) -> Int {
  account.balance
}

fn owner(account: Account) -> Owner {
  account.owner
}

fn age(owner: Owner) -> Int {
  owner.age
}

fn total(accounts: List(Account), acc: Int) -> Int {
  case accounts {
    [] -> acc
    [account, ..rest] -> {
      let owner = owner(account)
      let bonus = case age(owner) > 60 {
        True -> owner.age
        False -> 0
      }
      total(rest, acc + balance(account) + bonus)
    }
  }
}

fn round(accounts: List(Account), times: Int, acc: Int) -> Int {
  case times {
    0 -> acc
    _ -> round(accounts, times - 1, { acc + total(accounts, 0) } % 1_000_000)
  }
}

pub fn main() {
  let accounts = accounts(100_000, [])
  io.println(int.to_string(round(accounts, 300, 0)))
}

fn accounts(i: Int, acc: List(Account)) -> List(Account) {
  case i {
    0 -> acc
    _ -> accounts(i - 1, [Account(i, i * 3, Owner("someone", i % 90)), ..acc])
  }
}
