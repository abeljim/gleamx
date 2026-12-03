import GleamVerify.Core.Shape
import GleamVerify.Core.Match

namespace Gleam.Core

/-- A `case` over a subject of type `τ` is exhaustive when every value of
shape `τ` is matched by some alternative of some clause that has no guard.
Guarded clauses do not count, as in Gleam's checker, which assumes a guard
can fail. -/
def Exhaustive (S : Sig) (cs : List Clause) (τ : Ty) : Prop :=
  ∀ v : Val, ShapeTy S v τ → ∃ c ∈ cs, c.2.1 = none ∧ ∃ p ∈ c.1, (matchPat p v).isSome

/-- A `let` pattern is irrefutable at `τ` when it matches every value of shape `τ`. -/
def Irrefutable (S : Sig) (p : Pat) (τ : Ty) : Prop :=
  ∀ v : Val, ShapeTy S v τ → (matchPat p v).isSome

theorem Exhaustive.subst {S : Sig} {cs : List Clause} {τ : Ty} (σ : Nat → Ty)
    (h : Exhaustive S cs τ) : Exhaustive S cs (τ.subst σ) :=
  fun v hv => h v (ShapeTy.unsubst S σ v τ hv)

theorem Irrefutable.subst {S : Sig} {p : Pat} {τ : Ty} (σ : Nat → Ty)
    (h : Irrefutable S p τ) : Irrefutable S p (τ.subst σ) :=
  fun v hv => h v (ShapeTy.unsubst S σ v τ hv)

end Gleam.Core
