import GleamVerify.Case.Split

/-!
# Correctness of the case compiler

For well-typed subjects and patterns, and guards that look variables up by
name:

* `compile_sound`: whenever the decision tree picks a clause, Gleam's
  first-match semantics picks the same clause with the same bindings.
* `compile_exhaustive`: when the tree has no `Fail` node (the compiler
  reports no missing patterns), the tree always picks a clause.
* `compileCase_correct`: together, a `case` the compiler accepts as
  exhaustive always matches, and its decision tree computes exactly the
  first-match result.
-/

namespace Gleam.Case

/-- The tree's result, when it has one, is the meaning of the branches. -/
def Approx : Option (Nat × Bindings) → Option (Nat × Bindings) → Prop
  | none, _ => True
  | some r, o => ResEq (some r) o

theorem Approx.trans {o p q : Option (Nat × Bindings)} (h : Approx o p) (h' : ResEq p q) :
    Approx o q := by
  cases o with
  | none => trivial
  | some r => exact ResEq.trans h h'

/-! ## Evaluating a switch built from choices -/

theorem evalChoices_map (g : Guards) (s : List Value) (val : Value) (rec : List Branch → Decision) :
    ∀ chs : List Choice,
      (Decision.evalChoices g s val (chs.map fun ch => (ch.check, rec ch.branches)) = none ∧
        ∀ ch ∈ chs, ch.check.test val = false) ∨
      ∃ ch ∈ chs, ch.check.test val = true ∧
        Decision.evalChoices g s val (chs.map fun ch => (ch.check, rec ch.branches)) =
          some ((rec ch.branches).eval g s)
  | [] => .inl ⟨rfl, by simp⟩
  | ch :: chs => by
      simp only [List.map_cons, Decision.evalChoices]
      cases ht : ch.check.test val
      · simp only [Bool.false_eq_true, if_false]
        rcases evalChoices_map g s val rec chs with ⟨h₁, h₂⟩ | ⟨ch', hch', ht', he⟩
        · exact .inl ⟨h₁, by simp [ht]; exact h₂⟩
        · exact .inr ⟨ch', by simp [hch'], ht', he⟩
      · exact .inr ⟨ch, by simp, ht, by simp⟩

theorem noFailChoices_map (rec : List Branch → Decision) :
    ∀ chs : List Choice, Decision.noFailChoices (chs.map fun ch => (ch.check, rec ch.branches)) = true →
      ∀ ch ∈ chs, (rec ch.branches).noFail = true
  | [], _ => by simp
  | ch :: chs, h => by
      simp only [List.map_cons, Decision.noFailChoices, Bool.and_eq_true] at h
      intro ch' hch'
      simp only [List.mem_cons] at hch'
      rcases hch' with rfl | hch'
      · exact h.1
      · exact noFailChoices_map rec chs h.2 ch' hch'

theorem eval_switch (g : Guards) (s : List Value) (v : Var) (cs : List (RCheck × Decision))
    (fb : Decision) (val : Value) (hv : v.get s = some val) :
    (Decision.switch v cs fb).eval g s =
      match Decision.evalChoices g s val cs with
      | some r => r
      | none => fb.eval g s := by
  simp only [Decision.eval, hv]
  rfl

theorem noFail_switch (v : Var) (cs : List (RCheck × Decision)) (fb : Decision) :
    (Decision.switch v cs fb).noFail = (Decision.noFailChoices cs && fb.noFail) := by
  simp [Decision.noFail]

/-! ## One switch step -/

/-- A value of an inferred variant fails the check for any other variant. -/
theorem unreachable_test {E : Env} {v : Var} {k : RCheck} {val : Value}
    (hu : unreachable v k = true) (hty : HasType E val v.ty) : k.test val = false := by
  unfold unreachable at hu
  generalize v.ty = t at hu hty
  cases t <;> cases k <;> simp at hu
  cases hty
  simp [RCheck.test]
  omega

theorem initialChoices_reachable {E : Env} {v : Var} {init : List Choice}
    (hi : initialChoices E v.ty = some init) : ∀ ch ∈ init, unreachable v ch.check = false := by
  intro ch hch
  unfold unreachable
  generalize v.ty = t at hi
  cases t
  case inferred n i => simp [initialChoices] at hi; subst hi; simp at hch; subst hch; simp
  all_goals (cases ch.check <;> rfl)

