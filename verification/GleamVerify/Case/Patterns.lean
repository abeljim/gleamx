import GleamVerify.Case.Sim

/-!
# Facts about patterns, checks and paths
-/

namespace Gleam.Case

theorem matchPats_cons (p : Pattern) (ps : List Pattern) (v : Value) (vs : List Value) :
    matchPats (p :: ps) (v :: vs) = optAppend (matchPat p v) (matchPats ps vs) := by
  simp only [matchPats]
  cases matchPat p v <;> cases matchPats ps vs <;> rfl

theorem matchPats_nil_cons (v : Value) (vs : List Value) : matchPats [] (v :: vs) = none := by
  simp [matchPats]

theorem matchPats_cons_nil (p : Pattern) (ps : List Pattern) : matchPats (p :: ps) [] = none := by
  simp [matchPats]

theorem matchPats_length {ps : List Pattern} {vs : List Value} {b : Bindings}
    (h : matchPats ps vs = some b) : ps.length = vs.length := by
  induction ps generalizing vs b with
  | nil => cases vs <;> simp_all [matchPats]
  | cons p ps ih =>
      cases vs with
      | nil => simp [matchPats] at h
      | cons v vs =>
          rw [matchPats_cons] at h
          cases hp : matchPat p v <;> cases hps : matchPats ps vs <;> simp_all [optAppend]
          exact ih hps

theorem getPath_append (w : Value) (p : List Nat) (i : Nat) :
    getPath w (p ++ [i]) = (getPath w p).bind (·.child i) := by
  induction p generalizing w with
  | nil => simp [getPath]; cases w.child i <;> rfl
  | cons j p ih =>
      simp only [List.cons_append, getPath]
      cases w.child j <;> simp [ih]

theorem Var.get_child (s : List Value) (v : Var) (i : Nat) (t : Ty) :
    (v.child i t).get s = (v.get s).bind (·.child i) := by
  simp only [Var.get, Var.child]
  cases s[v.subject]? <;> simp [getPath_append]

theorem resolve_append (s : List Value) (a b : List (Name × Var)) :
    resolve s (a ++ b) = optAppend (resolve s a) (resolve s b) := by
  induction a with
  | nil => simp [resolve, optAppend_nil_some]
  | cons x a ih =>
      obtain ⟨n, v⟩ := x
      simp only [List.cons_append, resolve, ih]
      cases v.get s <;> cases resolve s a <;> cases resolve s b <;> simp [optAppend]

theorem HasTypes.length {E : Env} : ∀ {vs : List Value} {ts : List Ty}, HasTypes E vs ts →
    vs.length = ts.length
  | _, _, .nil => rfl
  | _, _, .cons _ h => by simp [HasTypes.length h]

theorem PatTys.length {E : Env} : ∀ {ps : List Pattern} {ts : List Ty}, PatTys E ps ts →
    ps.length = ts.length
  | _, _, .nil => rfl
  | _, _, .cons _ h => by simp [PatTys.length h]

/-! ## Runtime checks -/

/-- A value a pattern matches passes the pattern's runtime check. -/
theorem rcheck_test {p : Pattern} {val : Value} {b : Bindings} {k : RCheck}
    (hm : matchPat p val = some b) (hk : p.rcheck = some k) : k.test val = true := by
  cases p <;> simp [Pattern.rcheck] at hk <;> subst hk <;> cases val <;>
    simp_all [matchPat, RCheck.test]
  · exact (matchPats_length hm).symm

