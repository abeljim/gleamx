import GleamVerify.Case.Compile

/-!
# The meaning of a list of branches

The compiler works on `Branch`es: checks still to make, bindings already
made. A branch matches when every binding resolves and every check's pattern
matches its variable's value. A list of branches means the first one that
matches and whose guard passes. `Sim` relates two lists of branches that mean
the same thing, which every step of the compiler preserves.
-/

namespace Gleam.Case

def checksMatch (s : List Value) : List Check → Option Bindings
  | [] => some []
  | c :: cs =>
      match c.var.get s with
      | some v =>
          match matchPat c.pat v, checksMatch s cs with
          | some a, some b => some (a ++ b)
          | _, _ => none
      | none => none

def Branch.matches (s : List Value) (b : Branch) : Option Bindings :=
  match resolve s b.bindings, checksMatch s b.checks with
  | some a, some c => some (a ++ c)
  | _, _ => none

def branchesSem (g : Guards) (s : List Value) : List Branch → Option (Nat × Bindings)
  | [] => none
  | b :: bs =>
      match b.matches s with
      | some r => if guardPasses g b.guard r then some (b.clause, r) else branchesSem g s bs
      | none => branchesSem g s bs

/-! ## Equality up to binding order -/

def OptPerm : Option Bindings → Option Bindings → Prop
  | none, none => True
  | some a, some b => List.Perm a b
  | _, _ => False

theorem OptPerm.refl : ∀ o : Option Bindings, OptPerm o o
  | none => trivial
  | some _ => List.Perm.refl _

theorem OptPerm.symm : ∀ {o p : Option Bindings}, OptPerm o p → OptPerm p o
  | none, none, _ => trivial
  | some _, some _, h => List.Perm.symm h
  | none, some _, h => h.elim
  | some _, none, h => h.elim

theorem OptPerm.trans : ∀ {o p q : Option Bindings}, OptPerm o p → OptPerm p q → OptPerm o q
  | none, none, none, _, _ => trivial
  | some _, some _, some _, h₁, h₂ => List.Perm.trans h₁ h₂
  | none, some _, _, h, _ => h.elim
  | some _, none, _, h, _ => h.elim
  | _, some _, none, _, h => h.elim
  | _, none, some _, _, h => h.elim

theorem OptPerm.of_eq {o p : Option Bindings} (h : o = p) : OptPerm o p := h ▸ OptPerm.refl o

theorem OptPerm.none_iff {o p : Option Bindings} (h : OptPerm o p) : o = none ↔ p = none := by
  cases o <;> cases p <;> simp_all [OptPerm]

theorem ResEq.refl : ∀ o : Option (Nat × Bindings), ResEq o o
  | none => trivial
  | some (_, _) => ⟨rfl, List.Perm.refl _⟩

theorem ResEq.symm : ∀ {o p : Option (Nat × Bindings)}, ResEq o p → ResEq p o
  | none, none, _ => trivial
  | some (_, _), some (_, _), h => ⟨h.1.symm, h.2.symm⟩
  | none, some _, h => h.elim
  | some _, none, h => h.elim

theorem ResEq.trans : ∀ {o p q : Option (Nat × Bindings)}, ResEq o p → ResEq p q → ResEq o q
  | none, none, none, _, _ => trivial
  | some (_, _), some (_, _), some (_, _), h₁, h₂ => ⟨h₁.1.trans h₂.1, h₁.2.trans h₂.2⟩
  | none, some _, _, h, _ => h.elim
  | some _, none, _, h, _ => h.elim
  | _, some _, none, _, h => h.elim
  | _, none, some _, _, h => h.elim

/-- Appending two `Option Bindings`, failing if either fails. -/
def optAppend : Option Bindings → Option Bindings → Option Bindings
  | some a, some b => some (a ++ b)
  | _, _ => none

theorem OptPerm.append {o o' p p' : Option Bindings} (h₁ : OptPerm o o') (h₂ : OptPerm p p') :
    OptPerm (optAppend o p) (optAppend o' p') := by
  cases o <;> cases o' <;> cases p <;> cases p' <;> simp_all [OptPerm, optAppend]
  exact List.Perm.append h₁ h₂

theorem OptPerm.append_comm (o p : Option Bindings) :
    OptPerm (optAppend o p) (optAppend p o) := by
  cases o <;> cases p <;> simp [OptPerm, optAppend]
  exact List.perm_append_comm

