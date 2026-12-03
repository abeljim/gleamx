import GleamVerify.Case.Correctness

/-!
# Enough fuel, and what that buys

Every step of the compiler shrinks the total size of the patterns still to
check, so `compileCase`, which starts with that size as fuel, never runs
out. With that:

* `compileCase_complete`: the decision tree computes exactly Gleam's
  first-match result for every well-typed input, whether or not the `case`
  is exhaustive. In particular the tree reaches `Fail` exactly when no
  clause matches.
* `compileCase_reachable`: a clause that some input selects appears in the
  tree, so the compiler's "unreachable pattern" warning is never wrong.
-/

namespace Gleam.Case

def checksSize (cs : List Check) : Nat := (cs.map fun c => c.pat.size).sum

theorem Branch.size_eq (b : Branch) : b.size = checksSize b.checks + 1 := rfl

theorem checksSize_append (cs ds : List Check) :
    checksSize (cs ++ ds) = checksSize cs + checksSize ds := by
  simp [checksSize]

theorem checksSize_cons (c : Check) (cs : List Check) :
    checksSize (c :: cs) = c.pat.size + checksSize cs := by
  simp [checksSize]

theorem checksSize_perm {cs ds : List Check} (h : List.Perm cs ds) : checksSize cs = checksSize ds := by
  induction h with
  | nil => rfl
  | cons c _ ih => simp only [checksSize_cons, ih]
  | swap c d cs => simp only [checksSize_cons]; omega
  | trans _ _ ih₁ ih₂ => exact ih₁.trans ih₂

theorem measure_cons (b : Branch) (bs : List Branch) : measure (b :: bs) = b.size + measure bs := by
  simp [measure]