/-- Building a switch on `v` either fails, or evaluates to compiling one list
of branches that means the same as the input and stays well-typed. -/
theorem switchOn_spec {E : Env} {g : Guards} {s : List Value} (rec : List Branch → Decision)
    {v : Var} {val : Value} {bs : List Branch} (hwt : ∀ b ∈ bs, BranchWT E s b)
    (hv : v.get s = some val) (hty : HasType E val v.ty) :
      ∃ L, (∀ b ∈ L, BranchWT E s b) ∧ Sim s bs L ∧
        (switchOn E rec v bs).eval g s = (rec L).eval g s ∧
        ((switchOn E rec v bs).noFail = true → (rec L).noFail = true) ∧
        (L = selectFallback E v bs ∨ ∃ k, L = selectK E v k bs) := by
  have choice_case : ∀ st : Splitter, ∀ init, SplitInv E v init bs st →
      ∀ ch ∈ st.choices, ch.check.test val = true →
        (∀ b ∈ ch.branches, BranchWT E s b) ∧ Sim s bs ch.branches ∧
          (ch.branches = selectFallback E v bs ∨ ∃ k, ch.branches = selectK E v k bs) := by
    intro st init hinv ch hch ht
    rw [hinv.branches ch hch]
    obtain ⟨h₁, h₂⟩ := sim_selectK hv hty ht hwt
    exact ⟨h₂, h₁, .inr ⟨_, rfl⟩⟩
  have fallback_case : ∀ st : Splitter, ∀ init, SplitInv E v init bs st →
      (∀ ch ∈ st.choices, ch.check.test val = false) →
        (∀ b ∈ st.fallback, BranchWT E s b) ∧ Sim s bs st.fallback ∧
          (st.fallback = selectFallback E v bs ∨ ∃ k, st.fallback = selectK E v k bs) := by
    intro st init hinv hnone
    rw [hinv.fallback]
    refine ⟨selectFallback_wt hwt, sim_selectFallback hv ?_, .inl rfl⟩
    intro b hb k b' hc
    cases hu : unreachable v k
    · obtain ⟨ch, hch, rfl⟩ := hinv.covered b hb k b' hc hu
      exact hnone ch hch
    · exact unreachable_test hu hty
  unfold switchOn
  cases hi : initialChoices E v.ty with
  | none =>
      have hinv := split_inv E v [] (by simp) (by simp) bs
      simp only
      rw [eval_switch g s v _ _ val hv, noFail_switch]
      rcases evalChoices_map g s val rec (split E v [] bs).choices with ⟨he, hnone⟩ | ⟨ch, hch, ht, he⟩
      · obtain ⟨hw, hs, hsh⟩ := fallback_case _ _ hinv hnone
        exact ⟨_, hw, hs, by rw [he], fun h => by simp at h; exact h.2, hsh⟩
      · obtain ⟨hw, hs, hsh⟩ := choice_case _ _ hinv ch hch ht
        refine ⟨_, hw, hs, by rw [he], fun h => ?_, hsh⟩
        simp only [Bool.and_eq_true] at h
        exact noFailChoices_map rec _ h.1 ch hch
  | some init =>
      have hinit : ∀ ch ∈ init, ch.branches = [] := by
        intro ch hch
        cases hty' : v.ty <;> rw [hty'] at hi <;> simp [initialChoices] at hi <;> subst hi <;>
          simp at hch <;> (try rcases hch with rfl | rfl) <;> (try obtain ⟨_, _, rfl⟩ := hch) <;>
          (try subst hch) <;> rfl
      have hinv := split_inv E v init hinit (initialChoices_reachable hi) bs
      obtain ⟨ch₀, hch₀, ht₀⟩ := initialChoices_cover hi hty
      obtain ⟨chc, hchc, hkc⟩ := hinv.init ch₀ hch₀
      have hcov : chc.check.test val = true := by rw [hkc]; exact ht₀
      simp only
      split
      · rename_i hig
        rw [eval_switch g s v _ _ val hv, noFail_switch]
        rcases evalChoices_map g s val rec ((split E v init bs).choices.filter (!·.ignored)) with
          ⟨he, hnone⟩ | ⟨ch, hch, ht, he⟩
        · rw [he]
          by_cases hpass : ∃ ch ∈ (split E v init bs).choices, ch.check.test val = true
          · obtain ⟨ch, hch, ht⟩ := hpass
            have hignored : ch.ignored = true := by
              cases hci : ch.ignored
              · have := hnone ch (List.mem_filter.mpr ⟨hch, by simp [hci]⟩)
                rw [ht] at this; cases this
              · rfl
            have hfb : ch.branches = (split E v init bs).fallback := by
              rw [hinv.branches ch hch, hinv.fallback]
              exact selectK_eq_fallback (hinv.ignored ch hch hignored)
            obtain ⟨hw, hs, hsh⟩ := choice_case _ _ hinv ch hch ht
            rw [hfb] at hw hs hsh
            exact ⟨_, hw, hs, rfl, fun h => by simp at h; exact h.2, hsh⟩
          · have hnone' : ∀ ch ∈ (split E v init bs).choices, ch.check.test val = false := by
              intro ch hch
              cases ht : ch.check.test val
              · rfl
              · exact absurd ⟨ch, hch, ht⟩ hpass
            obtain ⟨hw, hs, hsh⟩ := fallback_case _ _ hinv hnone'
            exact ⟨_, hw, hs, rfl, fun h => by simp at h; exact h.2, hsh⟩
        · obtain ⟨hch, -⟩ := List.mem_filter.mp hch
          obtain ⟨hw, hs, hsh⟩ := choice_case _ _ hinv ch hch ht
          refine ⟨_, hw, hs, by rw [he], fun h => ?_, hsh⟩
          simp only [Bool.and_eq_true] at h
          exact noFailChoices_map rec _ h.1 ch (List.mem_filter.mpr ⟨hch, by
            have := (List.mem_filter.mp ‹ch ∈ List.filter _ _›).2; exact this⟩)
      · split
        · rename_i hnil
          have hmem := hchc
          rw [List.getLast?_eq_none_iff.mp hnil] at hmem
          cases hmem
        · rename_i last hlast
          have hsplit : (split E v init bs).choices = (split E v init bs).choices.dropLast ++ [last] := by
            obtain ⟨ys, hys⟩ := List.getLast?_eq_some_iff.mp hlast
            rw [hys, List.dropLast_concat]
          rw [eval_switch g s v _ _ val hv, noFail_switch]
          rcases evalChoices_map g s val rec (split E v init bs).choices.dropLast with
            ⟨he, hnone⟩ | ⟨ch, hch, ht, he⟩
          · rw [he]
            have hlastpass : last.check.test val = true := by
              have hmem := hchc
              rw [hsplit] at hmem
              rcases List.mem_append.mp hmem with hmem | hmem
              · rw [hnone chc hmem] at hcov; cases hcov
              · rw [List.mem_singleton] at hmem; subst hmem; exact hcov
            have hlastmem : last ∈ (split E v init bs).choices := by
              rw [hsplit]; simp
            obtain ⟨hw, hs, hsh⟩ := choice_case _ _ hinv last hlastmem hlastpass
            exact ⟨_, hw, hs, rfl, fun h => by simp at h; exact h.2, hsh⟩
          · have hmem : ch ∈ (split E v init bs).choices := by
              rw [hsplit]; exact List.mem_append_left _ hch
            obtain ⟨hw, hs, hsh⟩ := choice_case _ _ hinv ch hmem ht
            refine ⟨_, hw, hs, by rw [he], fun h => ?_, hsh⟩
            simp only [Bool.and_eq_true] at h
            exact noFailChoices_map rec _ h.1 ch hch