/-- No value passes two different runtime checks. -/
theorem test_unique {k k' : RCheck} {val : Value} (h : k.test val = true) (h' : k'.test val = true) :
    k = k' := by
  cases k <;> cases k' <;> cases val <;> simp_all [RCheck.test]

/-- A value that fails a pattern's runtime check does not match the pattern. -/
theorem matchPat_none_of_test {p : Pattern} {val : Value} {k : RCheck}
    (hk : p.rcheck = some k) (ht : k.test val = false) : matchPat p val = none := by
  cases hm : matchPat p val with
  | none => rfl
  | some b => rw [rcheck_test hm hk] at ht; cases ht

/-! ## Checks on fields -/

theorem mkChecks_match (s : List Value) (v : Var) (val : Value) (hv : v.get s = some val) :
    ∀ (ws : List Value) (ts : List Ty) (ps : List Pattern) (i : Nat),
      ps.length = ws.length → ts.length = ws.length →
      (∀ j (h : j < ws.length), val.child (i + j) = some ws[j]) →
      checksMatch s (mkChecks v i ts ps) = matchPats ps ws
  | [], [], [], _, _, _, _ => by simp [mkChecks, checksMatch, matchPats]
  | w :: ws, t :: ts, p :: ps, i, hp, ht, hc => by
      simp only [mkChecks, checksMatch_cons, matchPats_cons]
      have h0 := hc 0 (by simp)
      simp only [Nat.add_zero, List.getElem_cons_zero] at h0
      rw [Var.get_child, hv]
      simp only [Option.bind_some, h0]
      congr 1
      exact mkChecks_match s v val hv ws ts ps (i + 1) (by simpa using hp) (by simpa using ht)
        (fun j h => by
          have := hc (j + 1) (by simp; omega)
          simpa [Nat.add_assoc, Nat.add_comm 1 j] using this)
  | [], _ :: _, _, _, _, h, _ | [], _, _ :: _, _, h, _, _ => by simp at h
  | _ :: _, [], _, _, _, h, _ | _ :: _, _, [], _, h, _, _ => by simp at h

/-- Once the value of `v` is known to pass `k`, the checks on its fields mean
exactly what the pattern `p` meant. -/
theorem subChecks_match {E : Env} {s : List Value} {v : Var} {val : Value} {p : Pattern}
    {k : RCheck} (hv : v.get s = some val) (hty : HasType E val v.ty) (hp : PatTy E p v.ty)
    (hk : p.rcheck = some k) (ht : k.test val = true) :
    checksMatch s (subChecks E v k p) = matchPat p val := by
  unfold subChecks
  generalize hT : v.ty = T at hty hp
  cases hp with
  | discard | var | assign => simp [Pattern.rcheck] at hk
  | int n =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty; simp_all [RCheck.test, fieldTypes, Pattern.subPatterns, mkChecks, checksMatch, matchPat]
  | float f =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty; simp_all [RCheck.test, fieldTypes, Pattern.subPatterns, mkChecks, checksMatch, matchPat]
  | string str =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty; simp_all [RCheck.test, fieldTypes, Pattern.subPatterns, mkChecks, checksMatch, matchPat]
  | emptyList t =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty <;> simp_all [RCheck.test, fieldTypes, Pattern.subPatterns, mkChecks, checksMatch, matchPat]
  | @tuple ps ts hps =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty with
      | @tuple vs _ hvs =>
          simp only [fieldTypes, Pattern.subPatterns, matchPat]
          exact mkChecks_match s v _ hv vs ts ps 0 (by rw [hps.length, hvs.length])
            (hvs.length.symm) (fun j h => by simp [Value.child])
  | @variant n i fs ps hfs hps =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty with
      | @variant _ j fs' vs hfs' hvs =>
          simp [RCheck.test] at ht; subst ht
          rw [hfs] at hfs'; cases hfs'
          simp only [fieldTypes, hfs, Option.getD_some, Pattern.subPatterns, matchPat, if_true]
          exact mkChecks_match s v _ hv vs fs ps 0 (by rw [hps.length, hvs.length])
            (hvs.length.symm) (fun j h => by simp [Value.child])
  | @variantInferred n i j fs ps hfs hps =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty with
      | @inferred _ _ fs' vs hfs' hvs =>
          simp [RCheck.test] at ht; subst ht
          rw [hfs] at hfs'; cases hfs'
          simp only [fieldTypes, hfs, Option.getD_some, Pattern.subPatterns, matchPat, if_true]
          exact mkChecks_match s v _ hv vs fs ps 0 (by rw [hps.length, hvs.length])
            (hvs.length.symm) (fun j h => by simp [Value.child])
  | @cons p q t _ _ =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty with
      | nil => simp [RCheck.test] at ht
      | @cons h tl _ _ _ =>
          simp only [fieldTypes, Pattern.subPatterns, mkChecks, checksMatch_cons, Var.get_child, hv,
            Option.bind_some, Value.child, checksMatch, matchPat]
          cases matchPat p h <;> cases matchPat q tl <;> simp [optAppend]

/-- A well-typed check: its variable has a value of its type, and its pattern
fits that type. -/
def CheckWT (E : Env) (s : List Value) (c : Check) : Prop :=
  ∃ val, c.var.get s = some val ∧ HasType E val c.var.ty ∧ PatTy E c.pat c.var.ty

theorem mkChecks_wt {E : Env} (s : List Value) (v : Var) (val : Value) (hv : v.get s = some val) :
    ∀ (ws : List Value) (ts : List Ty) (ps : List Pattern) (i : Nat),
      HasTypes E ws ts → PatTys E ps ts →
      (∀ j (h : j < ws.length), val.child (i + j) = some ws[j]) →
      ∀ c ∈ mkChecks v i ts ps, CheckWT E s c
  | [], _, _, _, .nil, _, _ => by simp [mkChecks]
  | w :: ws, t :: ts, p :: ps, i, .cons hw hws, .cons hp hps, hc => by
      intro c hcm
      simp only [mkChecks, List.mem_cons] at hcm
      rcases hcm with rfl | hcm
      · have h0 := hc 0 (by simp)
        simp only [Nat.add_zero, List.getElem_cons_zero] at h0
        exact ⟨w, by rw [Var.get_child, hv]; simpa using h0, hw, hp⟩
      · exact mkChecks_wt s v val hv ws ts ps (i + 1) hws hps
          (fun j h => by
            have := hc (j + 1) (by simp; omega)
            simpa [Nat.add_assoc, Nat.add_comm 1 j] using this) c hcm
  | _ :: _, _, [], _, .cons _ _, h, _ => nomatch h

theorem subChecks_wt {E : Env} {s : List Value} {v : Var} {val : Value} {p : Pattern}
    {k : RCheck} (hv : v.get s = some val) (hty : HasType E val v.ty) (hp : PatTy E p v.ty)
    (hk : p.rcheck = some k) (ht : k.test val = true) :
    ∀ c ∈ subChecks E v k p, CheckWT E s c := by
  unfold subChecks
  generalize hT : v.ty = T at hty hp
  cases hp with
  | discard | var | assign => simp [Pattern.rcheck] at hk
  | int | float | string | emptyList =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty <;> simp [fieldTypes, Pattern.subPatterns, mkChecks]
  | @tuple ps ts hps =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty with
      | @tuple vs _ hvs =>
          exact mkChecks_wt s v _ hv vs ts ps 0 hvs hps (fun j h => by simp [Value.child])
  | @variant n i fs ps hfs hps =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty with
      | @variant _ j fs' vs hfs' hvs =>
          simp [RCheck.test] at ht; subst ht
          rw [hfs] at hfs'; cases hfs'
          simp only [fieldTypes, hfs, Option.getD_some, Pattern.subPatterns]
          exact mkChecks_wt s v _ hv vs fs ps 0 hvs hps (fun j h => by simp [Value.child])
  | @variantInferred n i j fs ps hfs hps =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty with
      | @inferred _ _ fs' vs hfs' hvs =>
          simp [RCheck.test] at ht; subst ht
          rw [hfs] at hfs'; cases hfs'
          simp only [fieldTypes, hfs, Option.getD_some, Pattern.subPatterns]
          exact mkChecks_wt s v _ hv vs fs ps 0 hvs hps (fun j h => by simp [Value.child])
  | @cons p q t hp hq =>
      simp [Pattern.rcheck] at hk; subst hk
      cases hty with
      | nil => simp [RCheck.test] at ht
      | @cons h tl _ hh htl =>
          simp only [fieldTypes, Pattern.subPatterns]
          exact mkChecks_wt s v _ hv [h, tl] [t, .list t] [p, q] 0 (.cons hh (.cons htl .nil))
            (.cons hp (.cons hq .nil))
            (fun j hj => by
              match j, hj with
              | 0, _ => rfl
              | 1, _ => rfl)

/-- A value of a type with finitely many shapes passes one of the checks
known in advance for that type. -/
theorem initialChoices_cover {E : Env} {ty : Ty} {init : List Choice} {val : Value}
    (hi : initialChoices E ty = some init) (hty : HasType E val ty) :
    ∃ ch ∈ init, ch.check.test val = true := by
  cases ty <;> simp [initialChoices] at hi <;> cases hty
  case tuple.tuple ts vs hvs =>
      subst hi
      simp [RCheck.test, hvs.length]
  case list.nil => subst hi; simp [RCheck.test]
  case list.cons => subst hi; simp [RCheck.test]
  case inferred.inferred =>
      subst hi
      simp [RCheck.test]
  case named.variant n i fs vs _ hfs =>
      subst hi
      have hlt : i < (E.constructors n).length := by
        rcases List.getElem?_eq_some_iff.mp hfs with ⟨h, _⟩; exact h
      exact ⟨⟨.variant i, true, []⟩, List.mem_map.mpr ⟨i, List.mem_range.mpr hlt, rfl⟩,
        by simp [RCheck.test]⟩

end Gleam.Case
