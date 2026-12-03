import GleamVerify.Case.Basic

/-!
# Decision trees

Mirrors `exhaustiveness::Decision`. A variable is an access path into one of
the subjects rather than a fresh id from a counter: the field `i` of a
variable `v` is always `v.child i`, so two runtime checks on the same value
name its fields the same way, which is what the Rust achieves by reusing the
variables of an overlapping check (`BranchSplitter::add_checked_branch`).
-/

namespace Gleam.Case

/-- The field `i` of a tuple or variant; `0` and `1` are the head and tail of
a non-empty list. -/
def Value.child : Value → Nat → Option Value
  | .tuple vs, i => vs[i]?
  | .variant _ fs, i => fs[i]?
  | .cons h _, 0 => some h
  | .cons _ t, 1 => some t
  | _, _ => none

/-- Mirrors `exhaustiveness::Variable`: a value reachable from a subject,
together with its type. -/
structure Var where
  subject : Nat
  path : List Nat
  ty : Ty
  deriving Repr, Inhabited

def Var.child (v : Var) (i : Nat) (t : Ty) : Var :=
  { subject := v.subject, path := v.path ++ [i], ty := t }

def getPath : Value → List Nat → Option Value
  | v, [] => some v
  | v, i :: is => match v.child i with
    | some w => getPath w is
    | none => none

def Var.get (subjects : List Value) (v : Var) : Option Value :=
  match subjects[v.subject]? with
  | some s => getPath s v.path
  | none => none

/-- Mirrors `exhaustiveness::RuntimeCheck`. The fields a check discovers are
`Var.child` of the variable it is made on. -/
inductive RCheck where
  | int (n : Int)
  | float (bits : UInt64)
  | string (s : String)
  | tuple (arity : Nat)
  | variant (index : Nat)
  | emptyList
  | nonEmptyList
  deriving Repr, DecidableEq, Inhabited

def RCheck.test : RCheck → Value → Bool
  | .int n, .int m => decide (n = m)
  | .float f, .float g => decide (f = g)
  | .string s, .string t => decide (s = t)
  | .tuple k, .tuple vs => decide (vs.length = k)
  | .variant i, .variant j _ => decide (i = j)
  | .emptyList, .nil => true
  | .nonEmptyList, .cons _ _ => true
  | _, _ => false

/-- Mirrors `exhaustiveness::Decision`. `run` and `guard` carry the clause
index and the bindings of `exhaustiveness::Body`. A `switch` tests its
choices in order and takes `fallback` when none passes; for a type with
finitely many shapes the fallback is the last shape, which is never tested
because the type checker guarantees it holds (`FallbackCheck`). -/
inductive Decision where
  | run (clause : Nat) (bindings : List (Name × Var))
  | guard (guard : Nat) (clause : Nat) (bindings : List (Name × Var)) (ifFalse : Decision)
  | switch (var : Var) (choices : List (RCheck × Decision)) (fallback : Decision)
  | fail
  deriving Repr, Inhabited

def resolve (subjects : List Value) : List (Name × Var) → Option Bindings
  | [] => some []
  | (x, v) :: rest =>
      match v.get subjects, resolve subjects rest with
      | some a, some b => some ((x, a) :: b)
      | _, _ => none

mutual
def Decision.eval (g : Guards) (subjects : List Value) : Decision → Option (Nat × Bindings)
  | .run c bs => (resolve subjects bs).map (c, ·)
  | .guard gi c bs f =>
      match resolve subjects bs with
      | some b => if g gi b then some (c, b) else Decision.eval g subjects f
      | none => none
  | .switch v cs fb =>
      match v.get subjects with
      | some val =>
          match Decision.evalChoices g subjects val cs with
          | some r => r
          | none => Decision.eval g subjects fb
      | none => none
  | .fail => none

/-- The result of the first choice whose check passes, or `none` when no
check passes and the switch takes its fallback. -/
def Decision.evalChoices (g : Guards) (subjects : List Value) (val : Value) :
    List (RCheck × Decision) → Option (Option (Nat × Bindings))
  | [] => none
  | (k, d) :: rest =>
      if k.test val then some (Decision.eval g subjects d)
      else Decision.evalChoices g subjects val rest
end

mutual
/-- The tree has no `Fail` node: the compiler reports no missing patterns
(`Diagnostics::missing` is only set where a `Fail` node is produced). -/
def Decision.noFail : Decision → Bool
  | .run _ _ => true
  | .guard _ _ _ f => Decision.noFail f
  | .switch _ cs fb => Decision.noFailChoices cs && Decision.noFail fb
  | .fail => false

def Decision.noFailChoices : List (RCheck × Decision) → Bool
  | [] => true
  | (_, d) :: rest => Decision.noFail d && Decision.noFailChoices rest
end

mutual
/-- The clauses the tree can run: the compiler marks every other clause as
unreachable (`Compiler::mark_as_reached`). -/
def Decision.reaches (i : Nat) : Decision → Bool
  | .run c _ => c == i
  | .guard _ c _ f => c == i || Decision.reaches i f
  | .switch _ cs fb => Decision.reachesChoices i cs || Decision.reaches i fb
  | .fail => false

def Decision.reachesChoices (i : Nat) : List (RCheck × Decision) → Bool
  | [] => false
  | (_, d) :: rest => Decision.reaches i d || Decision.reachesChoices i rest
end

end Gleam.Case
