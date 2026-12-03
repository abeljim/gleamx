import GleamVerify.Case.Patterns

/-!
# Moving unconditional patterns and splitting branches preserve meaning
-/

namespace Gleam.Case

/-- A branch whose checks are well-typed and whose bindings resolve. -/
structure BranchWT (E : Env) (s : List Value) (b : Branch) : Prop where
  checks : ∀ c ∈ b.checks, CheckWT E s c
  bindings : ∀ xb ∈ b.bindings, ∃ val, xb.2.get s = some val

theorem OptPerm.interchange (a b c d : Option Bindings) :
    OptPerm (optAppend (optAppend a b) (optAppend c d)) (optAppend (optAppend a c) (optAppend b d)) := by
  cases a <;> cases b <;> cases c <;> cases d <;> simp [OptPerm, optAppend]
  rename_i a b c d
  exact List.Perm.append_left a (by
    simpa [List.append_assoc] using List.Perm.append_right d (List.perm_append_comm (l₁ := b) (l₂ := c)))

/-! ## Moving unconditional patterns -/

def optMatch : Option Pattern → Value → Option Bindings
  | some p, val => matchPat p val
  | none, _ => some []

theorem stripCheck_match (s : List Value) (v : Var) (val : Value) (hv : v.get s = some val) :
    ∀ p : Pattern,
      matchPat p val = optAppend (resolve s (stripCheck v p).1) (optMatch (stripCheck v p).2 val)
  | .var x => by simp [stripCheck, resolve, hv, matchPat, optMatch, optAppend]
  | .discard => by simp [stripCheck, resolve, matchPat, optMatch, optAppend]
  | .assign x p => by
      have ih := stripCheck_match s v val hv p
      simp only [stripCheck, matchPat, ih, resolve, hv]
      cases resolve s (stripCheck v p).1 <;> cases optMatch (stripCheck v p).2 val <;> simp [optAppend]
  | .int _ | .float _ | .string _ | .tuple _ | .variant _ _ | .emptyList | .cons _ _ => by
      simp [stripCheck, resolve, optMatch, optAppend_nil_some]

