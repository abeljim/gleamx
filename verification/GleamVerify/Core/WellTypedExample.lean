import GleamVerify.Core.Soundness
import GleamVerify.Core.Examples

namespace Gleam.Core.WellTypedExample

open Gleam.Core Gleam.Core.Examples

def Pw {α β : Type} (R : α → β → Prop) : List α → List β → Prop
  | [], [] => True
  | a :: as, b :: bs => R a b ∧ Pw R as bs
  | _, _ => False

theorem Pw.length {α β : Type} {R : α → β → Prop} :
    ∀ {as : List α} {bs : List β}, Pw R as bs → as.length = bs.length
  | [], [], _ => rfl
  | _ :: _, _ :: _, h => by simp [Pw.length h.2]
  | [], _ :: _, h | _ :: _, [], h => h.elim

theorem Pw.get {α β : Type} {R : α → β → Prop} :
    ∀ {as : List α} {bs : List β}, Pw R as bs →
      ∀ (i : Nat) (a : α) (b : β), as[i]? = some a → bs[i]? = some b → R a b
  | [], [], _, _, _, _, ha, _ => by simp at ha
  | a :: as, b :: bs, h, 0, a', b', ha, hb => by
    simp at ha hb
    subst ha hb
    exact h.1
  | _ :: _, _ :: _, h, i + 1, a', b', ha, hb => Pw.get h.2 i a' b' (by simpa using ha) (by simpa using hb)
  | [], _ :: _, h, _, _, _, _, _ | _ :: _, [], h, _, _, _, _, _ => h.elim

theorem HasTy.call' {S : Sig} {Γ : List Ty} {f : Expr} {args : List Expr} {as : List Ty} {r : Ty}
    (hf : HasTy S Γ f (.fn as r)) (h : Pw (HasTy S Γ) args as) : HasTy S Γ (.call f args) r :=
  .call hf h.length h.get

theorem HasTy.callGlobal {S : Sig} {Γ : List Ty} {f : Nat} {args : List Expr} (as : List Ty) (r : Ty)
    (σ : Nat → Ty) (hf : S.fns[f]? = some (as, r)) (h : Pw (HasTy S Γ) args (as.map (Ty.subst σ))) :
    HasTy S Γ (.call (.global f) args) (r.subst σ) :=
  HasTy.call' (.global σ hf) h

theorem HasTy.construct' {S : Sig} {Γ : List Ty} {n k : Nat} {args : List Expr} (targs fts : List Ty)
    (hv : variantFields S n k = some fts) (h : Pw (HasTy S Γ) args (fts.map (Ty.subst (inst targs)))) :
    HasTy S Γ (.construct n k args) (.named n targs) :=
  .construct hv (by simpa using h.length)
    (fun i e t he ht => h.get i e _ he (by simp [List.getElem?_map, ht]))

/-- `Option(a)`: `Some(a)` is variant 0, `None` is variant 1. -/
def optionTD : TypeDef := ⟨1, [[.tvar 0], []]⟩

/-- `fn length(xs: List(a)) -> Int`. -/
def lengthBody : Expr :=
  .case_ (.var 0)
    [ ([.listNil], none, .lit (.int 0)),
      ([.listCons .discard .var], none, .binop .addInt (.lit (.int 1)) (.call (.global 1) [.var 0])) ]

/-- `fn unwrap(o: Option(a), default: a) -> a`, with a guard-free catch-all
written as two alternatives. -/
def unwrapBody : Expr :=
  .case_ (.var 0)
    [ ([.ctor 0 0 [.var]], none, .var 0),
      ([.ctor 0 1 [], .discard], none, .var 1) ]

def sig : Sig :=
  ⟨[optionTD], [([.list .int], .int), ([.list (.tvar 0)], .int), ([.named 0 [.tvar 0], .tvar 0], .tvar 0)]⟩

def prog : Prog := ⟨[⟨1, sumBody⟩, ⟨1, lengthBody⟩, ⟨2, unwrapBody⟩]⟩

def strList : List String → Expr
  | [] => .listNil
  | s :: ss => .listCons (.lit (.string s)) (strList ss)

/-- `sum([1, 2, 3]) + length(["a", "b"]) + unwrap(Some(10), 0)`: `length` and
`unwrap` are generic and used at instances. -/
def main : Expr :=
  .binop .addInt
    (.binop .addInt
      (.call (.global 0) [intList [1, 2, 3]])
      (.call (.global 1) [strList ["a", "b"]]))
    (.call (.global 2) [.construct 0 0 [.lit (.int 10)], .lit (.int 0)])

example : intResult (eval prog 40 [] main) = some 18 := by decide

theorem intList_ty (Γ : List Ty) : ∀ ns : List Int, HasTy sig Γ (intList ns) (.list .int)
  | [] => .listNil
  | _ :: ns => .listCons .lit (intList_ty Γ ns)

theorem strList_ty (Γ : List Ty) : ∀ ss : List String, HasTy sig Γ (strList ss) (.list .string)
  | [] => .listNil
  | _ :: ss => .listCons .lit (strList_ty Γ ss)

