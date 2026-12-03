import GleamVerify.Core.Typing

namespace Gleam.Core

variable {S : Sig}

theorem ValTys.length : ∀ {vs : List Val} {ts : List Ty}, ValTys S vs ts → vs.length = ts.length
  | [], [], _ => rfl
  | _ :: _, _ :: _, h => by
    simp only [ValTys] at h
    simp [ValTys.length h.2]
  | [], _ :: _, h | _ :: _, [], h => by simp [ValTys] at h

theorem ValTys.append : ∀ {as : List Val} {cs : List Ty} {bs : List Val} {ds : List Ty},
    ValTys S as cs → ValTys S bs ds → ValTys S (as ++ bs) (cs ++ ds)
  | [], [], _, _, _, h => h
  | _ :: _, _ :: _, _, _, h, h' => by
    simp only [ValTys, List.cons_append] at h ⊢
    exact ⟨h.1, ValTys.append h.2 h'⟩
  | [], _ :: _, _, _, h, _ | _ :: _, [], _, _, h, _ => by simp [ValTys] at h

theorem ValTys.get : ∀ {vs : List Val} {ts : List Ty} {i : Nat} {t : Ty},
    ValTys S vs ts → ts[i]? = some t → ∃ v, vs[i]? = some v ∧ ValTy S v t
  | [], [], _, _, _, ht => by simp at ht
  | v :: vs, t' :: ts, i, t, h, ht => by
    simp only [ValTys] at h
    cases i with
    | zero =>
      simp at ht
      subst ht
      exact ⟨v, rfl, h.1⟩
    | succ i =>
      simp at ht
      obtain ⟨w, hw, hwt⟩ := ValTys.get h.2 ht
      exact ⟨w, by simpa using hw, hwt⟩
  | [], _ :: _, _, _, h, _ | _ :: _, [], _, _, h, _ => by simp [ValTys] at h

mutual
theorem ValTy.shape : ∀ (v : Val) (τ : Ty), ValTy S v τ → ShapeTy S v τ
  | .int _, τ, h | .float _, τ, h | .str _, τ, h | .nil, τ, h | .bool _, τ, h => by
    cases τ <;> simp_all [ValTy, ShapeTy]
  | .tuple vs, τ, h => by
    cases τ <;> simp [ValTy, ShapeTy] at h ⊢
    exact ValTys.shape vs _ h
  | .list vs, τ, h => by
    cases τ <;> simp [ValTy, ShapeTy] at h ⊢
    exact ValTyAll.shape vs _ h
  | .ctor k vs, τ, h => by
    cases τ <;> simp [ValTy, ShapeTy] at h ⊢
    obtain ⟨fts, hf, hs⟩ := h
    exact ⟨fts, hf, ValTys.shape vs _ hs⟩
  | .closure _ _ _, τ, h => by
    cases τ <;> simp [ValTy, ShapeTy] at h ⊢

theorem ValTys.shape : ∀ (vs : List Val) (ts : List Ty), ValTys S vs ts → ShapeTys S vs ts
  | [], [], _ => by simp [ShapeTys]
  | v :: vs, t :: ts, h => by
    simp only [ValTys, ShapeTys] at h ⊢
    exact ⟨ValTy.shape v t h.1, ValTys.shape vs ts h.2⟩
  | [], _ :: _, h | _ :: _, [], h => by simp [ValTys] at h

theorem ValTyAll.shape : ∀ (vs : List Val) (t : Ty), ValTyAll S vs t → ShapeTyAll S vs t
  | [], _, _ => by simp [ShapeTyAll]
  | v :: vs, t, h => by
    simp only [ValTyAll, ShapeTyAll] at h ⊢
    exact ⟨ValTy.shape v t h.1, ValTyAll.shape vs t h.2⟩
end

