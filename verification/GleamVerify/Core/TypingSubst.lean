import GleamVerify.Core.Typing

namespace Gleam.Core

mutual
theorem patTy_subst (S : Sig) (σ : Nat → Ty) : ∀ (p : Pat) (τ : Ty) (Δ : List Ty),
    patTy S p τ = some Δ → patTy S p (τ.subst σ) = some (Δ.map (Ty.subst σ))
  | .discard, τ, Δ, h => by
    simp only [patTy] at h ⊢
    cases h
    rfl
  | .var, τ, Δ, h => by
    simp only [patTy] at h ⊢
    cases h
    rfl
  | .lit l, τ, Δ, h => by
    simp only [patTy] at h
    split at h
    · rename_i hl
      cases h
      have := Lit.hasTy_eq hl
      subst this
      rw [Lit.ty_subst]
      simp [patTy, hl]
    · cases h
  | .strPrefix _, τ, Δ, h => by
    cases τ <;> simp [patTy] at h
    cases h
    rfl
  | .tuple ps, τ, Δ, h => by
    cases τ <;> simp [patTy] at h
    simp only [Ty.subst_tuple, patTy]
    exact patTys_subst S σ ps _ Δ h
  | .ctor n k ps, τ, Δ, h => by
    cases τ <;> simp [patTy] at h
    rename_i m args
    obtain ⟨rfl, h⟩ := h
    simp only [Ty.subst_named, patTy]
    revert h
    cases variantFields S n k with
    | none => intro h; cases h
    | some fts =>
      intro h
      have := patTys_subst S σ ps _ Δ h
      rw [Ty.map_subst_inst] at this
      exact this
  | .listNil, τ, Δ, h => by
    cases τ <;> simp [patTy] at h
    cases h
    rfl
  | .listCons hp tp, τ, Δ, h => by
    cases τ <;> simp [patTy] at h
    rename_i a
    simp only [Ty.subst_list, patTy]
    revert h
    cases h1 : patTy S hp a with
    | none => intro h; cases h
    | some d1 =>
      cases h2 : patTy S tp (.list a) with
      | none => intro h; cases h
      | some d2 =>
        intro h
        cases h
        have e1 := patTy_subst S σ hp a d1 h1
        have e2 := patTy_subst S σ tp (.list a) d2 h2
        simp only [Ty.subst_list] at e2
        rw [e1, e2]
        simp
  | .as_ p, τ, Δ, h => by
    simp only [patTy] at h ⊢
    revert h
    cases h1 : patTy S p τ with
    | none => intro h; cases h
    | some d =>
      intro h
      cases h
      rw [patTy_subst S σ p τ d h1]
      simp

theorem patTys_subst (S : Sig) (σ : Nat → Ty) : ∀ (ps : List Pat) (ts : List Ty) (Δ : List Ty),
    patTys S ps ts = some Δ → patTys S ps (ts.map (Ty.subst σ)) = some (Δ.map (Ty.subst σ))
  | [], [], Δ, h => by
    simp only [patTys] at h
    cases h
    rfl
  | p :: ps, t :: ts, Δ, h => by
    simp only [patTys, List.map_cons] at h ⊢
    revert h
    cases h1 : patTy S p t with
    | none => intro h; cases h
    | some d1 =>
      cases h2 : patTys S ps ts with
      | none => intro h; cases h
      | some d2 =>
        intro h
        cases h
        rw [patTy_subst S σ p t d1 h1, patTys_subst S σ ps ts d2 h2]
        simp
  | [], _ :: _, Δ, h | _ :: _, [], Δ, h => by simp [patTys] at h
end

