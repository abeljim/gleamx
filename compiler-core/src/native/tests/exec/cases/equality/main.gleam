import exec_io.{bool, println}
import other.{type Remote, Far, Near}

pub type Colour {
  Red
  Green
  Blue
}

pub type Mixed {
  Nothing
  One(Int)
  Two(String, Mixed)
}

pub type Box(a) {
  Box(a)
}

fn check(label: String, equal: Bool, not_equal: Bool) -> Nil {
  // `!=` must always be the negation of `==`.
  let consistent = case equal == !not_equal {
    True -> ""
    False -> " INCONSISTENT"
  }
  println(label <> ": " <> bool(equal) <> consistent)
}

fn same(a: a, b: a) -> Bool {
  a == b
}

pub fn main() -> Nil {
  check("int", 1 == 1, 1 != 1)
  check("int differs", 1 == 2, 1 != 2)
  check("negative int", -5 == -5, -5 != -5)
  check("float", 1.5 == 1.5, 1.5 != 1.5)
  check("float differs", 1.5 == 2.5, 1.5 != 2.5)
  check("float computed", 0.1 +. 0.2 == 0.3, 0.1 +. 0.2 != 0.3)
  check("string", "abc" == "abc", "abc" != "abc")
  check("string prefix", "abc" == "ab", "abc" != "ab")
  check("empty string", "" == "", "" != "")
  check("bool", True == True, True != True)
  check("bool differs", True == False, True != False)
  check("nil", Nil == Nil, Nil != Nil)
  check("enum", Red == Red, Red != Red)
  check("enum differs", Red == Blue, Red != Blue)
  check("tuple", #(1, "a", 2.0) == #(1, "a", 2.0), #(1, "a", 2.0) != #(1, "a", 2.0))
  check("tuple differs", #(1, "a") == #(1, "b"), #(1, "a") != #(1, "b"))
  check("empty tuple", #() == #(), #() != #())
  check("list", [1, 2, 3] == [1, 2, 3], [1, 2, 3] != [1, 2, 3])
  check("list prefix", [1, 2] == [1, 2, 3], [1, 2] != [1, 2, 3])
  check("empty list", [] == [1], [] != [1])
  check("nested list", [[1], [], [2, 3]] == [[1], [], [2, 3]], False)
  check("mixed nothing", Nothing == Nothing, Nothing != Nothing)
  check("mixed one", One(1) == One(1), One(1) != One(1))
  check("mixed nothing vs one", Nothing == One(1), Nothing != One(1))
  check(
    "mixed deep",
    Two("a", Two("b", One(3))) == Two("a", Two("b", One(3))),
    Two("a", Two("b", One(3))) != Two("a", Two("b", One(3))),
  )
  check(
    "mixed deep differs",
    Two("a", Two("b", One(3))) == Two("a", Two("b", Nothing)),
    Two("a", Two("b", One(3))) != Two("a", Two("b", Nothing)),
  )
  check("result", Ok(1) == Ok(1), Ok(1) != Ok(1))
  check("result differs", Ok(1) == Error(1), Ok(1) != Error(1))
  check("box of float", Box(1.0) == Box(1.0), Box(1.0) != Box(1.0))
  check("box of list", Box([Red]) == Box([Red, Green]), Box([Red]) != Box([Red, Green]))
  check("generic int", same(1, 1), !same(1, 1))
  check("generic string", same("a", "a" <> ""), !same("a", "a"))
  check("generic list", same([Box(1)], [Box(1)]), !same([Box(1)], [Box(1)]))
  check("generic mixed", same(Nothing, One(0)), !same(Nothing, One(0)))
  check("remote", Near == Near, Near != Near)
  check("remote fields", Far(1, "x") == Far(1, "x"), Far(1, "x") != Far(1, "x"))
  check("remote differs", Far(1, "x") == Near, Far(1, "x") != Near)
  let remote: Remote = other.make(2)
  check("remote made", remote == Far(2, "made"), remote != Far(2, "made"))
  check("opaque", other.secret(1) == other.secret(1), other.secret(1) != other.secret(1))
  check("opaque differs", other.secret(1) == other.secret(2), other.secret(1) != other.secret(2))
  // Long lists: equality must not recurse on the C stack.
  let long_a = build(200_000, [])
  let long_b = build(200_000, [])
  check("long lists", long_a == long_b, long_a != long_b)
  check("long lists differ", long_a == [0, ..long_b], long_a != [0, ..long_b])
}

fn build(n: Int, acc: List(Int)) -> List(Int) {
  case n {
    0 -> acc
    _ -> build(n - 1, [n, ..acc])
  }
}
