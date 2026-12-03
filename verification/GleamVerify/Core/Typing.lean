import GleamVerify.Core.Exhaustive

namespace Gleam.Core

mutual
/-- Pattern typing: `patTy S p τ = some Δ` when `p` is well typed at `τ` and
binds variables of types `Δ`, in the order `matchPat` binds them. -/
def patTy (S : Sig) : Pat → Ty → Option (List Ty)
  | .discard, _ => some []
  | .var, t => some [t]
  | .lit l, t => if l.hasTy t then some [] else none
  | .strPrefix _, .string => some [.string]
  | .tuple ps, .tuple ts => patTys S ps ts
  | .ctor n k ps, .named m args =>
    if n = m then
      match variantFields S n k with
      | some fts => patTys S ps (fts.map (Ty.subst (inst args)))
      | none => none
    else none
  | .listNil, .list _ => some []
  | .listCons h t, .list a =>
    match patTy S h a, patTy S t (.list a) with
    | some d1, some d2 => some (d1 ++ d2)
    | _, _ => none
  | .as_ p, t => (patTy S p t).map fun d => d ++ [t]
  | _, _ => none

def patTys (S : Sig) : List Pat → List Ty → Option (List Ty)
  | [], [] => some []
  | p :: ps, t :: ts =>
    match patTy S p t, patTys S ps ts with
    | some d1, some d2 => some (d1 ++ d2)
    | _, _ => none
  | _, _ => none
end

/-- Operand and result types of the monomorphic operators. `==` and `!=` are
typed separately: both sides share any one type. -/
def binopSig : BinOp → Option (Ty × Ty × Ty)
  | .and | .or => some (.bool, .bool, .bool)
  | .eq | .neq => none
  | .ltInt | .leInt | .gtInt | .geInt => some (.int, .int, .bool)
  | .ltFloat | .leFloat | .gtFloat | .geFloat => some (.float, .float, .bool)
  | .addInt | .subInt | .mulInt | .divInt | .remInt => some (.int, .int, .int)
  | .addFloat | .subFloat | .mulFloat | .divFloat => some (.float, .float, .float)
  | .concat => some (.string, .string, .string)

