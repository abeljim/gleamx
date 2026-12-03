import GleamVerify.Core.Subst

namespace Gleam.Core

mutual
/-- The values a pattern can tell apart at a type: like value typing, but any
closure inhabits any function type and any value inhabits a type variable.
Exhaustiveness is stated over this relation. -/
def ShapeTy (S : Sig) : Val → Ty → Prop
  | _, .tvar _ => True
  | .int _, .int => True
  | .float _, .float => True
  | .str _, .string => True
  | .nil, .nil => True
  | .bool _, .bool => True
  | .tuple vs, .tuple ts => ShapeTys S vs ts
  | .list vs, .list t => ShapeTyAll S vs t
  | .ctor k vs, .named n args =>
    ∃ fts, variantFields S n k = some fts ∧ ShapeTys S vs (fts.map (Ty.subst (inst args)))
  | .closure _ _ _, .fn _ _ => True
  | _, _ => False

def ShapeTys (S : Sig) : List Val → List Ty → Prop
  | [], [] => True
  | v :: vs, t :: ts => ShapeTy S v t ∧ ShapeTys S vs ts
  | _, _ => False

def ShapeTyAll (S : Sig) : List Val → Ty → Prop
  | [], _ => True
  | v :: vs, t => ShapeTy S v t ∧ ShapeTyAll S vs t
end

mutual
/-- Shapes are closed upward along instantiation: a value of shape `τ[σ]` has
shape `τ`. -/
theorem ShapeTy.unsubst (S : Sig) (σ : Nat → Ty) : ∀ (v : Val) (τ : Ty),
    ShapeTy S v (τ.subst σ) → ShapeTy S v τ
  | v, .tvar _, _ => by cases v <;> simp [ShapeTy]
  | v, .int, h => h
  | v, .float, h => h
  | v, .string, h => h
  | v, .nil, h => h
  | v, .bool, h => h
  | .tuple vs, .tuple ts, h => by
    simp only [Ty.subst_tuple, ShapeTy] at h ⊢
    exact ShapeTys.unsubst S σ vs ts h
  | .list vs, .list t, h => by
    simp only [Ty.subst_list, ShapeTy] at h ⊢
    exact ShapeTyAll.unsubst S σ vs t h
  | .ctor k vs, .named n args, h => by
    simp only [Ty.subst_named, ShapeTy] at h ⊢
    obtain ⟨fts, hf, hs⟩ := h
    refine ⟨fts, hf, ?_⟩
    rw [← Ty.map_subst_inst] at hs
    exact ShapeTys.unsubst S σ vs _ hs
  | .closure _ _ _, .fn _ _, _ => by simp [ShapeTy]
  | .int _, .tuple _, h | .int _, .list _, h | .int _, .fn _ _, h | .int _, .named _ _, h
  | .float _, .tuple _, h | .float _, .list _, h | .float _, .fn _ _, h | .float _, .named _ _, h
  | .str _, .tuple _, h | .str _, .list _, h | .str _, .fn _ _, h | .str _, .named _ _, h
  | .nil, .tuple _, h | .nil, .list _, h | .nil, .fn _ _, h | .nil, .named _ _, h
  | .bool _, .tuple _, h | .bool _, .list _, h | .bool _, .fn _ _, h | .bool _, .named _ _, h
  | .tuple _, .list _, h | .tuple _, .fn _ _, h | .tuple _, .named _ _, h
  | .list _, .tuple _, h | .list _, .fn _ _, h | .list _, .named _ _, h
  | .ctor _ _, .tuple _, h | .ctor _ _, .list _, h | .ctor _ _, .fn _ _, h
  | .closure _ _ _, .tuple _, h | .closure _ _ _, .list _, h | .closure _ _ _, .named _ _, h => by
    simp [ShapeTy] at h

theorem ShapeTys.unsubst (S : Sig) (σ : Nat → Ty) : ∀ (vs : List Val) (ts : List Ty),
    ShapeTys S vs (ts.map (Ty.subst σ)) → ShapeTys S vs ts
  | [], [], _ => by simp [ShapeTys]
  | v :: vs, t :: ts, h => by
    simp only [List.map_cons, ShapeTys] at h ⊢
    exact ⟨ShapeTy.unsubst S σ v t h.1, ShapeTys.unsubst S σ vs ts h.2⟩
  | [], _ :: _, h | _ :: _, [], h => by simp [ShapeTys] at h

theorem ShapeTyAll.unsubst (S : Sig) (σ : Nat → Ty) : ∀ (vs : List Val) (t : Ty),
    ShapeTyAll S vs (t.subst σ) → ShapeTyAll S vs t
  | [], _, _ => by simp [ShapeTyAll]
  | v :: vs, t, h => by
    simp only [ShapeTyAll] at h ⊢
    exact ⟨ShapeTy.unsubst S σ v t h.1, ShapeTyAll.unsubst S σ vs t h.2⟩
end

end Gleam.Core