theorem optAppend_assoc (o p q : Option Bindings) :
    optAppend (optAppend o p) q = optAppend o (optAppend p q) := by
  cases o <;> cases p <;> cases q <;> simp [optAppend]

theorem optAppend_none_right (o : Option Bindings) : optAppend o none = none := by
  cases o <;> rfl

theorem optAppend_some_nil (o : Option Bindings) : optAppend o (some []) = o := by
  cases o <;> simp [optAppend]

theorem optAppend_nil_some (o : Option Bindings) : optAppend (some []) o = o := by
  cases o <;> simp [optAppend]

theorem checksMatch_cons (s : List Value) (c : Check) (cs : List Check) :
    checksMatch s (c :: cs) = optAppend ((c.var.get s).bind (matchPat c.pat)) (checksMatch s cs) := by
  simp only [checksMatch]
  cases c.var.get s <;> simp [optAppend]

theorem checksMatch_append (s : List Value) (cs ds : List Check) :
    checksMatch s (cs ++ ds) = optAppend (checksMatch s cs) (checksMatch s ds) := by
  induction cs with
  | nil => simp [checksMatch, optAppend_nil_some]
  | cons c cs ih => simp [checksMatch_cons, ih, optAppend_assoc]

theorem checksMatch_perm (s : List Value) {cs ds : List Check} (h : List.Perm cs ds) :
    OptPerm (checksMatch s cs) (checksMatch s ds) := by
  induction h with
  | nil => exact OptPerm.refl _
  | cons c _ ih =>
      rw [checksMatch_cons, checksMatch_cons]
      exact OptPerm.append (OptPerm.refl _) ih
  | swap c d cs =>
      rw [checksMatch_cons, checksMatch_cons, checksMatch_cons, checksMatch_cons,
        ← optAppend_assoc, ← optAppend_assoc]
      exact OptPerm.append (OptPerm.append_comm _ _) (OptPerm.refl _)
  | trans _ _ ih₁ ih₂ => exact ih₁.trans ih₂

theorem Branch.matches_eq (s : List Value) (b : Branch) :
    b.matches s = optAppend (resolve s b.bindings) (checksMatch s b.checks) := by
  simp only [Branch.matches]
  cases resolve s b.bindings <;> cases checksMatch s b.checks <;> rfl

/-! ## Simulation between lists of branches -/

/-- Two branches mean the same thing on the subjects `s`. -/
structure BranchEquiv (s : List Value) (b b' : Branch) : Prop where
  clause : b.clause = b'.clause
  guard : b.guard = b'.guard
  same : OptPerm (b.matches s) (b'.matches s)

theorem BranchEquiv.refl (s : List Value) (b : Branch) : BranchEquiv s b b :=
  ⟨rfl, rfl, OptPerm.refl _⟩

/-- `Sim s bs bs'`: `bs'` is `bs` with every branch replaced by one that means
the same thing, and with some branches that do not match dropped. -/
inductive Sim (s : List Value) : List Branch → List Branch → Prop where
  | nil : Sim s [] []
  | keep {b b' : Branch} {bs bs' : List Branch} :
      BranchEquiv s b b' → Sim s bs bs' → Sim s (b :: bs) (b' :: bs')
  | drop {b : Branch} {bs bs' : List Branch} :
      b.matches s = none → Sim s bs bs' → Sim s (b :: bs) bs'

theorem Sim.refl (s : List Value) : ∀ bs : List Branch, Sim s bs bs
  | [] => .nil
  | b :: bs => .keep (BranchEquiv.refl s b) (Sim.refl s bs)

theorem Sim.sem {g : Guards} (hg : g.PermInvariant) {s : List Value} {bs bs' : List Branch}
    (h : Sim s bs bs') : ResEq (branchesSem g s bs) (branchesSem g s bs') := by
  induction h with
  | nil => trivial
  | @keep b b' bs bs' he _ ih =>
      have hm := he.same
      simp only [branchesSem]
      cases hb : b.matches s <;> cases hb' : b'.matches s <;> rw [hb, hb'] at hm
      · exact ih
      · exact hm.elim
      · exact hm.elim
      · rename_i r r'
        have hgp : guardPasses g b.guard r = guardPasses g b'.guard r' := by
          rw [he.guard]
          cases b'.guard with
          | none => rfl
          | some i => exact hg i r r' hm
        simp only [hgp]
        split
        · exact ⟨he.clause, hm⟩
        · exact ih
  | @drop b bs bs' hb _ ih =>
      simp only [branchesSem, hb]
      exact ih

end Gleam.Case