theorem stripCheck_size (v : Var) :
    ∀ (p : Pattern) {p'}, (stripCheck v p).2 = some p' → p'.size ≤ p.size
  | .assign _ p, _, h => by
      simp only [stripCheck] at h
      have := stripCheck_size v p h
      simp [Pattern.size]; omega
  | .var _, _, h | .discard, _, h => by simp [stripCheck] at h
  | .int _, _, h | .float _, _, h | .string _, _, h | .tuple _, _, h
  | .variant _ _, _, h | .emptyList, _, h | .cons _ _, _, h => by
      simp [stripCheck] at h; subst h; exact Nat.le_refl _

theorem stripCheck_conditional (v : Var) :
    ∀ (p : Pattern) {p'}, (stripCheck v p).2 = some p' → p'.rcheck.isSome
  | .assign _ p, _, h => by simp only [stripCheck] at h; exact stripCheck_conditional v p h
  | .var _, _, h | .discard, _, h => by simp [stripCheck] at h
  | .int _, _, h | .float _, _, h | .string _, _, h | .tuple _, _, h
  | .variant _ _, _, h | .emptyList, _, h | .cons _ _, _, h => by
      simp [stripCheck] at h; subst h; simp [Pattern.rcheck]

theorem moveChecks_size : ∀ cs : List Check, checksSize (moveChecks cs).2 ≤ checksSize cs
  | [] => by simp [moveChecks, checksSize]
  | c :: cs => by
      have ih := moveChecks_size cs
      simp only [moveChecks]
      cases hs : stripCheck c.var c.pat with
      | mk bs r =>
        cases r with
        | none => simp only [checksSize_cons]; omega
        | some p' =>
            have := stripCheck_size c.var c.pat (p' := p') (by rw [hs])
            simp only [checksSize_cons]; omega

theorem moveChecks_conditional : ∀ cs : List Check, ∀ c ∈ (moveChecks cs).2, c.pat.rcheck.isSome
  | [] => by simp [moveChecks]
  | c :: cs => by
      have ih := moveChecks_conditional cs
      simp only [moveChecks]
      cases hs : stripCheck c.var c.pat with
      | mk bs r =>
        cases r with
        | none => exact ih
        | some p' =>
            intro c' h
            simp only [List.mem_cons] at h
            rcases h with rfl | h
            · exact stripCheck_conditional c.var c.pat (by rw [hs])
            · exact ih c' h

theorem measure_moveUnconditional :
    ∀ bs : List Branch, measure (bs.map moveUnconditional) ≤ measure bs
  | [] => by simp [measure]
  | b :: bs => by
      have ih := measure_moveUnconditional bs
      have hb := moveChecks_size b.checks
      simp only [List.map_cons, measure_cons, Branch.size_eq, moveUnconditional] at ih ⊢
      omega

/-! ## Splitting shrinks the branches -/

theorem mkChecks_size (v : Var) :
    ∀ (i : Nat) (ts : List Ty) (ps : List Pattern), checksSize (mkChecks v i ts ps) ≤ Pattern.sizes ps
  | i, t :: ts, p :: ps => by
      have := mkChecks_size v (i + 1) ts ps
      simp only [mkChecks, checksSize_cons, Pattern.sizes]; omega
  | _, [], _ => by simp [mkChecks, checksSize]
  | _, _ :: _, [] => by simp [mkChecks, checksSize]

theorem subChecks_size (E : Env) (v : Var) (k : RCheck) :
    ∀ (p : Pattern), p.rcheck.isSome → checksSize (subChecks E v k p) < p.size
  | .tuple ps, _ => by
      have := mkChecks_size v 0 (fieldTypes E v.ty k) ps
      simp only [subChecks, Pattern.subPatterns, Pattern.size]; omega
  | .variant _ ps, _ => by
      have := mkChecks_size v 0 (fieldTypes E v.ty k) ps
      simp only [subChecks, Pattern.subPatterns, Pattern.size]; omega
  | .cons p q, _ => by
      have := mkChecks_size v 0 (fieldTypes E v.ty k) [p, q]
      simp only [subChecks, Pattern.subPatterns, Pattern.size, Pattern.sizes] at this ⊢; omega
  | .int _, _ | .float _, _ | .string _, _ | .emptyList, _ => by
      simp [subChecks, Pattern.subPatterns, mkChecks, checksSize, Pattern.size]
  | .discard, h | .var _, h | .assign _ _, h => by simp [Pattern.rcheck] at h

theorem classify_size {E : Env} {v : Var} {b b' : Branch} {k : RCheck}
    (h : classify E v b = some (k, b')) : b'.size < b.size := by
  obtain ⟨p, rest, hpop, hk, rfl⟩ := classify_spec h
  obtain ⟨hperm, -, -⟩ := popCheck_spec hpop
  have hs := checksSize_perm hperm
  have hsub := subChecks_size E v k p (by simp [hk])
  simp only [Branch.size_eq, checksSize_append] at hs ⊢
  rw [hs, checksSize_cons]
  dsimp only
  omega

theorem measure_selectK_le (E : Env) (v : Var) (k : RCheck) :
    ∀ bs : List Branch, measure (selectK E v k bs) ≤ measure bs
  | [] => by simp [selectK, measure]
  | b :: bs => by
      have ih := measure_selectK_le E v k bs
      rw [measure_cons]
      cases hc : classify E v b with
      | none => simp [selectK, hc, measure_cons] at ih ⊢; omega
      | some kb =>
          obtain ⟨k', b'⟩ := kb
          have := classify_size hc
          by_cases hk : k' = k
          · simp [selectK, hc, hk, measure_cons] at ih ⊢; omega
          · simp [selectK, hc, hk] at ih ⊢; omega

theorem measure_selectFallback_le (E : Env) (v : Var) :
    ∀ bs : List Branch, measure (selectFallback E v bs) ≤ measure bs
  | [] => by simp [selectFallback, measure]
  | b :: bs => by
      have ih := measure_selectFallback_le E v bs
      simp only [selectFallback, List.filter_cons] at ih ⊢
      split
      · simp only [measure_cons]; omega
      · simp only [measure_cons]; omega

/-- Splitting on a variable that the first branch checks shrinks every
list the switch compiles. -/
theorem measure_split_lt {E : Env} {v : Var} {first : Branch} {rest : List Branch}
    (hc : (classify E v first).isSome) :
    (measure (selectFallback E v (first :: rest)) < measure (first :: rest)) ∧
      ∀ k, measure (selectK E v k (first :: rest)) < measure (first :: rest) := by
  obtain ⟨⟨k', b'⟩, hcl⟩ := Option.isSome_iff_exists.mp hc
  have hsz := classify_size hcl
  have hpos : 0 < first.size := by simp [Branch.size_eq]
  constructor
  · have := measure_selectFallback_le E v rest
    rw [measure_cons]
    simp [selectFallback, hcl] at this ⊢; omega
  · intro k
    have := measure_selectK_le E v k rest
    rw [measure_cons]
    by_cases hk : k' = k
    · simp [selectK, hcl, hk, measure_cons] at this ⊢; omega
    · simp [selectK, hcl, hk] at this ⊢; omega

theorem popCheck_isSome {v : Var} : ∀ {cs : List Check} {c : Check}, c ∈ cs → c.var = v →
    ∃ p rest, popCheck v cs = some (p, rest) ∧ ⟨v, p⟩ ∈ cs
  | [], _, h, _ => by cases h
  | c' :: cs, c, h, hv => by
      unfold popCheck
      by_cases hc' : c'.var = v
      · simp only [hc', if_true]
        refine ⟨c'.pat, cs, rfl, ?_⟩
        have : c' = ⟨v, c'.pat⟩ := by cases c'; simp_all
        rw [← this]; simp
      · simp only [hc', if_false]
        simp only [List.mem_cons] at h
        rcases h with rfl | h
        · exact absurd hv hc'
        · obtain ⟨p, rest, hp, hm⟩ := popCheck_isSome h hv
          simp only [hp]
          exact ⟨p, c' :: rest, rfl, List.mem_cons_of_mem _ hm⟩

/-- A branch whose checks are all conditional and that checks `v` is sent
to a choice, not the fallback. -/
theorem classify_isSome {E : Env} {b : Branch} {c : Check} (hc : c ∈ b.checks)
    (hcond : ∀ c ∈ b.checks, c.pat.rcheck.isSome) : (classify E c.var b).isSome := by
  obtain ⟨p, rest, hpop, hm⟩ := popCheck_isSome hc rfl
  obtain ⟨k, hk⟩ := Option.isSome_iff_exists.mp (hcond _ hm)
  simp [classify, hpop, hk]

/-! ## Completeness -/

theorem compile_complete (E : Env) (pick : Pick) {g : Guards} (hg : g.PermInvariant)
    {s : List Value} :
    ∀ (fuel : Nat) (bs : List Branch), measure bs < fuel → (∀ b ∈ bs, BranchWT E s b) →
      ResEq ((compile E pick fuel bs).eval g s) (branchesSem g s bs)
  | 0, _, h, _ => absurd h (Nat.not_lt_zero _)
  | fuel + 1, bs, hfuel, hwt => by
      have happrox := compile_sound E pick hg (fuel + 1) bs hwt
      cases hr : (compile E pick (fuel + 1) bs).eval g s with
      | some r => rw [hr] at happrox; exact happrox
      | none =>
        obtain ⟨hsim, hwt'⟩ := sim_map_moveUnconditional hwt
        refine ResEq.trans ?_ (Sim.sem hg hsim).symm
        have hmeas := measure_moveUnconditional bs
        have hcond : ∀ b ∈ bs.map moveUnconditional, ∀ c ∈ b.checks, c.pat.rcheck.isSome := by
          intro b hb
          obtain ⟨b0, -, rfl⟩ := List.mem_map.mp hb
          exact moveChecks_conditional b0.checks
        simp only [compile] at hr
        generalize bs.map moveUnconditional = ms at hwt' hr hmeas hcond
        cases ms with
        | nil => trivial
        | cons first rest =>
          simp only at hr
          split at hr
          · rename_i hp
            have hfc := pivot_none hp
            obtain ⟨r, hrs⟩ := resolve_isSome (hwt' first (by simp)).bindings
            split at hr
            · rename_i hgd
              simp [Decision.eval, hrs] at hr
            · rename_i gi hgd
              simp only [Decision.eval, hrs] at hr
              split at hr
              · cases hr
              · rename_i hgf
                have ih := compile_complete E pick hg fuel rest
                  (by rw [measure_cons] at hmeas; simp [Branch.size_eq] at hmeas; omega)
                  (fun b hb => hwt' b (List.mem_cons_of_mem _ hb))
                rw [hr] at ih
                simp only [branchesSem, matches_of_no_checks hfc, hrs, hgd, guardPasses]
                simp only [hgf, if_false, Bool.false_eq_true]
                exact ih
          · rename_i c hp
            obtain ⟨val, hv, hty, -⟩ := (hwt' first (by simp)).checks c (pivot_mem hp)
            obtain ⟨L, hw, hs, he, -, hshape⟩ :=
              switchOn_spec (g := g) (compile E pick fuel) hwt' hv hty
            have hlt := measure_split_lt (E := E) (rest := rest)
              (classify_isSome (pivot_mem hp) (hcond first (by simp)))
            have hL : measure L < fuel := by
              rcases hshape with rfl | ⟨k, rfl⟩
              · have := hlt.1; omega
              · have := hlt.2 k; omega
            have ih := compile_complete E pick hg fuel L hL hw
            rw [he] at hr
            rw [hr] at ih
            exact ResEq.trans ih (Sim.sem hg hs).symm

mutual
theorem eval_reaches {g : Guards} {s : List Value} :
    ∀ (d : Decision) {i : Nat} {b : Bindings}, d.eval g s = some (i, b) → d.reaches i = true
  | .run c bs, i, b, h => by
      simp only [Decision.eval] at h
      cases hr : resolve s bs <;> simp [hr] at h
      simp [Decision.reaches, h.1]
  | .guard gi c bs f, i, b, h => by
      simp only [Decision.eval] at h
      cases hr : resolve s bs <;> simp only [hr] at h
      · cases h
      · split at h
        · simp at h; simp [Decision.reaches, h.1]
        · simp [Decision.reaches, eval_reaches f h]
  | .switch v cs fb, i, b, h => by
      simp only [Decision.eval] at h
      cases hv : v.get s <;> simp only [hv] at h
      · cases h
      · rename_i val
        cases hc : Decision.evalChoices g s val cs <;> simp only [hc] at h
        · simp [Decision.reaches, eval_reaches fb h]
        · simp [Decision.reaches, evalChoices_reaches cs hc h]
  | .fail, _, _, h => by simp [Decision.eval] at h

theorem evalChoices_reaches {g : Guards} {s : List Value} {val : Value} :
    ∀ (cs : List (RCheck × Decision)) {o : Option (Nat × Bindings)} {i : Nat} {b : Bindings},
      Decision.evalChoices g s val cs = some o → o = some (i, b) → Decision.reachesChoices i cs = true
  | [], _, _, _, h, _ => by simp [Decision.evalChoices] at h
  | (k, d) :: rest, o, i, b, h, ho => by
      simp only [Decision.evalChoices] at h
      split at h
      · simp at h; subst h
        simp [Decision.reachesChoices, eval_reaches d ho]
      · simp [Decision.reachesChoices, evalChoices_reaches rest h ho]
end

/-! ## A whole `case` expression -/

/-- **Completeness.** The tree computes exactly the first-match result for
every well-typed input: it fails exactly when no clause matches. -/
theorem compileCase_complete (E : Env) (pick : Pick) {g : Guards} (hg : g.PermInvariant)
    {tys : List Ty} {clauses : List Clause} (hc : ClausesWT E tys clauses)
    {s : List Value} (hs : HasTypes E s tys) :
    ResEq ((compileCase E pick tys clauses).eval g s) (firstMatch g s clauses) := by
  unfold compileCase
  rw [← toBranches_sem g hs hc]
  exact compile_complete E pick hg _ _ (Nat.lt_succ_self _) (toBranches_wt hs hc)

/-- **Reachability.** A clause some well-typed input selects appears in the
tree, so the compiler never warns that it is unreachable. -/
theorem compileCase_reachable (E : Env) (pick : Pick) {g : Guards} (hg : g.PermInvariant)
    {tys : List Ty} {clauses : List Clause} (hc : ClausesWT E tys clauses)
    {s : List Value} (hs : HasTypes E s tys) {i : Nat} {b : Bindings}
    (hm : firstMatch g s clauses = some (i, b)) :
    (compileCase E pick tys clauses).reaches i = true := by
  have h := compileCase_complete E pick hg hc hs
  rw [hm] at h
  cases he : (compileCase E pick tys clauses).eval g s with
  | none => rw [he] at h; exact h.elim
  | some r =>
      obtain ⟨i', b'⟩ := r
      rw [he] at h
      obtain ⟨rfl, -⟩ := h
      exact eval_reaches _ he

/-- **Missing patterns.** If the tree contains a reachable `Fail`, some
input matches no clause; conversely if no input is left unmatched then the
tree never evaluates to a failure. -/
theorem compileCase_fail_iff (E : Env) (pick : Pick) {g : Guards} (hg : g.PermInvariant)
    {tys : List Ty} {clauses : List Clause} (hc : ClausesWT E tys clauses)
    {s : List Value} (hs : HasTypes E s tys) :
    (compileCase E pick tys clauses).eval g s = none ↔ firstMatch g s clauses = none := by
  have h := compileCase_complete E pick hg hc hs
  cases h₁ : (compileCase E pick tys clauses).eval g s <;>
    cases h₂ : firstMatch g s clauses <;> rw [h₁, h₂] at h <;> simp_all [ResEq]

/-- With every guard failing, the clause first-match picks has no guard. -/
theorem firstMatch_no_guards {s : List Value} :
    ∀ {clauses : List Clause} {i : Nat} {b : Bindings},
      firstMatch (fun _ _ => false) s clauses = some (i, b) →
      ∃ c ∈ clauses, c.guard = none ∧ c.clause = i ∧ matchPats c.patterns s = some b
  | [], _, _, h => by simp [firstMatch] at h
  | c :: cs, i, b, h => by
      simp only [firstMatch] at h
      cases hm : matchPats c.patterns s with
      | none =>
          rw [hm] at h
          obtain ⟨c', hc', h'⟩ := firstMatch_no_guards h
          exact ⟨c', List.mem_cons_of_mem _ hc', h'⟩
      | some b' =>
          rw [hm] at h
          cases hg : c.guard with
          | none =>
              simp only [hg, guardPasses, if_true, Option.some.injEq, Prod.mk.injEq] at h
              obtain ⟨rfl, rfl⟩ := h
              exact ⟨c, by simp, hg, rfl, hm⟩
          | some gi =>
              simp only [hg, guardPasses, Bool.false_eq_true, if_false] at h
              obtain ⟨c', hc', h'⟩ := firstMatch_no_guards h
              exact ⟨c', List.mem_cons_of_mem _ hc', h'⟩

/-- **What the type checker relies on.** When the compiler reports no
missing patterns, every well-typed input matches some clause that has no
guard, since a guard may always fail. This is the exhaustiveness premise
of the `case` typing rule in `Core/Exhaustive.lean`. -/
theorem compileCase_exhaustive_unguarded (E : Env) (pick : Pick)
    {tys : List Ty} {clauses : List Clause} (hc : ClausesWT E tys clauses)
    (hnf : (compileCase E pick tys clauses).noFail = true)
    {s : List Value} (hs : HasTypes E s tys) :
    ∃ c ∈ clauses, c.guard = none ∧ ∃ b, matchPats c.patterns s = some b := by
  have hg : Guards.PermInvariant (fun _ _ => false) := fun _ _ _ _ => rfl
  obtain ⟨⟨i, b⟩, hr⟩ := compileCase_exhaustive E pick hg hc hnf hs
  obtain ⟨c, hc', hgd, -, hm⟩ := firstMatch_no_guards hr
  exact ⟨c, hc', hgd, b, hm⟩

end Gleam.Case