theorem list_exhaustive (t : Ty) (c₁ c₂ : Clause) (h₁ : c₁ = ([.listNil], none, c₁.2.2))
    (h₂ : ∃ p q, c₂ = ([.listCons p q], none, c₂.2.2) ∧
      ∀ w ws, (matchPat (.listCons p q) (.list (w :: ws))).isSome) :
    Exhaustive sig [c₁, c₂] (.list t) := by
  intro v hv
  cases v <;> simp [ShapeTy] at hv
  rename_i vs
  cases vs with
  | nil => exact ⟨c₁, by simp, by rw [h₁], .listNil, by rw [h₁]; simp, by simp [matchPat]⟩
  | cons w ws =>
    obtain ⟨p, q, hc, hm⟩ := h₂
    exact ⟨c₂, by simp, by rw [hc], .listCons p q, by rw [hc]; simp, hm w ws⟩

theorem sum_ty : HasTy sig [.list .int] sumBody .int := by
  refine .case_ (τs := .list .int) (.var rfl)
    (list_exhaustive .int _ _ rfl ⟨.var, .var, rfl, fun _ _ => by simp [matchPat]⟩) ?_ ?_ ?_
  · intro c hc p hp
    simp at hc
    rcases hc with rfl | rfl <;> simp at hp <;> subst hp <;> rfl
  · intro c hc p hp Δ _ g hg
    simp at hc
    rcases hc with rfl | rfl <;> cases hg
  · intro c hc p hp Δ hΔ
    simp at hc
    rcases hc with rfl | rfl <;> simp at hp <;> subst hp <;> simp [patTy] at hΔ <;> subst hΔ
    · exact .lit
    · exact .binop rfl (.var rfl) (HasTy.callGlobal [.list .int] .int (fun _ => .int) rfl ⟨.var rfl, trivial⟩)

theorem length_ty : HasTy sig [.list (.tvar 0)] lengthBody .int := by
  refine .case_ (τs := .list (.tvar 0)) (.var rfl)
    (list_exhaustive _ _ _ rfl ⟨.discard, .var, rfl, fun _ _ => by simp [matchPat]⟩) ?_ ?_ ?_
  · intro c hc p hp
    simp at hc
    rcases hc with rfl | rfl <;> simp at hp <;> subst hp <;> rfl
  · intro c hc p hp Δ _ g hg
    simp at hc
    rcases hc with rfl | rfl <;> cases hg
  · intro c hc p hp Δ hΔ
    simp at hc
    rcases hc with rfl | rfl <;> simp at hp <;> subst hp <;> simp [patTy] at hΔ <;> subst hΔ
    · exact .lit
    · exact .binop rfl .lit (HasTy.callGlobal [.list (.tvar 0)] .int Ty.tvar rfl ⟨.var rfl, trivial⟩)

theorem unwrap_ty : HasTy sig [.named 0 [.tvar 0], .tvar 0] unwrapBody (.tvar 0) := by
  refine .case_ (τs := .named 0 [.tvar 0]) (.var rfl) ?_ ?_ ?_ ?_
  · intro v _
    refine ⟨([.ctor 0 1 [], .discard], none, .var 1), by simp, rfl, .discard, by simp, rfl⟩
  · intro c hc p hp
    simp at hc
    rcases hc with rfl | rfl <;> simp at hp
    · subst hp; rfl
    · rcases hp with rfl | rfl <;> rfl
  · intro c hc p hp Δ _ g hg
    simp at hc
    rcases hc with rfl | rfl <;> cases hg
  · intro c hc p hp Δ hΔ
    simp at hc
    rcases hc with rfl | rfl <;> simp at hp
    · subst hp
      simp [patTy, variantFields, sig, optionTD, Ty.subst, inst, patTys] at hΔ
      subst hΔ
      exact .var rfl
    · rcases hp with rfl | rfl <;>
        simp [patTy, variantFields, sig, optionTD, patTys] at hΔ <;> subst hΔ <;> exact .var rfl

theorem prog_ok : ProgOK sig prog := by
  intro f as r hf
  match f, hf with
  | 0, hf => cases hf; exact ⟨_, rfl, rfl, sum_ty⟩
  | 1, hf => cases hf; exact ⟨_, rfl, rfl, length_ty⟩
  | 2, hf => cases hf; exact ⟨_, rfl, rfl, unwrap_ty⟩

theorem main_ty : HasTy sig [] main .int :=
  .binop rfl
    (.binop rfl
      (HasTy.callGlobal [.list .int] .int (fun _ => .int) rfl ⟨intList_ty [] _, trivial⟩)
      (HasTy.callGlobal [.list (.tvar 0)] .int (fun _ => .string) rfl ⟨strList_ty [] _, trivial⟩))
    (HasTy.callGlobal [.named 0 [.tvar 0], .tvar 0] (.tvar 0) (fun _ => .int) rfl
      ⟨HasTy.construct' [.int] [.tvar 0] rfl ⟨.lit, trivial⟩,
       .lit, trivial⟩)

/-- The example program never gets stuck, at any fuel. -/
theorem main_never_stuck (n : Nat) : eval prog n [] main ≠ .stuck :=
  (soundness_closed prog_ok main_ty n).1

end Gleam.Core.WellTypedExample
