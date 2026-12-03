import GleamVerify.Core.Eval

namespace Gleam.Core.Examples

open Gleam.Core

def intResult : Outcome Val → Option Int
  | .value (.int n) => some n
  | _ => none

def isPanic : Outcome Val → Bool
  | .panic => true
  | _ => false

def isTimeout : Outcome Val → Bool
  | .timeout => true
  | _ => false

def intList : List Int → Expr
  | [] => .listNil
  | n :: ns => .listCons (.lit (.int n)) (intList ns)

def sumBody : Expr :=
  .case_ (.var 0)
    [ ([.listNil], none, .lit (.int 0)),
      ([.listCons .var .var], none, .binop .addInt (.var 0) (.call (.global 0) [.var 1])) ]

def sumProg : Prog := ⟨[⟨1, sumBody⟩]⟩

example : intResult (eval sumProg 50 [] (.call (.global 0) [intList [1, 2, 3, 4]])) = some 10 := by
  decide

example : isTimeout (eval sumProg 3 [] (.call (.global 0) [intList [1, 2, 3, 4]])) = true := by
  decide

example : intResult (eval ⟨[]⟩ 5 [] (.binop .divInt (.lit (.int 7)) (.lit (.int 0)))) = some 0 := by
  decide

example : intResult (eval ⟨[]⟩ 5 [] (.binop .divInt (.lit (.int (-7))) (.lit (.int 2)))) = some (-3) := by
  decide

example : intResult (eval ⟨[]⟩ 5 [] (.binop .remInt (.lit (.int (-7))) (.lit (.int 2)))) = some (-1) := by
  decide

example : isPanic (eval ⟨[]⟩ 5 [] (.binop .or (.lit (.bool false)) (.panic_ none))) = true := by
  decide

example : intResult (eval ⟨[]⟩ 5 []
    (.case_ (.binop .and (.lit (.bool false)) (.panic_ none))
      [([.lit (.bool true)], none, .lit (.int 1)), ([.discard], none, .lit (.int 2))])) = some 2 := by
  decide

def adder : Expr := .lam 1 (.lam 1 (.binop .addInt (.var 0) (.var 1)))

example : intResult (eval ⟨[]⟩ 10 []
    (.let_ .var (.call adder [.lit (.int 40)]) (.call (.var 0) [.lit (.int 2)]))) = some 42 := by
  decide

example : isPanic (eval ⟨[]⟩ 10 []
    (.letAssert (.listCons .var .discard) .listNil (.var 0))) = true := by
  decide

def boolResult : Outcome Val → Option Bool
  | .value (.bool b) => some b
  | _ => none

def isEvenBody : Expr :=
  .case_ (.var 0)
    [ ([.lit (.int 0)], none, .lit (.bool true)),
      ([.discard], none, .call (.global 1) [.binop .subInt (.var 0) (.lit (.int 1))]) ]

def isOddBody : Expr :=
  .case_ (.var 0)
    [ ([.lit (.int 0)], none, .lit (.bool false)),
      ([.discard], none, .call (.global 0) [.binop .subInt (.var 0) (.lit (.int 1))]) ]

def evenOddProg : Prog := ⟨[⟨1, isEvenBody⟩, ⟨1, isOddBody⟩]⟩

example : boolResult (eval evenOddProg 40 [] (.call (.global 0) [.lit (.int 7)])) = some false := by
  decide

example : boolResult (eval ⟨[]⟩ 10 []
    (.binop .eq (.tuple [.lit (.int 1), intList [2, 3]]) (.tuple [.lit (.int 1), intList [2, 3]]))) =
    some true := by
  decide

example : intResult (eval ⟨[]⟩ 10 []
    (.case_ (.tuple [.lit (.int 3), .lit (.int 4)])
      [ ([.tuple [.var, .var]], some (.binop .gtInt (.var 0) (.var 1)), .var 0),
        ([.tuple [.discard, .var]], none, .var 0) ])) = some 4 := by
  decide

example : intResult (eval ⟨[]⟩ 10 []
    (.field (.construct 0 0 [.lit (.int 5), .lit (.int 6)]) 1)) = some 6 := by
  decide

def isStuck : Outcome Val → Bool
  | .stuck => true
  | _ => false

example : isStuck (eval ⟨[]⟩ 10 [] (.call (.lit (.int 1)) [])) = true := by decide

example : isStuck (eval ⟨[]⟩ 10 [] (.binop .addInt (.lit (.int 1)) (.lit (.string "a")))) = true := by
  decide

example : isStuck (eval ⟨[]⟩ 10 [] (.case_ (.lit (.int 2)) [([.lit (.int 1)], none, .lit (.int 0))])) = true := by
  decide

end Gleam.Core.Examples