mutual
/-- Matching a typed value against a typed pattern binds values of the types
the pattern's typing lists. -/
theorem matchPat_typed : ∀ (p : Pat) (τ : Ty) (Δ : List Ty) (v : Val) (bs : List Val),
    patTy S p τ = some Δ → ValTy S v τ → matchPat p v = some bs → ValTys S bs Δ
  | .discard, τ, Δ, v, bs, hp, _, hm => by
    simp only [patTy, matchPat] at hp hm
    cases hp
    cases hm
    simp [ValTys]
  | .var, τ, Δ, v, bs, hp, hv, hm => by
    simp only [patTy, matchPat] at hp hm
    cases hp
    cases hm
    simp [ValTys, hv]
  | .lit l, τ, Δ, v, bs, hp, _, hm => by
    simp only [patTy, matchPat] at hp hm
    split at hp
    · split at hm
      · cases hp
        cases hm
        simp [ValTys]
      · cases hm
    · cases hp
  | .strPrefix pre, τ, Δ, v, bs, hp, hv, hm => by
    cases τ <;> simp [patTy] at hp
    cases v <;> simp [ValTy] at hv
    simp only [matchPat, Option.map_eq_some_iff] at hm
    obtain ⟨rest, _, rfl⟩ := hm
    subst hp
    simp [ValTys, ValTy]
  | .tuple ps, τ, Δ, v, bs, hp, hv, hm => by
    cases τ <;> simp [patTy] at hp
    cases v <;> simp [ValTy] at hv
    simp only [matchPat] at hm
    exact matchPats_typed ps _ Δ _ bs hp hv hm
  | .ctor n k ps, τ, Δ, v, bs, hp, hv, hm => by
    cases τ <;> simp [patTy] at hp
    obtain ⟨rfl, hp⟩ := hp
    cases v <;> simp [ValTy] at hv
    rename_i args k' vs
    obtain ⟨fts', hf', hvs⟩ := hv
    simp only [matchPat] at hm
    split at hm
    · rename_i hk
      subst hk
      rw [hf'] at hp
      exact matchPats_typed ps _ Δ vs bs hp hvs hm
    · cases hm
  | .listNil, τ, Δ, v, bs, hp, hv, hm => by
    cases τ <;> simp [patTy] at hp
    subst hp
    cases v <;> try simp [matchPat] at hm
    rename_i vs
    cases vs <;> simp [matchPat] at hm
    subst hm
    simp [ValTys]
  | .listCons hp' tp, τ, Δ, v, bs, hp, hv, hm => by
    cases τ <;> simp [patTy] at hp
    rename_i a
    cases v <;> simp [ValTy] at hv
    rename_i vs
    cases vs with
    | nil => simp [matchPat] at hm
    | cons w ws =>
      simp only [ValTyAll] at hv
      revert hp hm
      simp only [matchPat]
      cases h1 : patTy S hp' a with
      | none => intro hp; cases hp
      | some d1 =>
        cases h2 : patTy S tp (.list a) with
        | none => intro hp; cases hp
        | some d2 =>
          cases m1 : matchPat hp' w with
          | none => intro _ hm; cases hm
          | some b1 =>
            cases m2 : matchPat tp (.list ws) with
            | none => intro _ hm; cases hm
            | some b2 =>
              intro hp hm
              cases hp
              cases hm
              refine ValTys.append (matchPat_typed hp' a d1 w b1 h1 hv.1 m1) ?_
              exact matchPat_typed tp (.list a) d2 (.list ws) b2 h2 (by simpa [ValTy] using hv.2) m2
  | .as_ p, τ, Δ, v, bs, hp, hv, hm => by
    simp only [patTy, matchPat, Option.map_eq_some_iff] at hp hm
    obtain ⟨d, hd, rfl⟩ := hp
    obtain ⟨b, hb, rfl⟩ := hm
    exact ValTys.append (matchPat_typed p τ d v b hd hv hb) (by simp [ValTys, hv])

theorem matchPats_typed : ∀ (ps : List Pat) (ts : List Ty) (Δ : List Ty) (vs : List Val) (bs : List Val),
    patTys S ps ts = some Δ → ValTys S vs ts → matchPats ps vs = some bs → ValTys S bs Δ
  | [], [], Δ, [], bs, hp, _, hm => by
    simp only [patTys, matchPats] at hp hm
    cases hp
    cases hm
    simp [ValTys]
  | p :: ps, t :: ts, Δ, v :: vs, bs, hp, hv, hm => by
    simp only [ValTys] at hv
    revert hp hm
    simp only [patTys, matchPats]
    cases h1 : patTy S p t with
    | none => intro hp; cases hp
    | some d1 =>
      cases h2 : patTys S ps ts with
      | none => intro hp; cases hp
      | some d2 =>
        cases m1 : matchPat p v with
        | none => intro _ hm; cases hm
        | some b1 =>
          cases m2 : matchPats ps vs with
          | none => intro _ hm; cases hm
          | some b2 =>
            intro hp hm
            cases hp
            cases hm
            exact ValTys.append (matchPat_typed p t d1 v b1 h1 hv.1 m1)
              (matchPats_typed ps ts d2 vs b2 h2 hv.2 m2)
  | [], _ :: _, _, _, _, hp, _, _ | _ :: _, [], _, _, _, hp, _, _ => by simp [patTys] at hp
  | [], [], _, _ :: _, _, _, hv, _ | _ :: _, _ :: _, _, [], _, _, hv, _ => by simp [ValTys] at hv
end

end Gleam.Core