theorem patTy_subst_of_isSome {S : Sig} {p : Pat} {τ : Ty} (σ : Nat → Ty)
    (h : (patTy S p τ).isSome) {Δ' : List Ty} (h' : patTy S p (τ.subst σ) = some Δ') :
    ∃ Δ, patTy S p τ = some Δ ∧ Δ' = Δ.map (Ty.subst σ) := by
  obtain ⟨Δ, hΔ⟩ := Option.isSome_iff_exists.mp h
  refine ⟨Δ, hΔ, ?_⟩
  rw [patTy_subst S σ p τ Δ hΔ] at h'
  cases h'
  rfl

theorem binopSig_closed (σ : Nat → Ty) {op : BinOp} {t₁ t₂ r : Ty}
    (h : binopSig op = some (t₁, t₂, r)) :
    t₁.subst σ = t₁ ∧ t₂.subst σ = t₂ ∧ r.subst σ = r := by
  cases op <;> simp [binopSig] at h <;> obtain ⟨rfl, rfl, rfl⟩ := h <;> simp

/-- The type substitution lemma: a derivation stays valid when every type in
it is instantiated by `σ`. This is what lets a generic top-level function be
used at any instance. -/
theorem HasTy.subst {S : Sig} {Γ : List Ty} {e : Expr} {τ : Ty} (σ : Nat → Ty)
    (h : HasTy S Γ e τ) : HasTy S (Γ.map (Ty.subst σ)) e (τ.subst σ) := by
  induction h with
  | lit => rw [Lit.ty_subst]; exact .lit
  | var h => exact .var (by simp [List.getElem?_map, h])
  | @global Γ f as r σ' hf =>
    have := HasTy.global (S := S) (Γ := Γ.map (Ty.subst σ)) (fun i => (σ' i).subst σ) hf
    simpa only [Ty.subst_fn, Ty.substList_comp, Ty.subst_comp] using this
  | lam hk _ ih =>
    rw [Ty.subst_fn]
    refine .lam (by simpa using hk) ?_
    simpa [List.map_append] using ih
  | call _ hlen _ ihf ihargs =>
    rw [Ty.subst_fn] at ihf
    refine .call ihf (by simpa using hlen) ?_
    intro i e t he ht
    simp only [List.getElem?_map, Option.map_eq_some_iff] at ht
    obtain ⟨t0, ht0, rfl⟩ := ht
    exact ihargs i e t0 he ht0
  | let_ _ hirr hp _ ihe ihb =>
    refine .let_ ihe (hirr.subst σ) (patTy_subst S σ _ _ _ hp) ?_
    simpa [List.map_append] using ihb
  | letAssert _ hp _ ihe ihb =>
    refine .letAssert ihe (patTy_subst S σ _ _ _ hp) ?_
    simpa [List.map_append] using ihb
  | tuple hlen _ ih =>
    simp only [Ty.subst_tuple]
    refine .tuple (by simpa using hlen) ?_
    intro i e t he ht
    simp only [List.getElem?_map, Option.map_eq_some_iff] at ht
    obtain ⟨t0, ht0, rfl⟩ := ht
    exact ih i e t0 he ht0
  | tupleIndex _ hi ih =>
    simp only [Ty.subst_tuple] at ih
    exact .tupleIndex ih (by simp [List.getElem?_map, hi])
  | listNil => exact .listNil
  | listCons _ _ ihh iht => exact .listCons ihh iht
  | construct hv hlen _ ih =>
    simp only [Ty.subst_named]
    refine .construct hv hlen ?_
    intro i e t he ht
    rw [← Ty.subst_inst]
    exact ih i e t he ht
  | field _ htd hf ih =>
    rw [Ty.subst_inst]
    simp only [Ty.subst_named] at ih
    exact .field ih htd hf
  | binop hop _ _ iha ihb =>
    obtain ⟨h1, h2, h3⟩ := binopSig_closed σ hop
    rw [h1] at iha
    rw [h2] at ihb
    rw [h3]
    exact .binop hop iha ihb
  | eqop hop _ _ iha ihb => exact .eqop hop iha ihb
  | negInt _ ih => exact .negInt ih
  | negBool _ ih => exact .negBool ih
  | case_ _ hex hsome _ _ ihs ihg ihb =>
    refine .case_ ihs (hex.subst σ) ?_ ?_ ?_
    · intro c hc p hp
      obtain ⟨Δ, hΔ⟩ := Option.isSome_iff_exists.mp (hsome c hc p hp)
      rw [patTy_subst S σ _ _ _ hΔ]
      rfl
    · intro c hc p hp Δ' hΔ' g hg
      obtain ⟨Δ, hΔ, rfl⟩ := patTy_subst_of_isSome σ (hsome c hc p hp) hΔ'
      simpa [List.map_append] using ihg c hc p hp Δ hΔ g hg
    · intro c hc p hp Δ' hΔ'
      obtain ⟨Δ, hΔ, rfl⟩ := patTy_subst_of_isSome σ (hsome c hc p hp) hΔ'
      simpa [List.map_append] using ihb c hc p hp Δ hΔ
  | panic_ _ ih => exact .panic_ ih
  | todo_ _ ih => exact .todo_ ih
  | assert_ _ _ ihc ihb => exact .assert_ ihc ihb
  | echo _ ih => exact .echo ih

end Gleam.Core
