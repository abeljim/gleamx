import GleamVerify.Case.Decision

/-!
# The case compiler

Mirrors `exhaustiveness::Compiler::compile`, an implementation of Jules
Jacobs' "How to compile pattern matching". The pivot heuristic
(`find_pivot_check`) is a parameter: the correctness theorems hold for any
choice of pivot among the first branch's checks, and `rustPick` is the
heuristic the Rust uses.

Recursion is bounded by fuel. Running out of fuel produces `fail`, which is
conservative: it can only add a missing-patterns report, never hide one.
`Termination.lean` shows `compileCase` always gives enough fuel.
-/

namespace Gleam.Case

mutual
def Ty.beq : Ty → Ty → Bool
  | .int, .int | .float, .float | .string, .string | .opaque, .opaque => true
  | .tuple as, .tuple bs => Ty.beqList as bs
  | .list a, .list b => Ty.beq a b
  | .named m, .named n => m == n
  | .inferred m i, .inferred n j => m == n && i == j
  | _, _ => false

def Ty.beqList : List Ty → List Ty → Bool
  | [], [] => true
  | a :: as, b :: bs => Ty.beq a b && Ty.beqList as bs
  | _, _ => false
end

mutual
theorem Ty.beq_iff : ∀ a b : Ty, Ty.beq a b = true ↔ a = b
  | .int, b | .float, b | .string, b | .opaque, b => by cases b <;> simp [Ty.beq]
  | .tuple as, b => by
      cases b <;> simp [Ty.beq]
      exact Ty.beqList_iff as _
  | .list a, b => by
      cases b <;> simp [Ty.beq]
      exact Ty.beq_iff a _
  | .named m, b => by cases b <;> simp [Ty.beq]
  | .inferred m i, b => by cases b <;> simp [Ty.beq]

theorem Ty.beqList_iff : ∀ as bs : List Ty, Ty.beqList as bs = true ↔ as = bs
  | [], bs => by cases bs <;> simp [Ty.beqList]
  | a :: as, bs => by
      cases bs with
      | nil => simp [Ty.beqList]
      | cons b bs => simp [Ty.beqList, Ty.beq_iff a b, Ty.beqList_iff as bs]
end

instance : DecidableEq Ty := fun a b =>
  decidable_of_iff (Ty.beq a b = true) (Ty.beq_iff a b)

instance : DecidableEq Var := fun a b =>
  decidable_of_iff (a.subject = b.subject ∧ a.path = b.path ∧ a.ty = b.ty) (by
    cases a; cases b; simp)

/-- Mirrors `exhaustiveness::PatternCheck`: `var is pat`. -/
structure Check where
  var : Var
  pat : Pattern
  deriving Repr, Inhabited

/-- Mirrors `exhaustiveness::Branch`. `bindings` is the part of
`exhaustiveness::Body` collected so far. -/
structure Branch where
  clause : Nat
  checks : List Check
  guard : Option Nat
  bindings : List (Name × Var)
  deriving Repr, Inhabited

/-! ## Moving unconditional patterns -/

/-- One step of `Branch::move_unconditional_patterns`: a variable pattern
becomes a binding, a discard disappears, an `as` pattern binds and continues
with its inner pattern, and anything else stays a check. -/
def stripCheck (v : Var) : Pattern → List (Name × Var) × Option Pattern
  | .var x => ([(x, v)], none)
  | .discard => ([], none)
  | .assign x p =>
      match stripCheck v p with
      | (bs, r) => ((x, v) :: bs, r)
  | p => ([], some p)

def moveChecks : List Check → List (Name × Var) × List Check
  | [] => ([], [])
  | c :: cs =>
      match stripCheck c.var c.pat, moveChecks cs with
      | (bs, some p), (bs', cs') => (bs ++ bs', ⟨c.var, p⟩ :: cs')
      | (bs, none), (bs', cs') => (bs ++ bs', cs')

def moveUnconditional (b : Branch) : Branch :=
  { b with
    bindings := b.bindings ++ (moveChecks b.checks).1
    checks := (moveChecks b.checks).2 }

/-! ## Splitting branches on a pivot variable -/

/-- Mirrors `Pattern::to_runtime_check_kind`. -/
def Pattern.rcheck : Pattern → Option RCheck
  | .int n => some (.int n)
  | .float f => some (.float f)
  | .string s => some (.string s)
  | .tuple ps => some (.tuple ps.length)
  | .variant i _ => some (.variant i)
  | .emptyList => some .emptyList
  | .cons _ _ => some .nonEmptyList
  | _ => none

