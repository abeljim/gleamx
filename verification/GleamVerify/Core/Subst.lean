import GleamVerify.Core.Syntax

namespace Gleam.Core

theorem Ty.substList_eq (σ : Nat → Ty) : ∀ ts : List Ty, Ty.substList σ ts = ts.map (Ty.subst σ)
  | [] => rfl
  | t :: ts => by simp [Ty.substList, Ty.substList_eq σ ts]

@[simp] theorem Ty.subst_int (σ : Nat → Ty) : Ty.int.subst σ = .int := rfl
@[simp] theorem Ty.subst_float (σ : Nat → Ty) : Ty.float.subst σ = .float := rfl
@[simp] theorem Ty.subst_string (σ : Nat → Ty) : Ty.string.subst σ = .string := rfl
@[simp] theorem Ty.subst_nil (σ : Nat → Ty) : Ty.nil.subst σ = .nil := rfl
@[simp] theorem Ty.subst_bool (σ : Nat → Ty) : Ty.bool.subst σ = .bool := rfl
@[simp] theorem Ty.subst_tvar (σ : Nat → Ty) (i : Nat) : (Ty.tvar i).subst σ = σ i := rfl
@[simp] theorem Ty.subst_list (σ : Nat → Ty) (t : Ty) : (Ty.list t).subst σ = .list (t.subst σ) := rfl
@[simp] theorem Ty.subst_tuple (σ : Nat → Ty) (ts : List Ty) :
    (Ty.tuple ts).subst σ = .tuple (ts.map (Ty.subst σ)) := by
  simp [Ty.subst, Ty.substList_eq]
@[simp] theorem Ty.subst_fn (σ : Nat → Ty) (as : List Ty) (r : Ty) :
    (Ty.fn as r).subst σ = .fn (as.map (Ty.subst σ)) (r.subst σ) := by
  simp [Ty.subst, Ty.substList_eq]
@[simp] theorem Ty.subst_named (σ : Nat → Ty) (n : Nat) (as : List Ty) :
    (Ty.named n as).subst σ = .named n (as.map (Ty.subst σ)) := by
  simp [Ty.subst, Ty.substList_eq]

mutual
theorem Ty.subst_comp (σ σ' : Nat → Ty) : ∀ t : Ty,
    (t.subst σ).subst σ' = t.subst (fun i => (σ i).subst σ')
  | .int | .float | .string | .nil | .bool | .tvar _ => rfl
  | .tuple ts => by simp [Ty.substList_comp σ σ' ts]
  | .list t => by simp [Ty.subst_comp σ σ' t]
  | .fn as r => by simp [Ty.substList_comp σ σ' as, Ty.subst_comp σ σ' r]
  | .named n as => by simp [Ty.substList_comp σ σ' as]

theorem Ty.substList_comp (σ σ' : Nat → Ty) : ∀ ts : List Ty,
    (ts.map (Ty.subst σ)).map (Ty.subst σ') = ts.map (Ty.subst (fun i => (σ i).subst σ'))
  | [] => rfl
  | t :: ts => by simp only [List.map_cons, Ty.subst_comp σ σ' t, Ty.substList_comp σ σ' ts]
end

mutual
theorem Ty.subst_id : ∀ t : Ty, t.subst Ty.tvar = t
  | .int | .float | .string | .nil | .bool | .tvar _ => rfl
  | .tuple ts => by simp [Ty.substList_id ts]
  | .list t => by simp [Ty.subst_id t]
  | .fn as r => by simp [Ty.substList_id as, Ty.subst_id r]
  | .named n as => by simp [Ty.substList_id as]

theorem Ty.substList_id : ∀ ts : List Ty, ts.map (Ty.subst Ty.tvar) = ts
  | [] => rfl
  | t :: ts => by simp only [List.map_cons, Ty.subst_id t, Ty.substList_id ts]
end

theorem inst_subst_fun (σ : Nat → Ty) (args : List Ty) :
    (fun i => (inst args i).subst σ) = inst (args.map (Ty.subst σ)) := by
  funext i
  simp only [inst, List.getElem?_map]
  cases args[i]? <;> rfl

theorem Ty.subst_inst (σ : Nat → Ty) (args : List Ty) (t : Ty) :
    (t.subst (inst args)).subst σ = t.subst (inst (args.map (Ty.subst σ))) := by
  rw [Ty.subst_comp, inst_subst_fun]

theorem Ty.map_subst_inst (σ : Nat → Ty) (args fts : List Ty) :
    (fts.map (Ty.subst (inst args))).map (Ty.subst σ) =
      fts.map (Ty.subst (inst (args.map (Ty.subst σ)))) := by
  rw [List.map_map]
  congr 1
  funext t
  exact Ty.subst_inst σ args t

theorem Lit.hasTy_eq {l : Lit} {t : Ty} (h : l.hasTy t = true) : t = l.ty := by
  cases l <;> cases t <;> first | rfl | (simp [Lit.hasTy] at h)

theorem Lit.ty_subst (σ : Nat → Ty) (l : Lit) : l.ty.subst σ = l.ty := by
  cases l <;> rfl

end Gleam.Core