theorem stripCheck_wt {E : Env} (v : Var) {t : Ty} :
    ∀ {p : Pattern}, PatTy E p t → ∀ {p'}, (stripCheck v p).2 = some p' → PatTy E p' t
  | .assign _ p, .assign hp, _, h => by
      simp only [stripCheck] at h; exact stripCheck_wt v hp h
  | .var _, _, _, h | .discard, _, _, h => by simp [stripCheck] at h
  | .int _, hp, _, h | .float _, hp, _, h | .string _, hp, _, h | .tuple _, hp, _, h
  | .variant _ _, hp, _, h | .emptyList, hp, _, h | .cons _ _, hp, _, h => by
      simp [stripCheck] at h; subst h; exact hp

theorem stripCheck_vars (v : Var) : ∀ (p : Pattern), ∀ xb ∈ (stripCheck v p).1, xb.2 = v
  | .assign x p => by
      intro xb h
      simp only [stripCheck, List.mem_cons] at h
      rcases h with rfl | h
      · rfl
      · exact stripCheck_vars v p xb h
  | .var _ => by simp [stripCheck]
  | .discard | .int _ | .float _ | .string _ | .tuple _ | .variant _ _ | .emptyList | .cons _ _ => by
      simp [stripCheck]

theorem moveChecks_spec {E : Env} (s : List Value) :
    ∀ cs : List Check, (∀ c ∈ cs, CheckWT E s c) →
      OptPerm (checksMatch s cs)
        (optAppend (resolve s (moveChecks cs).1) (checksMatch s (moveChecks cs).2)) ∧
      (∀ c ∈ (moveChecks cs).2, CheckWT E s c) ∧
      (∀ xb ∈ (moveChecks cs).1, ∃ val, xb.2.get s = some val)
  | [], _ => by simp [moveChecks, checksMatch, resolve, optAppend, OptPerm]
  | c :: cs, hwt => by
      obtain ⟨val, hv, hty, hp⟩ := hwt c (by simp)
      obtain ⟨ih₁, ih₂, ih₃⟩ := moveChecks_spec s cs (fun c' h => hwt c' (List.mem_cons_of_mem _ h))
      have hstrip := stripCheck_match s c.var val hv c.pat
      have hvars := stripCheck_vars c.var c.pat
      rw [checksMatch_cons, hv, Option.bind_some, hstrip]
      simp only [moveChecks]
      cases hsc : stripCheck c.var c.pat with
      | mk bs r =>
        rw [hsc] at hstrip hvars
        cases r with
        | some p' =>
            simp only [optMatch]
            refine ⟨?_, ?_, ?_⟩
            · rw [resolve_append, checksMatch_cons]
              simp only [hv, Option.bind_some]
              exact (OptPerm.append (OptPerm.refl _) ih₁).trans (OptPerm.interchange _ _ _ _)
            · intro c' h
              simp only [List.mem_cons] at h
              rcases h with rfl | h
              · exact ⟨val, hv, hty, stripCheck_wt c.var hp (by rw [hsc])⟩
              · exact ih₂ c' h
            · intro xb h
              simp only [List.mem_append] at h
              rcases h with h | h
              · exact ⟨val, by rw [hvars xb h]; exact hv⟩
              · exact ih₃ xb h
        | none =>
            simp only [optMatch]
            refine ⟨?_, ih₂, ?_⟩
            · rw [resolve_append, optAppend_some_nil, optAppend_assoc]
              exact OptPerm.append (OptPerm.refl _) ih₁
            · intro xb h
              simp only [List.mem_append] at h
              rcases h with h | h
              · exact ⟨val, by rw [hvars xb h]; exact hv⟩
              · exact ih₃ xb h

theorem moveUnconditional_spec {E : Env} {s : List Value} {b : Branch} (hwt : BranchWT E s b) :
    BranchEquiv s b (moveUnconditional b) ∧ BranchWT E s (moveUnconditional b) := by
  obtain ⟨h₁, h₂, h₃⟩ := moveChecks_spec s b.checks hwt.checks
  refine ⟨⟨rfl, rfl, ?_⟩, ⟨h₂, ?_⟩⟩
  · rw [Branch.matches_eq, Branch.matches_eq]
    simp only [moveUnconditional, resolve_append, optAppend_assoc]
    exact OptPerm.append (OptPerm.refl _) h₁
  · intro xb h
    simp only [moveUnconditional, List.mem_append] at h
    rcases h with h | h
    · exact hwt.bindings xb h
    · exact h₃ xb h

theorem sim_map_moveUnconditional {E : Env} {s : List Value} :
    ∀ {bs : List Branch}, (∀ b ∈ bs, BranchWT E s b) →
      Sim s bs (bs.map moveUnconditional) ∧ ∀ b ∈ bs.map moveUnconditional, BranchWT E s b
  | [], _ => ⟨.nil, by simp⟩
  | b :: bs, hwt => by
      obtain ⟨he, hw⟩ := moveUnconditional_spec (hwt b (by simp))
      obtain ⟨ih₁, ih₂⟩ := sim_map_moveUnconditional (fun b' h => hwt b' (List.mem_cons_of_mem _ h))
      refine ⟨.keep he ih₁, ?_⟩
      intro b' h
      simp only [List.map_cons, List.mem_cons] at h
      rcases h with rfl | h
      · exact hw
      · exact ih₂ b' h

/-! ## Classifying a branch against the pivot -/

theorem popCheck_spec {v : Var} :
    ∀ {cs : List Check} {p : Pattern} {rest : List Check}, popCheck v cs = some (p, rest) →
      List.Perm cs (⟨v, p⟩ :: rest) ∧ ⟨v, p⟩ ∈ cs ∧ ∀ c ∈ rest, c ∈ cs
  | [], _, _, h => by simp [popCheck] at h
  | c :: cs, p, rest, h => by
      unfold popCheck at h
      by_cases hc : c.var = v
      · simp only [hc, if_true, Option.some.injEq, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl⟩ := h
        have : c = ⟨v, c.pat⟩ := by cases c; simp_all
        rw [← this]
        exact ⟨List.Perm.refl _, by simp, fun c' h => by simp [h]⟩
      · simp only [hc, if_false] at h
        cases hp : popCheck v cs with
        | none => simp [hp] at h
        | some pr =>
            obtain ⟨p', rest'⟩ := pr
            simp only [hp, Option.some.injEq, Prod.mk.injEq] at h
            obtain ⟨rfl, rfl⟩ := h
            obtain ⟨ih₁, ih₂, ih₃⟩ := popCheck_spec hp
            refine ⟨?_, by simp [ih₂], ?_⟩
            · exact (List.Perm.cons c ih₁).trans (List.Perm.swap _ _ _)
            · intro c' h
              simp only [List.mem_cons] at h
              rcases h with rfl | h
              · simp
              · simp [ih₃ c' h]

theorem classify_spec {E : Env} {v : Var} {b b' : Branch} {k : RCheck}
    (h : classify E v b = some (k, b')) :
    ∃ p rest, popCheck v b.checks = some (p, rest) ∧ p.rcheck = some k ∧
      b' = { b with checks := rest ++ subChecks E v k p } := by
  unfold classify at h
  cases hp : popCheck v b.checks with
  | none => simp [hp] at h
  | some pr =>
      obtain ⟨p, rest⟩ := pr
      simp only [hp] at h
      cases hk : p.rcheck with
      | none => simp [hk] at h
      | some k' =>
          simp only [hk, Option.some.injEq, Prod.mk.injEq] at h
          obtain ⟨rfl, rfl⟩ := h
          exact ⟨p, rest, rfl, hk, rfl⟩

theorem classified_equiv {E : Env} {s : List Value} {v : Var} {val : Value} {b b' : Branch}
    {k : RCheck} (hwt : BranchWT E s b) (hc : classify E v b = some (k, b'))
    (hv : v.get s = some val) (hty : HasType E val v.ty) (ht : k.test val = true) :
    BranchEquiv s b b' ∧ BranchWT E s b' := by
  obtain ⟨p, rest, hpop, hk, rfl⟩ := classify_spec hc
  obtain ⟨hperm, hmem, hsub⟩ := popCheck_spec hpop
  obtain ⟨val', hv', _, hp⟩ := hwt.checks _ hmem
  simp only at hv' hp
  rw [hv] at hv'; cases hv'
  refine ⟨⟨rfl, rfl, ?_⟩, ⟨?_, hwt.bindings⟩⟩
  · rw [Branch.matches_eq, Branch.matches_eq]
    refine OptPerm.append (OptPerm.refl _) ?_
    refine (checksMatch_perm s hperm).trans ?_
    rw [checksMatch_cons, checksMatch_append]
    simp only [hv, Option.bind_some]
    rw [subChecks_match hv hty hp hk ht]
    exact OptPerm.append_comm _ _
  · intro c h
    simp only [List.mem_append] at h
    rcases h with h | h
    · exact hwt.checks c (hsub c h)
    · exact subChecks_wt hv hty hp hk ht c h

theorem classified_no_match {E : Env} {s : List Value} {v : Var} {val : Value} {b b' : Branch}
    {k : RCheck} (hc : classify E v b = some (k, b')) (hv : v.get s = some val)
    (ht : k.test val = false) : b.matches s = none := by
  obtain ⟨p, rest, hpop, hk, -⟩ := classify_spec hc
  obtain ⟨hperm, -, -⟩ := popCheck_spec hpop
  have h := checksMatch_perm s hperm
  rw [checksMatch_cons] at h
  simp only [hv, Option.bind_some, matchPat_none_of_test hk ht] at h
  have : checksMatch s b.checks = none := by
    cases hcm : checksMatch s b.checks <;> simp_all [OptPerm, optAppend]
  rw [Branch.matches_eq, this, optAppend_none_right]

/-! ## The branches each choice receives -/

def selectK (E : Env) (v : Var) (k : RCheck) (bs : List Branch) : List Branch :=
  bs.filterMap fun b =>
    match classify E v b with
    | none => some b
    | some (k', b') => if k' = k then some b' else none

def selectFallback (E : Env) (v : Var) (bs : List Branch) : List Branch :=
  bs.filter fun b => (classify E v b).isNone

theorem selectK_append (E : Env) (v : Var) (k : RCheck) (bs cs : List Branch) :
    selectK E v k (bs ++ cs) = selectK E v k bs ++ selectK E v k cs := by
  simp [selectK, List.filterMap_append]

theorem selectFallback_append (E : Env) (v : Var) (bs cs : List Branch) :
    selectFallback E v (bs ++ cs) = selectFallback E v bs ++ selectFallback E v cs := by
  simp [selectFallback, List.filter_append]

theorem selectK_eq_fallback {E : Env} {v : Var} {k : RCheck} :
    ∀ {bs : List Branch}, (∀ b ∈ bs, ∀ b', classify E v b ≠ some (k, b')) →
      selectK E v k bs = selectFallback E v bs
  | [], _ => rfl
  | b :: bs, h => by
      have ih := selectK_eq_fallback (fun b' hb => h b' (List.mem_cons_of_mem _ hb))
      simp only [selectK, selectFallback, List.filterMap_cons, List.filter_cons] at ih ⊢
      cases hc : classify E v b with
      | none => simp [ih]
      | some kb =>
          obtain ⟨k', b'⟩ := kb
          have hne : k' ≠ k := fun he => h b (by simp) b' (by rw [hc, he])
          simp [hne, ih]

structure SplitInv (E : Env) (v : Var) (init : List Choice) (pre : List Branch) (st : Splitter) :
    Prop where
  fallback : st.fallback = selectFallback E v pre
  branches : ∀ ch ∈ st.choices, ch.branches = selectK E v ch.check pre
  covered : ∀ b ∈ pre, ∀ k b', classify E v b = some (k, b') → unreachable v k = false →
    ∃ ch ∈ st.choices, ch.check = k
  ignored : ∀ ch ∈ st.choices, ch.ignored = true →
    ∀ b ∈ pre, ∀ b', classify E v b ≠ some (ch.check, b')
  init : ∀ ch ∈ init, ∃ ch' ∈ st.choices, ch'.check = ch.check
  reachable : ∀ ch ∈ st.choices, unreachable v ch.check = false

theorem SplitInv.step {E : Env} {v : Var} {init : List Choice} {pre : List Branch} {st : Splitter}
    (h : SplitInv E v init pre st) (b : Branch) :
    SplitInv E v init (pre ++ [b]) (st.add E v b) := by
  unfold Splitter.add
  cases hc : classify E v b with
  | none =>
      simp only [Splitter.addFallback]
      refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
      · simp [h.fallback, selectFallback_append, selectFallback, hc]
      · intro ch hch
        simp only [List.mem_map] at hch
        obtain ⟨ch0, hch0, rfl⟩ := hch
        simp [h.branches ch0 hch0, selectK_append, selectK, hc]
      · intro b0 hb0 k b' hcb hu
        simp only [List.mem_append, List.mem_singleton] at hb0
        rcases hb0 with hb0 | rfl
        · obtain ⟨ch, hch, hk⟩ := h.covered b0 hb0 k b' hcb hu
          exact ⟨_, List.mem_map.mpr ⟨ch, hch, rfl⟩, hk⟩
        · rw [hc] at hcb; cases hcb
      · intro ch hch hig b0 hb0 b'
        simp only [List.mem_map] at hch
        obtain ⟨ch0, hch0, rfl⟩ := hch
        simp only [List.mem_append, List.mem_singleton] at hb0
        rcases hb0 with hb0 | rfl
        · exact h.ignored ch0 hch0 hig b0 hb0 b'
        · rw [hc]; simp
      · intro ch hch
        obtain ⟨ch', hch', hk⟩ := h.init ch hch
        exact ⟨_, List.mem_map.mpr ⟨ch', hch', rfl⟩, hk⟩
      · intro ch hch
        simp only [List.mem_map] at hch
        obtain ⟨ch0, hch0, rfl⟩ := hch
        exact h.reachable ch0 hch0
  | some kb =>
      obtain ⟨k, b'⟩ := kb
      by_cases hu : unreachable v k = true
      · simp only [hu, if_true]
        have hne : ∀ ch ∈ st.choices, ch.check ≠ k := fun ch hch he => by
          have := h.reachable ch hch; rw [he, hu] at this; cases this
        refine ⟨?_, ?_, ?_, ?_, h.init, h.reachable⟩
        · simp [h.fallback, selectFallback_append, selectFallback, hc]
        · intro ch hch
          simp [h.branches ch hch, selectK_append, selectK, hc, Ne.symm (hne ch hch)]
        · intro b0 hb0 k0 b0' hcb hu0
          simp only [List.mem_append, List.mem_singleton] at hb0
          rcases hb0 with hb0 | rfl
          · exact h.covered b0 hb0 k0 b0' hcb hu0
          · rw [hc] at hcb; cases hcb; rw [hu] at hu0; cases hu0
        · intro ch hch hig b0 hb0 b0'
          simp only [List.mem_append, List.mem_singleton] at hb0
          rcases hb0 with hb0 | rfl
          · exact h.ignored ch hch hig b0 hb0 b0'
          · rw [hc]; simp [Ne.symm (hne ch hch)]
      · have hu' : unreachable v k = false := by simpa using hu
        simp only [hu', Bool.false_eq_true, if_false, Splitter.addChecked]
        by_cases hany : st.choices.any (·.check = k)
        · simp only [hany, if_true]
          refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
          · simp [h.fallback, selectFallback_append, selectFallback, hc]
          · intro ch hch
            simp only [List.mem_map] at hch
            obtain ⟨ch0, hch0, rfl⟩ := hch
            by_cases hk : ch0.check = k
            · simp [hk, h.branches ch0 hch0, selectK_append, selectK, hc]
            · simp [hk, h.branches ch0 hch0, selectK_append, selectK, hc, Ne.symm hk]
          · intro b0 hb0 k0 b0' hcb hu0
            simp only [List.mem_append, List.mem_singleton] at hb0
            rcases hb0 with hb0 | rfl
            · obtain ⟨ch, hch, hk⟩ := h.covered b0 hb0 k0 b0' hcb hu0
              refine ⟨_, List.mem_map.mpr ⟨ch, hch, rfl⟩, ?_⟩
              split <;> simp [hk]
            · rw [hc] at hcb; cases hcb
              obtain ⟨ch, hch, hk⟩ := List.any_eq_true.mp hany
              refine ⟨_, List.mem_map.mpr ⟨ch, hch, rfl⟩, ?_⟩
              simp at hk; simp [hk]
          · intro ch hch hig b0 hb0 b0'
            simp only [List.mem_map] at hch
            obtain ⟨ch0, hch0, rfl⟩ := hch
            by_cases hk : ch0.check = k
            · simp [hk] at hig
            · simp only [hk, if_false] at hig ⊢
              simp only [List.mem_append, List.mem_singleton] at hb0
              rcases hb0 with hb0 | rfl
              · exact h.ignored ch0 hch0 hig b0 hb0 b0'
              · rw [hc]; simp [Ne.symm hk]
          · intro ch hch
            obtain ⟨ch', hch', hk⟩ := h.init ch hch
            refine ⟨_, List.mem_map.mpr ⟨ch', hch', rfl⟩, ?_⟩
            split <;> simp [hk]
          · intro ch hch
            simp only [List.mem_map] at hch
            obtain ⟨ch0, hch0, rfl⟩ := hch
            split <;> exact h.reachable ch0 hch0
        · simp only [hany, if_false]
          have hnone : ∀ b0 ∈ pre, ∀ b0', classify E v b0 ≠ some (k, b0') := by
            intro b0 hb0 b0' hcb
            obtain ⟨ch, hch, hk⟩ := h.covered b0 hb0 k b0' hcb hu'
            exact hany (List.any_eq_true.mpr ⟨ch, hch, by simp [hk]⟩)
          refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
          · simp [h.fallback, selectFallback_append, selectFallback, hc]
          · intro ch hch
            rcases List.mem_append.mp hch with hch | hch
            rotate_left
            · rw [List.mem_singleton] at hch; subst hch
              simp [h.fallback, selectK_append, selectK_eq_fallback hnone]; simp [selectK, hc]
            · have hk : ch.check ≠ k := fun he =>
                hany (List.any_eq_true.mpr ⟨ch, hch, by simp [he]⟩)
              simp [h.branches ch hch, selectK_append, selectK, hc, Ne.symm hk]
          · intro b0 hb0 k0 b0' hcb hu0
            simp only [List.mem_append, List.mem_singleton] at hb0
            rcases hb0 with hb0 | rfl
            · obtain ⟨ch, hch, hk⟩ := h.covered b0 hb0 k0 b0' hcb hu0
              exact ⟨ch, List.mem_append_left _ hch, hk⟩
            · rw [hc] at hcb; cases hcb
              exact ⟨_, List.mem_append_right _ (List.mem_singleton_self _), rfl⟩
          · intro ch hch hig b0 hb0 b0'
            rcases List.mem_append.mp hch with hch | hch
            rotate_left
            · rw [List.mem_singleton] at hch; subst hch
              simp at hig
            · have hk : ch.check ≠ k := fun he =>
                hany (List.any_eq_true.mpr ⟨ch, hch, by simp [he]⟩)
              simp only [List.mem_append, List.mem_singleton] at hb0
              rcases hb0 with hb0 | rfl
              · exact h.ignored ch hch hig b0 hb0 b0'
              · rw [hc]; simp [Ne.symm hk]
          · intro ch hch
            obtain ⟨ch', hch', hk⟩ := h.init ch hch
            exact ⟨ch', List.mem_append_left _ hch', hk⟩
          · intro ch hch
            rcases List.mem_append.mp hch with hch | hch
            · exact h.reachable ch hch
            · rw [List.mem_singleton] at hch; subst hch; exact hu'

theorem SplitInv.fold {E : Env} {v : Var} {init : List Choice} :
    ∀ (bs : List Branch) {pre : List Branch} {st : Splitter}, SplitInv E v init pre st →
      SplitInv E v init (pre ++ bs) (bs.foldl (Splitter.add E v) st)
  | [], _, _, h => by simpa using h
  | b :: bs, pre, st, h => by
      have := SplitInv.fold bs (h.step b)
      simpa [List.append_assoc] using this

theorem split_inv (E : Env) (v : Var) (init : List Choice) (hinit : ∀ ch ∈ init, ch.branches = [])
    (hreach : ∀ ch ∈ init, unreachable v ch.check = false)
    (bs : List Branch) : SplitInv E v init bs (split E v init bs) := by
  have h0 : SplitInv E v init [] ⟨init, []⟩ :=
    ⟨rfl, fun ch hch => by simp [hinit ch hch, selectK], by simp, by simp,
      fun ch hch => ⟨ch, hch, rfl⟩, hreach⟩
  simpa using SplitInv.fold bs h0

/-! ## What each choice and the fallback mean -/

theorem sim_selectK {E : Env} {s : List Value} {v : Var} {val : Value} {k : RCheck}
    (hv : v.get s = some val) (hty : HasType E val v.ty) (ht : k.test val = true) :
    ∀ {bs : List Branch}, (∀ b ∈ bs, BranchWT E s b) →
      Sim s bs (selectK E v k bs) ∧ ∀ b ∈ selectK E v k bs, BranchWT E s b
  | [], _ => ⟨.nil, by simp [selectK]⟩
  | b :: bs, hwt => by
      obtain ⟨ih₁, ih₂⟩ := sim_selectK hv hty ht (fun b' h => hwt b' (List.mem_cons_of_mem _ h))
      have hb := hwt b (by simp)
      have hsel : selectK E v k (b :: bs) =
          (match classify E v b with
            | none => some b
            | some (k', b') => if k' = k then some b' else none).toList ++ selectK E v k bs := by
        simp only [selectK, List.filterMap_cons]
        split <;> simp_all
      rw [hsel]
      cases hc : classify E v b with
      | none =>
          refine ⟨.keep (BranchEquiv.refl s b) ih₁, ?_⟩
          intro b' h
          simp only [Option.toList, List.singleton_append, List.mem_cons] at h
          rcases h with rfl | h
          · exact hb
          · exact ih₂ b' h
      | some kb =>
          obtain ⟨k', b'⟩ := kb
          by_cases hk : k' = k
          · subst hk
            obtain ⟨he, hw⟩ := classified_equiv hb hc hv hty ht
            refine ⟨by simpa using Sim.keep he ih₁, ?_⟩
            intro b'' h
            simp only [if_true, Option.toList, List.singleton_append, List.mem_cons] at h
            rcases h with rfl | h
            · exact hw
            · exact ih₂ b'' h
          · have ht' : k'.test val = false := by
              cases h' : k'.test val
              · rfl
              · exact absurd (test_unique h' ht) hk
            refine ⟨by simpa [hk] using Sim.drop (classified_no_match hc hv ht') ih₁, ?_⟩
            simpa [hk] using ih₂

theorem sim_selectFallback {E : Env} {s : List Value} {v : Var} {val : Value}
    (hv : v.get s = some val) :
    ∀ {bs : List Branch}, (∀ b ∈ bs, ∀ k b', classify E v b = some (k, b') → k.test val = false) →
      Sim s bs (selectFallback E v bs)
  | [], _ => .nil
  | b :: bs, h => by
      have ih := sim_selectFallback hv (fun b' hb => h b' (List.mem_cons_of_mem _ hb))
      simp only [selectFallback, List.filter_cons]
      cases hc : classify E v b with
      | none => simpa [selectFallback] using Sim.keep (BranchEquiv.refl s b) ih
      | some kb =>
          obtain ⟨k, b'⟩ := kb
          simpa [selectFallback] using Sim.drop (classified_no_match hc hv (h b (by simp) k b' hc)) ih

theorem selectFallback_wt {E : Env} {s : List Value} {v : Var} {bs : List Branch}
    (hwt : ∀ b ∈ bs, BranchWT E s b) : ∀ b ∈ selectFallback E v bs, BranchWT E s b := by
  intro b h
  simp only [selectFallback, List.mem_filter] at h
  exact hwt b h.1

end Gleam.Case