def Pattern.subPatterns : Pattern → List Pattern
  | .tuple ps => ps
  | .variant _ ps => ps
  | .cons p q => [p, q]
  | _ => []

/-- The types of the fields a passing check discovers. -/
def fieldTypes (E : Env) : Ty → RCheck → List Ty
  | .tuple ts, .tuple _ => ts
  | .named n, .variant i => (E.constructors n)[i]?.getD []
  | .inferred n _, .variant i => (E.constructors n)[i]?.getD []
  | .list t, .nonEmptyList => [t, .list t]
  | _, _ => []

def mkChecks (v : Var) : Nat → List Ty → List Pattern → List Check
  | i, t :: ts, p :: ps => ⟨v.child i t, p⟩ :: mkChecks v (i + 1) ts ps
  | _, _, _ => []

/-- Mirrors `Compiler::new_checks`: the checks on the fields of `v` that
replace `v is p` once `v` is known to pass `k`. -/
def subChecks (E : Env) (v : Var) (k : RCheck) (p : Pattern) : List Check :=
  mkChecks v 0 (fieldTypes E v.ty k) p.subPatterns

/-- Mirrors `Branch::pop_check_on_var`. -/
def popCheck (v : Var) : List Check → Option (Pattern × List Check)
  | [] => none
  | c :: cs =>
      if c.var = v then some (c.pat, cs)
      else match popCheck v cs with
        | some (p, rest) => some (p, c :: rest)
        | none => none

/-- A choice of a `switch`. `ignored` mirrors
`VariantMatch::NeverExplicitlyMatchedOn`. -/
structure Choice where
  check : RCheck
  ignored : Bool
  branches : List Branch
  deriving Repr, Inhabited

/-- Mirrors `BranchSplitter`. -/
structure Splitter where
  choices : List Choice
  fallback : List Branch
  deriving Repr, Inhabited

/-- Mirrors `BranchSplitter::add_fallback_branch`. -/
def Splitter.addFallback (st : Splitter) (b : Branch) : Splitter :=
  { choices := st.choices.map fun c => { c with branches := c.branches ++ [b] }
    fallback := st.fallback ++ [b] }

/-- Mirrors `BranchSplitter::add_checked_branch` for every kind of check but
string prefixes and bit arrays, whose overlap is always exact equality. -/
def Splitter.addChecked (st : Splitter) (k : RCheck) (b : Branch) : Splitter :=
  if st.choices.any (·.check = k) then
    { st with choices := st.choices.map fun c =>
        if c.check = k then { c with ignored := false, branches := c.branches ++ [b] } else c }
  else
    { st with choices := st.choices ++ [⟨k, false, st.fallback ++ [b]⟩] }

/-- Where a branch goes when splitting on `v`: `none` when it makes no
conditional check on `v`, otherwise the check `k` it needs and the branch
that replaces it once `v` is known to pass `k`. -/
def classify (E : Env) (v : Var) (b : Branch) : Option (RCheck × Branch) :=
  match popCheck v b.checks with
  | some (p, rest) =>
      match p.rcheck with
      | some k => some (k, { b with checks := rest ++ subChecks E v k p })
      | none => none
  | none => none

/-- Mirrors `Pattern::is_matching_on_unreachable_variant`: a check for a
variant other than the one the type checker inferred. -/
def unreachable (v : Var) (k : RCheck) : Bool :=
  match v.ty, k with
  | .inferred _ i, .variant j => j != i
  | _, _ => false