/-- The typing judgment `Γ ⊢ e : τ` under signature `S`. It is declarative
(Curry style): types are not stored in expressions, and a derivation chooses
lambda parameter types, the instantiation `σ` at each use of a generic
top-level function, and the type arguments of each constructor. -/
inductive HasTy (S : Sig) : List Ty → Expr → Ty → Prop where
  | lit {Γ : List Ty} {l : Lit} : HasTy S Γ (.lit l) l.ty
  | var {Γ : List Ty} {i : Nat} {τ : Ty} : Γ[i]? = some τ → HasTy S Γ (.var i) τ
  | global {Γ : List Ty} {f : Nat} {as : List Ty} {r : Ty} (σ : Nat → Ty) :
      S.fns[f]? = some (as, r) →
      HasTy S Γ (.global f) (.fn (as.map (Ty.subst σ)) (r.subst σ))
  | lam {Γ : List Ty} {k : Nat} {body : Expr} {as : List Ty} {r : Ty} :
      as.length = k → HasTy S (as ++ Γ) body r → HasTy S Γ (.lam k body) (.fn as r)
  | call {Γ : List Ty} {f : Expr} {args : List Expr} {as : List Ty} {r : Ty} :
      HasTy S Γ f (.fn as r) → args.length = as.length →
      (∀ (i : Nat) (e : Expr) (t : Ty), args[i]? = some e → as[i]? = some t → HasTy S Γ e t) →
      HasTy S Γ (.call f args) r
  | let_ {Γ : List Ty} {p : Pat} {e body : Expr} {τ₁ τ : Ty} {Δ : List Ty} :
      HasTy S Γ e τ₁ → Irrefutable S p τ₁ → patTy S p τ₁ = some Δ →
      HasTy S (Δ ++ Γ) body τ → HasTy S Γ (.let_ p e body) τ
  | letAssert {Γ : List Ty} {p : Pat} {e body : Expr} {τ₁ τ : Ty} {Δ : List Ty} :
      HasTy S Γ e τ₁ → patTy S p τ₁ = some Δ →
      HasTy S (Δ ++ Γ) body τ → HasTy S Γ (.letAssert p e body) τ
  | tuple {Γ : List Ty} {es : List Expr} {ts : List Ty} :
      es.length = ts.length →
      (∀ (i : Nat) (e : Expr) (t : Ty), es[i]? = some e → ts[i]? = some t → HasTy S Γ e t) →
      HasTy S Γ (.tuple es) (.tuple ts)
  | tupleIndex {Γ : List Ty} {e : Expr} {ts : List Ty} {i : Nat} {t : Ty} :
      HasTy S Γ e (.tuple ts) → ts[i]? = some t → HasTy S Γ (.tupleIndex e i) t
  | listNil {Γ : List Ty} {t : Ty} : HasTy S Γ .listNil (.list t)
  | listCons {Γ : List Ty} {h tl : Expr} {t : Ty} :
      HasTy S Γ h t → HasTy S Γ tl (.list t) → HasTy S Γ (.listCons h tl) (.list t)
  | construct {Γ : List Ty} {n k : Nat} {args : List Expr} {targs fts : List Ty} :
      variantFields S n k = some fts → args.length = fts.length →
      (∀ (i : Nat) (e : Expr) (t : Ty), args[i]? = some e → fts[i]? = some t → HasTy S Γ e (t.subst (inst targs))) →
      HasTy S Γ (.construct n k args) (.named n targs)
  | field {Γ : List Ty} {e : Expr} {n : Nat} {targs : List Ty} {td : TypeDef} {i : Nat} {ft : Ty} :
      HasTy S Γ e (.named n targs) → S.types[n]? = some td →
      (∀ fts ∈ td.variants, fts[i]? = some ft) →
      HasTy S Γ (.field e i) (ft.subst (inst targs))
  | binop {Γ : List Ty} {op : BinOp} {a b : Expr} {t₁ t₂ r : Ty} :
      binopSig op = some (t₁, t₂, r) → HasTy S Γ a t₁ → HasTy S Γ b t₂ →
      HasTy S Γ (.binop op a b) r
  | eqop {Γ : List Ty} {op : BinOp} {a b : Expr} {t : Ty} :
      (op = .eq ∨ op = .neq) → HasTy S Γ a t → HasTy S Γ b t →
      HasTy S Γ (.binop op a b) .bool
  | negInt {Γ : List Ty} {e : Expr} : HasTy S Γ e .int → HasTy S Γ (.negInt e) .int
  | negBool {Γ : List Ty} {e : Expr} : HasTy S Γ e .bool → HasTy S Γ (.negBool e) .bool
  | case_ {Γ : List Ty} {s : Expr} {cs : List Clause} {τs τ : Ty} :
      HasTy S Γ s τs → Exhaustive S cs τs →
      (∀ c ∈ cs, ∀ p ∈ c.1, (patTy S p τs).isSome) →
      (∀ c ∈ cs, ∀ p ∈ c.1, ∀ Δ, patTy S p τs = some Δ →
        ∀ g, c.2.1 = some g → HasTy S (Δ ++ Γ) g .bool) →
      (∀ c ∈ cs, ∀ p ∈ c.1, ∀ Δ, patTy S p τs = some Δ → HasTy S (Δ ++ Γ) c.2.2 τ) →
      HasTy S Γ (.case_ s cs) τ
  | panic_ {Γ : List Ty} {msg : Option Expr} {τ : Ty} :
      (∀ m, msg = some m → HasTy S Γ m .string) → HasTy S Γ (.panic_ msg) τ
  | todo_ {Γ : List Ty} {msg : Option Expr} {τ : Ty} :
      (∀ m, msg = some m → HasTy S Γ m .string) → HasTy S Γ (.todo_ msg) τ
  | assert_ {Γ : List Ty} {c body : Expr} {τ : Ty} :
      HasTy S Γ c .bool → HasTy S Γ body τ → HasTy S Γ (.assert_ c body) τ
  | echo {Γ : List Ty} {e : Expr} {τ : Ty} : HasTy S Γ e τ → HasTy S Γ (.echo e) τ

mutual
/-- Typing of runtime values. A closure has type `fn(as) -> r` when its
captured environment has some typing `Γ` under which its body has type `r`
with the parameters `as` in scope. -/
def ValTy (S : Sig) : Val → Ty → Prop
  | .int _, .int => True
  | .float _, .float => True
  | .str _, .string => True
  | .nil, .nil => True
  | .bool _, .bool => True
  | .tuple vs, .tuple ts => ValTys S vs ts
  | .list vs, .list t => ValTyAll S vs t
  | .ctor k vs, .named n args =>
    ∃ fts, variantFields S n k = some fts ∧ ValTys S vs (fts.map (Ty.subst (inst args)))
  | .closure env k body, .fn as r =>
    as.length = k ∧ ∃ Γ, ValTys S env Γ ∧ HasTy S (as ++ Γ) body r
  | _, _ => False

def ValTys (S : Sig) : List Val → List Ty → Prop
  | [], [] => True
  | v :: vs, t :: ts => ValTy S v t ∧ ValTys S vs ts
  | _, _ => False

def ValTyAll (S : Sig) : List Val → Ty → Prop
  | [], _ => True
  | v :: vs, t => ValTy S v t ∧ ValTyAll S vs t
end

/-- A runtime environment is typed by `Γ` pointwise. -/
abbrev EnvTy (S : Sig) (env : List Val) (Γ : List Ty) : Prop := ValTys S env Γ

/-- Every function in the signature has a definition with the right arity
whose body has the declared return type with the parameters in scope. -/
def ProgOK (S : Sig) (P : Prog) : Prop :=
  ∀ (f : Nat) (as : List Ty) (r : Ty), S.fns[f]? = some (as, r) →
    ∃ d : FnDef, P.fns[f]? = some d ∧ d.arity = as.length ∧ HasTy S as d.body r

end Gleam.Core
