import GleamVerify.Case.Termination

/-!
# Checking the Rust compiler's trees

The Rust compiler's decision trees name variables by id. `validate` (in
`Validate.lean`) turns each id into the access path it stands for, and
erases variable types, which evaluation never looks at. If the result is
equal to the erased tree the verified model builds, the theorems about the
model hold for the Rust compiler's tree on that `case`: `rust_tree_correct`.
-/

namespace Gleam.Case

mutual
def Decision.beq : Decision → Decision → Bool
  | .run c bs, .run c' bs' => decide (c = c' ∧ bs = bs')
  | .guard g c bs f, .guard g' c' bs' f' => decide (g = g' ∧ c = c' ∧ bs = bs') && Decision.beq f f'
  | .switch v cs fb, .switch v' cs' fb' =>
      decide (v = v') && Decision.beqChoices cs cs' && Decision.beq fb fb'
  | .fail, .fail => true
  | _, _ => false

def Decision.beqChoices : List (RCheck × Decision) → List (RCheck × Decision) → Bool
  | [], [] => true
  | (k, d) :: rest, (k', d') :: rest' => decide (k = k') && Decision.beq d d' && Decision.beqChoices rest rest'
  | _, _ => false
end

mutual
theorem Decision.beq_iff : ∀ d d' : Decision, Decision.beq d d' = true ↔ d = d'
  | .run c bs, d' => by cases d' <;> simp [Decision.beq]
  | .guard g c bs f, d' => by
      cases d' <;> simp [Decision.beq, Decision.beq_iff f, and_assoc]
  | .switch v cs fb, d' => by
      cases d' <;> simp [Decision.beq, Decision.beqChoices_iff cs, Decision.beq_iff fb, and_assoc]
  | .fail, d' => by cases d' <;> simp [Decision.beq]

theorem Decision.beqChoices_iff : ∀ cs cs' : List (RCheck × Decision),
    Decision.beqChoices cs cs' = true ↔ cs = cs'
  | [], cs' => by cases cs' <;> simp [Decision.beqChoices]
  | (k, d) :: rest, cs' => by
      cases cs' with
      | nil => simp [Decision.beqChoices]
      | cons kd rest' =>
          obtain ⟨k', d'⟩ := kd
          simp [Decision.beqChoices, Decision.beq_iff d d', Decision.beqChoices_iff rest rest', and_assoc]
end

instance : DecidableEq Decision := fun a b =>
  decidable_of_iff (Decision.beq a b = true) (Decision.beq_iff a b)

def Var.erase (v : Var) : Var := { v with ty := .opaque }

mutual
def Decision.erase : Decision → Decision
  | .run c bs => .run c (bs.map fun (x, v) => (x, v.erase))
  | .guard g c bs f => .guard g c (bs.map fun (x, v) => (x, v.erase)) (Decision.erase f)
  | .switch v cs fb => .switch v.erase (Decision.eraseChoices cs) (Decision.erase fb)
  | .fail => .fail

def Decision.eraseChoices : List (RCheck × Decision) → List (RCheck × Decision)
  | [] => []
  | (k, d) :: rest => (k, Decision.erase d) :: Decision.eraseChoices rest
end

theorem Var.get_erase (s : List Value) (v : Var) : v.erase.get s = v.get s := rfl

theorem resolve_erase (s : List Value) :
    ∀ bs : List (Name × Var), resolve s (bs.map fun (x, v) => (x, v.erase)) = resolve s bs
  | [] => rfl
  | (x, v) :: bs => by simp only [List.map_cons, resolve, Var.get_erase, resolve_erase s bs]

mutual
theorem Decision.eval_erase (g : Guards) (s : List Value) :
    ∀ d : Decision, d.erase.eval g s = d.eval g s
  | .run c bs => by simp only [Decision.erase, Decision.eval, resolve_erase]
  | .guard gi c bs f => by
      simp only [Decision.erase, Decision.eval, resolve_erase, Decision.eval_erase g s f]
  | .switch v cs fb => by
      simp only [Decision.erase, Decision.eval, Var.get_erase]
      cases v.get s with
      | none => rfl
      | some val => simp only [Decision.evalChoices_erase g s val cs, Decision.eval_erase g s fb]
  | .fail => rfl

theorem Decision.evalChoices_erase (g : Guards) (s : List Value) (val : Value) :
    ∀ cs : List (RCheck × Decision),
      Decision.evalChoices g s val (Decision.eraseChoices cs) = Decision.evalChoices g s val cs
  | [] => rfl
  | (k, d) :: rest => by
      simp only [Decision.eraseChoices, Decision.evalChoices, Decision.eval_erase g s d,
        Decision.evalChoices_erase g s val rest]
end

mutual
theorem Decision.noFail_erase : ∀ d : Decision, d.erase.noFail = d.noFail
  | .run _ _ => rfl
  | .guard _ _ _ f => by simp only [Decision.erase, Decision.noFail, Decision.noFail_erase f]
  | .switch _ cs fb => by
      simp only [Decision.erase, Decision.noFail, Decision.noFailChoices_erase cs,
        Decision.noFail_erase fb]
  | .fail => rfl

theorem Decision.noFailChoices_erase : ∀ cs : List (RCheck × Decision),
    Decision.noFailChoices (Decision.eraseChoices cs) = Decision.noFailChoices cs
  | [] => rfl
  | (_, d) :: rest => by
      simp only [Decision.eraseChoices, Decision.noFailChoices, Decision.noFail_erase d,
        Decision.noFailChoices_erase rest]
end

mutual
theorem Decision.reaches_erase (i : Nat) : ∀ d : Decision, d.erase.reaches i = d.reaches i
  | .run _ _ => rfl
  | .guard _ _ _ f => by simp only [Decision.erase, Decision.reaches, Decision.reaches_erase i f]
  | .switch _ cs fb => by
      simp only [Decision.erase, Decision.reaches, Decision.reachesChoices_erase i cs,
        Decision.reaches_erase i fb]
  | .fail => rfl

theorem Decision.reachesChoices_erase (i : Nat) : ∀ cs : List (RCheck × Decision),
    Decision.reachesChoices i (Decision.eraseChoices cs) = Decision.reachesChoices i cs
  | [] => rfl
  | (_, d) :: rest => by
      simp only [Decision.eraseChoices, Decision.reachesChoices, Decision.reaches_erase i d,
        Decision.reachesChoices_erase i rest]
end

/-! ## Checking pattern types -/

mutual
def patTyB (E : Env) : Pattern → Ty → Bool
  | .discard, _ | .var _, _ => true
  | .assign _ p, t => patTyB E p t
  | .int _, .int | .float _, .float | .string _, .string => true
  | .tuple ps, .tuple ts => patTysB E ps ts
  | .variant i ps, .named n =>
      match (E.constructors n)[i]? with
      | some fs => patTysB E ps fs
      | none => false
  | .variant j ps, .inferred n _ =>
      match (E.constructors n)[j]? with
      | some fs => patTysB E ps fs
      | none => false
  | .emptyList, .list _ => true
  | .cons p q, .list t => patTyB E p t && patTyB E q (.list t)
  | _, _ => false

def patTysB (E : Env) : List Pattern → List Ty → Bool
  | [], [] => true
  | p :: ps, t :: ts => patTyB E p t && patTysB E ps ts
  | _, _ => false
end

mutual
theorem patTyB_sound (E : Env) : ∀ (p : Pattern) (t : Ty), patTyB E p t = true → PatTy E p t
  | .discard, t, _ => .discard t
  | .var x, t, _ => .var x t
  | .assign _ p, t, h => by
      simp only [patTyB] at h; exact .assign (patTyB_sound E p t h)
  | .int n, t, h => by cases t <;> simp [patTyB] at h; exact .int n
  | .float f, t, h => by cases t <;> simp [patTyB] at h; exact .float f
  | .string s, t, h => by cases t <;> simp [patTyB] at h; exact .string s
  | .tuple ps, t, h => by
      cases t <;> simp only [patTyB, Bool.false_eq_true] at h
      exact .tuple (patTysB_sound E ps _ h)
  | .variant i ps, t, h => by
      cases t <;> simp only [patTyB, Bool.false_eq_true] at h
      rename_i n
      cases hfs : (E.constructors n)[i]? with
      | none => simp [hfs] at h
      | some fs =>
          simp only [hfs] at h
          exact .variant hfs (patTysB_sound E ps fs h)
      rename_i n j
      cases hfs : (E.constructors n)[i]? with
      | none => simp [hfs] at h
      | some fs =>
          simp only [hfs] at h
          exact .variantInferred hfs (patTysB_sound E ps fs h)
  | .emptyList, t, h => by cases t <;> simp [patTyB] at h; exact .emptyList _
  | .cons p q, t, h => by
      cases t <;> simp only [patTyB, Bool.false_eq_true, Bool.and_eq_true] at h
      exact .cons (patTyB_sound E p _ h.1) (patTyB_sound E q _ h.2)

theorem patTysB_sound (E : Env) : ∀ (ps : List Pattern) (ts : List Ty),
    patTysB E ps ts = true → PatTys E ps ts
  | [], [], _ => .nil
  | p :: ps, t :: ts, h => by
      simp only [patTysB, Bool.and_eq_true] at h
      exact .cons (patTyB_sound E p t h.1) (patTysB_sound E ps ts h.2)
  | [], _ :: _, h | _ :: _, [], h => by simp [patTysB] at h
end

def clausesWTB (E : Env) (tys : List Ty) (clauses : List Clause) : Bool :=
  clauses.all fun c => patTysB E c.patterns tys

theorem clausesWTB_sound {E : Env} {tys : List Ty} {clauses : List Clause}
    (h : clausesWTB E tys clauses = true) : ClausesWT E tys clauses := by
  intro c hc
  exact patTysB_sound E _ _ (List.all_eq_true.mp h c hc)

/-! ## What a validated tree guarantees -/

/-- The check `validate` runs on each `case` the Rust compiler exports. -/
def validates (E : Env) (tys : List Ty) (clauses : List Clause) (rust : Decision) : Prop :=
  clausesWTB E tys clauses = true ∧ (compileCase E (rustPick E) tys clauses).erase = rust

instance (E : Env) (tys : List Ty) (clauses : List Clause) (rust : Decision) :
    Decidable (validates E tys clauses rust) := by
  unfold validates; infer_instance

/-- A Rust tree that passes `validate` computes Gleam's first-match result
on every well-typed input, reports missing patterns exactly when some input
matches no clause, and contains every clause some input selects. -/
theorem rust_tree_correct {E : Env} {tys : List Ty} {clauses : List Clause} {rust : Decision}
    (hv : validates E tys clauses rust) {g : Guards} (hg : g.PermInvariant)
    {s : List Value} (hs : HasTypes E s tys) :
    ResEq (rust.eval g s) (firstMatch g s clauses) ∧
    (rust.eval g s = none ↔ firstMatch g s clauses = none) ∧
    (∀ i b, firstMatch g s clauses = some (i, b) → rust.reaches i = true) ∧
    (rust.noFail = true → ∃ r, firstMatch g s clauses = some r) := by
  obtain ⟨hwt, rfl⟩ := hv
  have hc := clausesWTB_sound hwt
  refine ⟨?_, ?_, ?_, ?_⟩
  · rw [Decision.eval_erase]; exact compileCase_complete E _ hg hc hs
  · rw [Decision.eval_erase]; exact compileCase_fail_iff E _ hg hc hs
  · intro i b hm
    rw [Decision.reaches_erase]; exact compileCase_reachable E _ hg hc hs hm
  · intro hnf
    rw [Decision.noFail_erase] at hnf
    exact compileCase_exhaustive E _ hg hc hnf hs

end Gleam.Case