/-- Mirrors `Compiler::split_branches` for one branch. A branch that checks
for a variant the value cannot be is dropped. -/
def Splitter.add (E : Env) (v : Var) (st : Splitter) (b : Branch) : Splitter :=
  match classify E v b with
  | some (k, b') => if unreachable v k then st else st.addChecked k b'
  | none => st.addFallback b

/-- Mirrors `Variable::branch_mode` and `BranchSplitter::from_checks`: the
choices known in advance for a type with finitely many shapes, or `none` for
an infinite type. Only variants can be ignored. -/
def initialChoices (E : Env) : Ty → Option (List Choice)
  | .tuple ts => some [⟨.tuple ts.length, false, []⟩]
  | .list _ => some [⟨.emptyList, false, []⟩, ⟨.nonEmptyList, false, []⟩]
  | .named n => some ((List.range (E.constructors n).length).map fun i => ⟨.variant i, true, []⟩)
  | .inferred _ i => some [⟨.variant i, true, []⟩]
  | _ => none

def split (E : Env) (v : Var) (init : List Choice) (bs : List Branch) : Splitter :=
  bs.foldl (Splitter.add E v) ⟨init, []⟩

/-! ## Compiling -/

abbrev Pick := Branch → List Branch → Nat

def pivot (pick : Pick) (first : Branch) (bs : List Branch) : Option Check :=
  match first.checks[pick first bs]? with
  | some c => some c
  | none => first.checks.head?

/-- Mirrors `split_and_compile_with_pivot_var`, `splitter_to_switch` and
`splitter_to_exhaustive_switch`, with `rec` compiling the branches of each
choice. -/
def switchOn (E : Env) (rec : List Branch → Decision) (v : Var) (bs : List Branch) : Decision :=
  match initialChoices E v.ty with
  | none =>
      let st := split E v [] bs
      .switch v (st.choices.map fun ch => (ch.check, rec ch.branches)) (rec st.fallback)
  | some init =>
      let st := split E v init bs
      if st.choices.any (·.ignored) then
        .switch v ((st.choices.filter (!·.ignored)).map fun ch => (ch.check, rec ch.branches))
          (rec st.fallback)
      else
        match st.choices.getLast? with
        | none => .fail
        | some last =>
            .switch v (st.choices.dropLast.map fun ch => (ch.check, rec ch.branches))
              (rec last.branches)

/-- Mirrors `Compiler::compile`. -/
def compile (E : Env) (pick : Pick) : Nat → List Branch → Decision
  | 0, _ => .fail
  | fuel + 1, bs0 =>
    match bs0.map moveUnconditional with
    | [] => .fail
    | first :: rest =>
      match pivot pick first (first :: rest) with
      | none =>
          match first.guard with
          | none => .run first.clause first.bindings
          | some g => .guard g first.clause first.bindings (compile E pick fuel rest)
      | some c => switchOn E (compile E pick fuel) c.var (first :: rest)

/-! ## Entry point -/

mutual
def Pattern.size : Pattern → Nat
  | .assign _ p => Pattern.size p + 1
  | .tuple ps => Pattern.sizes ps + 1
  | .variant _ ps => Pattern.sizes ps + 1
  | .cons p q => Pattern.size p + Pattern.size q + 1
  | _ => 1

def Pattern.sizes : List Pattern → Nat
  | [] => 0
  | p :: ps => Pattern.size p + Pattern.sizes ps
end

def Branch.size (b : Branch) : Nat := (b.checks.map fun c => c.pat.size).sum + 1

def measure (bs : List Branch) : Nat := (bs.map Branch.size).sum

def subjectChecks : Nat → List Ty → List Pattern → List Check
  | i, t :: ts, p :: ps => ⟨⟨i, [], t⟩, p⟩ :: subjectChecks (i + 1) ts ps
  | _, _, _ => []

def Clause.toBranch (tys : List Ty) (c : Clause) : Branch :=
  { clause := c.clause, checks := subjectChecks 0 tys c.patterns, guard := c.guard, bindings := [] }

/-- Compiles a `case` on subjects of types `tys`, mirroring
`compile_case`. -/
def compileCase (E : Env) (pick : Pick) (tys : List Ty) (clauses : List Clause) : Decision :=
  let bs := clauses.map (Clause.toBranch tys)
  compile E pick (measure bs + 1) bs

/-! ## The Rust pivot heuristic -/

def branchingFactor (E : Env) : Ty → Nat
  | .tuple ts => ts.length
  | .list _ => 2
  | .named n => (E.constructors n).length
  | .inferred n _ => (E.constructors n).length
  | _ => 0xFFFFFFFFFFFFFFFF

def references (bs : List Branch) (v : Var) : Nat :=
  (bs.map fun b => (b.checks.filter fun c => c.var.subject = v.subject ∧ c.var.path = v.path).length).sum

/-- Mirrors `find_pivot_check`: the first check of the first branch with the
smallest branching factor, ties broken by the most references across all
branches. -/
def rustPick (E : Env) : Pick := fun first bs =>
  let key := fun (c : Check) => (branchingFactor E c.var.ty, references bs c.var)
  let better := fun (a b : Nat × Nat) => a.1 < b.1 ∨ (a.1 = b.1 ∧ a.2 > b.2)
  let rec go : List Check → Nat → Option (Nat × (Nat × Nat)) → Nat
    | [], _, best => (best.map (·.1)).getD 0
    | c :: cs, i, none => go cs (i + 1) (some (i, key c))
    | c :: cs, i, some (j, kb) =>
        if better (key c) kb then go cs (i + 1) (some (i, key c)) else go cs (i + 1) (some (j, kb))
  go first.checks 0 none

end Gleam.Case
