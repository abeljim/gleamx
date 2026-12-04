//// A persistent binary search tree: records, pattern matching, rebuilding.

import gleam/int
import gleam/io
import gleam/order

type Tree {
  Leaf
  Node(left: Tree, key: Int, value: Int, right: Tree)
}

fn insert(tree: Tree, key: Int, value: Int) -> Tree {
  case tree {
    Leaf -> Node(Leaf, key, value, Leaf)
    Node(left, k, v, right) ->
      case int.compare(key, k) {
        order.Lt -> Node(insert(left, key, value), k, v, right)
        order.Gt -> Node(left, k, v, insert(right, key, value))
        order.Eq -> Node(left, k, value, right)
      }
  }
}

fn sum(tree: Tree, acc: Int) -> Int {
  case tree {
    Leaf -> acc
    Node(left, _, value, right) -> sum(right, sum(left, acc + value))
  }
}

fn build(tree: Tree, i: Int, n: Int, seed: Int) -> Tree {
  case i > n {
    True -> tree
    False -> {
      let seed = { seed * 1_103_515_245 + 12_345 } % 2_147_483_648
      build(insert(tree, seed % 1_000_000, i), i + 1, n, seed)
    }
  }
}

pub fn main() {
  let tree = build(Leaf, 1, 500_000, 42)
  io.println(int.to_string(sum(tree, 0)))
}
