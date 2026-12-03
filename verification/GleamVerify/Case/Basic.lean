/-!
# Values, types and patterns

The subset of Gleam's runtime values, types and patterns that the case
compiler in `compiler-core/src/exhaustiveness.rs` reasons about.

Bit array and string prefix patterns are not modelled yet, and custom types
are monomorphic: a generic type is modelled by one `Ty.named` per
instantiation, which is what `ConstructorSpecialiser` produces in the Rust.
-/

namespace Gleam.Case

abbrev Name := String

/-- The type of a value being matched on. `opaque` covers type variables and
function types, which the compiler treats as infinite types that can only be
matched by a variable or a discard. `inferred n i` is the custom type `n`
when the type checker has inferred the value is its variant `i`
(`Type::Named::inferred_variant`). -/
inductive Ty where
  | int
  | float
  | string
  | opaque
  | tuple (elems : List Ty)
  | list (elem : Ty)
  | named (id : Nat)
  | inferred (id : Nat) (index : Nat)
  deriving Repr, Inhabited

/-- The custom types in scope: for each named type, its constructors in
declaration order, each given by the types of its fields. An external type
has no constructors. -/
structure Env where
  constructors : Nat → List (List Ty)

inductive Value where
  | int (n : Int)
  | float (bits : UInt64)
  | string (s : String)
  | tuple (elems : List Value)
  | variant (index : Nat) (fields : List Value)
  | nil
  | cons (head tail : Value)
  | opaque (id : Nat)
  deriving Repr, Inhabited

mutual
inductive HasType (E : Env) : Value → Ty → Prop where
  | int (n : Int) : HasType E (.int n) .int
  | float (f : UInt64) : HasType E (.float f) .float
  | string (s : String) : HasType E (.string s) .string
  | opaque (k : Nat) : HasType E (.opaque k) .opaque
  | tuple {vs : List Value} {ts : List Ty} :
      HasTypes E vs ts → HasType E (.tuple vs) (.tuple ts)
  | nil {t : Ty} : HasType E .nil (.list t)
  | cons {h tl : Value} {t : Ty} :
      HasType E h t → HasType E tl (.list t) → HasType E (.cons h tl) (.list t)
  | variant {n i : Nat} {fs : List Ty} {vs : List Value} :
      (E.constructors n)[i]? = some fs → HasTypes E vs fs →
      HasType E (.variant i vs) (.named n)
  | inferred {n i : Nat} {fs : List Ty} {vs : List Value} :
      (E.constructors n)[i]? = some fs → HasTypes E vs fs →
      HasType E (.variant i vs) (.inferred n i)

inductive HasTypes (E : Env) : List Value → List Ty → Prop where
  | nil : HasTypes E [] []
  | cons {v : Value} {vs : List Value} {t : Ty} {ts : List Ty} :
      HasType E v t → HasTypes E vs ts → HasTypes E (v :: vs) (t :: ts)
end

/-- Mirrors `exhaustiveness::Pattern`, without bit arrays and string
prefixes. -/
inductive Pattern where
  | discard
  | var (name : Name)
  | assign (name : Name) (pattern : Pattern)
  | int (n : Int)
  | float (bits : UInt64)
  | string (s : String)
  | tuple (elems : List Pattern)
  | variant (index : Nat) (fields : List Pattern)
  | emptyList
  | cons (head tail : Pattern)
  deriving Repr, Inhabited

mutual
/-- A pattern fits a type, as the type checker ensures before the case
compiler runs. -/
inductive PatTy (E : Env) : Pattern → Ty → Prop where
  | discard (t : Ty) : PatTy E .discard t
  | var (x : Name) (t : Ty) : PatTy E (.var x) t
  | assign {x : Name} {p : Pattern} {t : Ty} : PatTy E p t → PatTy E (.assign x p) t
  | int (n : Int) : PatTy E (.int n) .int
  | float (f : UInt64) : PatTy E (.float f) .float
  | string (s : String) : PatTy E (.string s) .string
  | tuple {ps : List Pattern} {ts : List Ty} :
      PatTys E ps ts → PatTy E (.tuple ps) (.tuple ts)
  | variant {n i : Nat} {fs : List Ty} {ps : List Pattern} :
      (E.constructors n)[i]? = some fs → PatTys E ps fs →
      PatTy E (.variant i ps) (.named n)
  | variantInferred {n i j : Nat} {fs : List Ty} {ps : List Pattern} :
      (E.constructors n)[j]? = some fs → PatTys E ps fs →
      PatTy E (.variant j ps) (.inferred n i)
  | emptyList (t : Ty) : PatTy E .emptyList (.list t)
  | cons {p q : Pattern} {t : Ty} :
      PatTy E p t → PatTy E q (.list t) → PatTy E (.cons p q) (.list t)

inductive PatTys (E : Env) : List Pattern → List Ty → Prop where
  | nil : PatTys E [] []
  | cons {p : Pattern} {ps : List Pattern} {t : Ty} {ts : List Ty} :
      PatTy E p t → PatTys E ps ts → PatTys E (p :: ps) (t :: ts)
end

abbrev Bindings := List (Name × Value)

mutual
/-- Gleam's matching semantics for one pattern: the variables it binds, or
`none` when the value does not match. -/
def matchPat : Pattern → Value → Option Bindings
  | .discard, _ => some []
  | .var x, v => some [(x, v)]
  | .assign x p, v => (matchPat p v).map ((x, v) :: ·)
  | .int n, .int m => if n = m then some [] else none
  | .float f, .float g => if f = g then some [] else none
  | .string s, .string t => if s = t then some [] else none
  | .tuple ps, .tuple vs => matchPats ps vs
  | .variant i ps, .variant j vs => if i = j then matchPats ps vs else none
  | .emptyList, .nil => some []
  | .cons p q, .cons h t =>
      match matchPat p h, matchPat q t with
      | some a, some b => some (a ++ b)
      | _, _ => none
  | _, _ => none

def matchPats : List Pattern → List Value → Option Bindings
  | [], [] => some []
  | p :: ps, v :: vs =>
      match matchPat p v, matchPats ps vs with
      | some a, some b => some (a ++ b)
      | _, _ => none
  | _, _ => none
end

/-- One alternative of one clause of a `case` expression, after alternatives
(`p | q ->`) have been expanded, as `CaseToCompile` does. `guard` is the
clause's guard, identified by the clause index. -/
structure Clause where
  clause : Nat
  patterns : List Pattern
  guard : Option Nat
  deriving Repr

/-- Guard expressions are opaque: they are evaluated by name lookup in the
bindings of the clause, so their result does not depend on binding order. -/
abbrev Guards := Nat → Bindings → Bool

def Guards.PermInvariant (g : Guards) : Prop :=
  ∀ i a b, List.Perm a b → g i a = g i b

def guardPasses (g : Guards) : Option Nat → Bindings → Bool
  | none, _ => true
  | some i, b => g i b

/-- First-match semantics of a `case` expression: the first alternative whose
patterns match the subjects and whose guard holds. -/
def firstMatch (g : Guards) (subjects : List Value) : List Clause → Option (Nat × Bindings)
  | [] => none
  | c :: cs =>
      match matchPats c.patterns subjects with
      | some b => if guardPasses g c.guard b then some (c.clause, b) else firstMatch g subjects cs
      | none => firstMatch g subjects cs

/-- Results are equal up to the order of the bindings. -/
def ResEq : Option (Nat × Bindings) → Option (Nat × Bindings) → Prop
  | none, none => True
  | some (i, a), some (j, b) => i = j ∧ List.Perm a b
  | _, _ => False

end Gleam.Case