/-! ## The compiler -/

theorem pivot_mem {pick : Pick} {first : Branch} {bs : List Branch} {c : Check}
    (h : pivot pick first bs = some c) : c ∈ first.checks := by
  unfold pivot at h
  split at h
  · rename_i c' hc'
    cases h
    exact List.mem_of_getElem? hc'
  · cases hf : first.checks with
    | nil => simp [hf] at h
    | cons c' cs => simp [hf] at h; subst h; simp

theorem pivot_none {pick : Pick} {first : Branch} {bs : List Branch}
    (h : pivot pick first bs = none) : first.checks = [] := by
  unfold pivot at h
  split at h
  · cases h
  · cases hf : first.checks with
    | nil => rfl
    | cons c' cs => simp [hf] at h

theorem matches_of_no_checks {s : List Value} {b : Branch} (h : b.checks = []) :
    b.matches s = resolve s b.bindings := by
  rw [Branch.matches_eq, h]
  simp [checksMatch, optAppend_some_nil]

theorem resolve_isSome {s : List Value} :
    ∀ {bs : List (Name × Var)}, (∀ xb ∈ bs, ∃ val, xb.2.get s = some val) →
      ∃ r, resolve s bs = some r
  | [], _ => ⟨[], rfl⟩
  | (x, v) :: bs, h => by
      obtain ⟨val, hv⟩ := h (x, v) (by simp)
      obtain ⟨r, hr⟩ := resolve_isSome (fun xb hxb => h xb (List.mem_cons_of_mem _ hxb))
      exact ⟨(x, val) :: r, by simp [resolve, hv, hr]⟩

/-- Soundness: whenever the decision tree picks a clause, the first-match
semantics of the branches picks the same one, with the same bindings. -/
theorem compile_sound (E : Env) (pick : Pick) {g : Guards} (hg : g.PermInvariant)
    {s : List Value} :
    ∀ (fuel : Nat) (bs : List Branch), (∀ b ∈ bs, BranchWT E s b) →
      Approx ((compile E pick fuel bs).eval g s) (branchesSem g s bs)
  | 0, _, _ => by simp [compile, Decision.eval, Approx]
  | fuel + 1, bs, hwt => by
      obtain ⟨hsim, hwt'⟩ := sim_map_moveUnconditional hwt
      have hres := (Sim.sem hg hsim).symm
      refine Approx.trans ?_ hres
      simp only [compile]
      generalize bs.map moveUnconditional = ms at hwt' ⊢
      cases ms with
      | nil => simp [Decision.eval, Approx]
      | cons first rest =>
        simp only
        split
        · rename_i hp
          have hfc := pivot_none hp
          split
          · rename_i hgd
            simp only [Decision.eval]
            cases hr : resolve s first.bindings with
            | none => simp [Approx]
            | some r =>
                simp only [Option.map_some, branchesSem, matches_of_no_checks hfc, hr, hgd,
                  guardPasses, if_true]
                exact (ResEq.refl (some (first.clause, r)) : ResEq _ _)
          · rename_i gi hgd
            simp only [Decision.eval]
            cases hr : resolve s first.bindings with
            | none => simp [Approx]
            | some r =>
                simp only [branchesSem, matches_of_no_checks hfc, hr, hgd, guardPasses]
                split
                · exact (ResEq.refl (some (first.clause, r)) : ResEq _ _)
                · exact compile_sound E pick hg fuel rest
                    (fun b hb => hwt' b (List.mem_cons_of_mem _ hb))
        · rename_i c hp
          obtain ⟨val, hv, hty, -⟩ := (hwt' first (by simp)).checks c (pivot_mem hp)
          obtain ⟨L, hw, hs, he, -, -⟩ := switchOn_spec (g := g) (compile E pick fuel) hwt' hv hty
          rw [he]
          exact Approx.trans (compile_sound E pick hg fuel L hw) (Sim.sem hg hs).symm

/-- Exhaustiveness: when the tree has no `Fail` node, it picks a clause for
every well-typed input. -/
theorem compile_exhaustive (E : Env) (pick : Pick) (g : Guards) {s : List Value} :
    ∀ (fuel : Nat) (bs : List Branch), (∀ b ∈ bs, BranchWT E s b) →
      (compile E pick fuel bs).noFail = true → ∃ r, (compile E pick fuel bs).eval g s = some r
  | 0, _, _, h => by simp [compile, Decision.noFail] at h
  | fuel + 1, bs, hwt, hnf => by
      obtain ⟨-, hwt'⟩ := sim_map_moveUnconditional hwt
      simp only [compile] at hnf ⊢
      generalize bs.map moveUnconditional = ms at hwt' hnf ⊢
      cases ms with
      | nil => simp [Decision.noFail] at hnf
      | cons first rest =>
        simp only at hnf ⊢
        split at hnf
        · rename_i hp
          obtain ⟨r, hr⟩ := resolve_isSome (hwt' first (by simp)).bindings
          split at hnf
          · rename_i hgd
            simp only [hgd, Decision.eval, hr]
            exact ⟨_, rfl⟩
          · rename_i gi hgd
            simp only [hgd, Decision.eval, hr]
            split
            · exact ⟨_, rfl⟩
            · simp only [Decision.noFail] at hnf
              exact compile_exhaustive E pick g fuel rest
                (fun b hb => hwt' b (List.mem_cons_of_mem _ hb)) hnf
        · rename_i c hp
          obtain ⟨val, hv, hty, -⟩ := (hwt' first (by simp)).checks c (pivot_mem hp)
          obtain ⟨L, hw, -, he, hn, -⟩ := switchOn_spec (g := g) (compile E pick fuel) hwt' hv hty
          rw [he]
          exact compile_exhaustive E pick g fuel L hw (hn hnf)

/-! ## A whole `case` expression -/

theorem subjectChecks_wt {E : Env} {s : List Value} :
    ∀ (i : Nat) (vs : List Value) (tys : List Ty) (ps : List Pattern),
      HasTypes E vs tys → PatTys E ps tys →
      (∀ j (h : j < vs.length), s[i + j]? = some vs[j]) →
      ∀ c ∈ subjectChecks i tys ps, CheckWT E s c
  | _, [], _, _, .nil, _, _ => by simp [subjectChecks]
  | i, v :: vs, t :: tys, p :: ps, .cons hv hvs, .cons hp hps, hs => by
      intro c hc
      simp only [subjectChecks, List.mem_cons] at hc
      rcases hc with rfl | hc
      · have h0 := hs 0 (by simp)
        simp only [Nat.add_zero, List.getElem_cons_zero] at h0
        exact ⟨v, by simp [Var.get, h0, getPath], hv, hp⟩
      · exact subjectChecks_wt (i + 1) vs tys ps hvs hps
          (fun j h => by
            have := hs (j + 1) (by simp; omega)
            simpa [Nat.add_assoc, Nat.add_comm 1 j] using this) c hc
  | _, _ :: _, _, [], .cons _ _, h, _ => nomatch h

theorem subjectChecks_match (s : List Value) (vs : List Value) :
    ∀ (i : Nat) (tys : List Ty) (ps : List Pattern),
      vs.length = tys.length → ps.length = tys.length →
      (∀ j (h : j < vs.length), s[i + j]? = some vs[j]) →
      checksMatch s (subjectChecks i tys ps) = matchPats ps vs := by
  induction vs with
  | nil =>
      intro i tys ps hl hl' _
      cases tys with
      | cons => simp at hl
      | nil =>
          cases ps with
          | cons => simp at hl'
          | nil => simp [subjectChecks, checksMatch, matchPats]
  | cons v vs ih =>
      intro i tys ps hl hl' hs
      cases tys with
      | nil => simp at hl
      | cons t tys =>
          cases ps with
          | nil => simp at hl'
          | cons p ps =>
              have h0 := hs 0 (by simp)
              simp only [Nat.add_zero, List.getElem_cons_zero] at h0
              simp only [subjectChecks, checksMatch_cons, matchPats_cons]
              simp only [Var.get, h0, getPath, Option.bind_some]
              congr 1
              exact ih (i + 1) tys ps (by simpa using hl) (by simpa using hl')
                (fun j h => by
                  have := hs (j + 1) (by simp; omega)
                  simpa [Nat.add_assoc, Nat.add_comm 1 j] using this)

/-- The clauses of a `case` are well-typed against the types of its
subjects, as the type checker ensures. -/
def ClausesWT (E : Env) (tys : List Ty) (clauses : List Clause) : Prop :=
  ∀ c ∈ clauses, PatTys E c.patterns tys

theorem toBranches_sem {E : Env} (g : Guards) {tys : List Ty} {s : List Value}
    (hs : HasTypes E s tys) :
    ∀ {clauses : List Clause}, ClausesWT E tys clauses →
      branchesSem g s (clauses.map (Clause.toBranch tys)) = firstMatch g s clauses
  | [], _ => rfl
  | c :: cs, hc => by
      have hm : (c.toBranch tys).matches s = matchPats c.patterns s := by
        rw [Branch.matches_eq]
        simp only [Clause.toBranch, resolve, optAppend_nil_some]
        exact subjectChecks_match s s 0 tys c.patterns hs.length (hc c (by simp)).length
          (fun j h => by simp [h])
      simp only [List.map_cons, branchesSem, firstMatch, hm]
      rw [toBranches_sem g hs (fun c' h => hc c' (List.mem_cons_of_mem _ h))]
      rfl

theorem toBranches_wt {E : Env} {tys : List Ty} {s : List Value} (hs : HasTypes E s tys)
    {clauses : List Clause} (hc : ClausesWT E tys clauses) :
    ∀ b ∈ clauses.map (Clause.toBranch tys), BranchWT E s b := by
  intro b hb
  obtain ⟨c, hcm, rfl⟩ := List.mem_map.mp hb
  exact ⟨subjectChecks_wt 0 s tys c.patterns hs (hc c hcm) (fun j h => by simp [h]),
    by simp [Clause.toBranch]⟩

/-- **Soundness of the compiled `case`.** Whatever clause the decision tree
runs, Gleam's first-match semantics runs that clause with the same
bindings. -/
theorem compileCase_sound (E : Env) (pick : Pick) {g : Guards} (hg : g.PermInvariant)
    {tys : List Ty} {clauses : List Clause} (hc : ClausesWT E tys clauses)
    {s : List Value} (hs : HasTypes E s tys) :
    Approx ((compileCase E pick tys clauses).eval g s) (firstMatch g s clauses) := by
  unfold compileCase
  rw [← toBranches_sem g hs hc]
  exact compile_sound E pick hg _ _ (toBranches_wt hs hc)

/-- **Exhaustiveness.** If the compiled tree has no `Fail` node, so the
compiler reports no missing patterns, then every well-typed input matches some
clause, and the tree runs exactly the clause and bindings first-match
semantics gives. -/
theorem compileCase_correct (E : Env) (pick : Pick) {g : Guards} (hg : g.PermInvariant)
    {tys : List Ty} {clauses : List Clause} (hc : ClausesWT E tys clauses)
    (hnf : (compileCase E pick tys clauses).noFail = true)
    {s : List Value} (hs : HasTypes E s tys) :
    ∃ r r', (compileCase E pick tys clauses).eval g s = some r ∧
      firstMatch g s clauses = some r' ∧ ResEq (some r) (some r') := by
  obtain ⟨r, hr⟩ : ∃ r, (compileCase E pick tys clauses).eval g s = some r := by
    unfold compileCase at hnf ⊢
    exact compile_exhaustive E pick g _ _ (toBranches_wt hs hc) hnf
  have happrox := compileCase_sound E pick hg hc hs
  rw [hr] at happrox
  cases hf : firstMatch g s clauses with
  | none => rw [hf] at happrox; obtain ⟨_, _⟩ := r; exact happrox.elim
  | some r' => rw [hf] at happrox; exact ⟨r, r', hr, rfl, happrox⟩

/-- Gleam's guarantee for a `case` the compiler accepts: it never falls
through. -/
theorem compileCase_exhaustive (E : Env) (pick : Pick) {g : Guards} (hg : g.PermInvariant)
    {tys : List Ty} {clauses : List Clause} (hc : ClausesWT E tys clauses)
    (hnf : (compileCase E pick tys clauses).noFail = true)
    {s : List Value} (hs : HasTypes E s tys) :
    ∃ r, firstMatch g s clauses = some r := by
  obtain ⟨_, r', _, hf, _⟩ := compileCase_correct E pick hg hc hnf hs
  exact ⟨r', hf⟩

end Gleam.Case
