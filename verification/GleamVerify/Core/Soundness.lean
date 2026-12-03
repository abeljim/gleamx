import GleamVerify.Core.Eval
import GleamVerify.Core.TypingSubst
import GleamVerify.Core.ValueLemmas

namespace Gleam.Core

/-- An outcome is acceptable for `R` when it is a value satisfying `R`, a
panic or a timeout. It is never `stuck`. -/
def OK {α : Type} (R : α → Prop) : Outcome α → Prop
  | .value a => R a
  | .panic => True
  | .timeout => True
  | .stuck => False

theorem OK.bind {α β : Type} {R : α → Prop} {Q : β → Prop} {o : Outcome α} {f : α → Outcome β}
    (h : OK R o) (hf : ∀ a, R a → OK Q (f a)) : OK Q (o.bind f) := by
  cases o with
  | value a => exact hf a h
  | panic => trivial
  | timeout => trivial
  | stuck => exact h

variable {S : Sig}

theorem evalList_ok {Γ : List Ty} {ev : Expr → Outcome Val}
    (hev : ∀ e t, HasTy S Γ e t → OK (fun v => ValTy S v t) (ev e)) :
    ∀ (es : List Expr) (ts : List Ty), es.length = ts.length →
      (∀ (i : Nat) (e : Expr) (t : Ty), es[i]? = some e → ts[i]? = some t → HasTy S Γ e t) →
      OK (fun vs => ValTys S vs ts) (evalList ev es)
  | [], [], _, _ => by simp [evalList, OK, ValTys]
  | e :: es, t :: ts, hlen, hes => by
    simp only [evalList]
    refine OK.bind (hev e t (hes 0 e t rfl rfl)) fun v hv => ?_
    refine OK.bind (evalList_ok hev es ts (by simpa using hlen)
      (fun i e' t' h1 h2 => hes (i + 1) e' t' (by simpa using h1) (by simpa using h2))) fun vs hvs => ?_
    simp [OK, ValTys, hv, hvs]
  | [], _ :: _, hlen, _ | _ :: _, [], hlen, _ => by simp at hlen

theorem panicWith_ok {Γ : List Ty} {ev : Expr → Outcome Val} {τ : Ty}
    (hev : ∀ e t, HasTy S Γ e t → OK (fun v => ValTy S v t) (ev e)) {msg : Option Expr}
    (hmsg : ∀ m, msg = some m → HasTy S Γ m .string) :
    OK (fun v => ValTy S v τ) (panicWith ev msg) := by
  cases msg with
  | none => trivial
  | some m => exact OK.bind (hev m _ (hmsg m rfl)) fun _ _ => trivial

theorem binopStep_ok {op : BinOp} {t₁ t₂ r : Ty} {va : Val} {rb : Outcome Val}
    (hop : binopSig op = some (t₁, t₂, r)) (ha : ValTy S va t₁)
    (hb : OK (fun v => ValTy S v t₂) rb) : OK (fun v => ValTy S v r) (binopStep op va rb) := by
  cases op <;> simp [binopSig] at hop <;> obtain ⟨rfl, rfl, rfl⟩ := hop <;>
    cases va <;> simp [ValTy] at ha
  all_goals first
    | (rename_i b; cases b <;> simp [binopStep, OK, ValTy] <;> exact hb)
    | (refine OK.bind hb fun vb hvb => ?_
       cases vb <;> simp [ValTy] at hvb
       simp [arith, OK, ValTy])

theorem binopStep_eq_ok {op : BinOp} {t : Ty} {va : Val} {rb : Outcome Val}
    (hop : op = .eq ∨ op = .neq) (hb : OK (fun v => ValTy S v t) rb) :
    OK (fun v => ValTy S v .bool) (binopStep op va rb) := by
  rcases hop with rfl | rfl <;>
    exact OK.bind hb fun vb _ => by simp [arith, OK, ValTy]

theorem evalClauses_ok {Γ : List Ty} {env : List Val} {v : Val} {τs τ : Ty}
    {ev : List Val → Expr → Outcome Val}
    (hev : ∀ (Γ' : List Ty) (env' : List Val) (e : Expr) (t : Ty),
      HasTy S Γ' e t → EnvTy S env' Γ' → OK (fun w => ValTy S w t) (ev env' e))
    (henv : EnvTy S env Γ) (hv : ValTy S v τs) :
    ∀ (cs : List Clause),
      (∀ c ∈ cs, ∀ p ∈ c.1, (patTy S p τs).isSome) →
      (∀ c ∈ cs, ∀ p ∈ c.1, ∀ Δ, patTy S p τs = some Δ →
        ∀ g, c.2.1 = some g → HasTy S (Δ ++ Γ) g .bool) →
      (∀ c ∈ cs, ∀ p ∈ c.1, ∀ Δ, patTy S p τs = some Δ → HasTy S (Δ ++ Γ) c.2.2 τ) →
      (∃ c ∈ cs, c.2.1 = none ∧ ∃ p ∈ c.1, (matchPat p v).isSome) →
      OK (fun w => ValTy S w τ) (evalClauses ev env v cs)
  | [], _, _, _, hex => by
    obtain ⟨c, hc, _⟩ := hex
    simp at hc
  | (alts, guard, body) :: cs, hsome, hg, hb, hex => by
    have rest : (∃ c ∈ cs, c.2.1 = none ∧ ∃ p ∈ c.1, (matchPat p v).isSome) →
        OK (fun w => ValTy S w τ) (evalClauses ev env v cs) :=
      evalClauses_ok hev henv hv cs
        (fun c hc => hsome c (List.mem_cons_of_mem _ hc))
        (fun c hc => hg c (List.mem_cons_of_mem _ hc))
        (fun c hc => hb c (List.mem_cons_of_mem _ hc))
    have hhead : (alts, guard, body) ∈ (alts, guard, body) :: cs := List.mem_cons_self
    simp only [evalClauses]
    split
    · rename_i hnone
      apply rest
      obtain ⟨c, hc, hcg, p, hp, hm⟩ := hex
      rcases List.mem_cons.mp hc with rfl | hc
      · rw [matchAlts_none hnone p hp] at hm
        cases hm
      · exact ⟨c, hc, hcg, p, hp, hm⟩
    · rename_i bs hbs
      obtain ⟨p, hp, hm⟩ := matchAlts_sound hbs
      obtain ⟨Δ, hΔ⟩ := Option.isSome_iff_exists.mp (hsome _ hhead p hp)
      have henv' : EnvTy S (bs ++ env) (Δ ++ Γ) :=
        ValTys.append (matchPat_typed p τs Δ v bs hΔ hv hm) henv
      have hbody := hev _ _ _ _ (hb _ hhead p hp Δ hΔ) henv'
      cases guard with
      | none => exact hbody
      | some g =>
        have hgd := hev _ _ _ _ (hg _ hhead p hp Δ hΔ g rfl) henv'
        simp only
        revert hgd
        cases ev (bs ++ env) g with
        | value w =>
          intro hgd
          cases w <;> simp [OK, ValTy] at hgd
          rename_i b
          cases b
          · apply rest
            obtain ⟨c, hc, hcg, hrest⟩ := hex
            rcases List.mem_cons.mp hc with rfl | hc
            · cases hcg
            · exact ⟨c, hc, hcg, hrest⟩
          · exact hbody
        | panic => intro; trivial
        | timeout => intro; trivial
        | stuck => intro hgd; exact hgd

/-- Soundness of the definitional interpreter, for every amount of fuel: a
well-typed expression evaluated in a well-typed environment of a well-typed
program never gets stuck, and a value it produces has the expression's type. -/
theorem eval_ok {P : Prog} (hP : ProgOK S P) :
    ∀ (n : Nat) {Γ : List Ty} {env : List Val} {e : Expr} {τ : Ty},
      HasTy S Γ e τ → EnvTy S env Γ → OK (fun v => ValTy S v τ) (eval P n env e) := by
  intro n
  induction n with
  | zero => intros; trivial
  | succ n ih =>
    intro Γ env e τ he henv
    have ihl : ∀ e t, HasTy S Γ e t → OK (fun v => ValTy S v t) (eval P n env e) :=
      fun e t h => ih h henv
    cases he with
    | lit =>
      rename_i l
      cases l <;> simp [eval, OK, Lit.val, Lit.ty, ValTy]
    | var h =>
      obtain ⟨v, hv, hvt⟩ := ValTys.get henv h
      simp [eval, hv, OK, hvt]
    | global σ hf =>
      obtain ⟨d, hd, hk, hbody⟩ := hP _ _ _ hf
      simp only [eval, hd, OK, ValTy]
      refine ⟨by simp [hk], [], by simp [ValTys], ?_⟩
      simpa using hbody.subst σ
    | lam hk hbody =>
      simp only [eval, OK, ValTy]
      exact ⟨hk, Γ, henv, hbody⟩
    | call hf hlen hargs =>
      simp only [eval]
      refine OK.bind (ih hf henv) fun fv hfv => ?_
      refine OK.bind (evalList_ok ihl _ _ hlen hargs) fun vs hvs => ?_
      cases fv <;> simp [ValTy] at hfv
      obtain ⟨hk, Γc, hcenv, hbody⟩ := hfv
      have hlen' : vs.length = _ := (ValTys.length hvs).trans hk
      simp only [hlen', if_true]
      exact ih hbody (ValTys.append hvs hcenv)
    | let_ he' hirr hp hbody =>
      simp only [eval]
      refine OK.bind (ih he' henv) fun v hv => ?_
      rename_i p _ _ _ _
      obtain ⟨bs, hbs⟩ := Option.isSome_iff_exists.mp (hirr v (ValTy.shape v _ hv))
      simp only [hbs]
      exact ih hbody (ValTys.append (matchPat_typed p _ _ v bs hp hv hbs) henv)
    | letAssert he' hp hbody =>
      simp only [eval]
      refine OK.bind (ih he' henv) fun v hv => ?_
      rename_i p _ _ _ _
      cases hbs : matchPat p v with
      | none => trivial
      | some bs => exact ih hbody (ValTys.append (matchPat_typed p _ _ v bs hp hv hbs) henv)
    | tuple hlen hes =>
      simp only [eval]
      exact OK.bind (evalList_ok ihl _ _ hlen hes) fun vs hvs => by simpa [OK, ValTy] using hvs
    | tupleIndex he' hi =>
      simp only [eval]
      refine OK.bind (ih he' henv) fun v hv => ?_
      cases v <;> simp [ValTy] at hv
      obtain ⟨w, hw, hwt⟩ := ValTys.get hv hi
      simp [hw, OK, hwt]
    | listNil => simp [eval, OK, ValTy, ValTyAll]
    | listCons hh ht =>
      simp only [eval]
      refine OK.bind (ih hh henv) fun vh hvh => ?_
      refine OK.bind (ih ht henv) fun vt hvt => ?_
      cases vt <;> simp [ValTy] at hvt
      simp [OK, ValTy, ValTyAll, hvh, hvt]
    | @construct _ _ _ _ targs fts hv hlen hargs =>
      simp only [eval]
      refine OK.bind (evalList_ok ihl _ (fts.map (Ty.subst (inst targs))) (by simpa using hlen)
        (fun i e t h1 h2 => by
          simp only [List.getElem?_map, Option.map_eq_some_iff] at h2
          obtain ⟨t0, ht0, rfl⟩ := h2
          exact hargs i e t0 h1 ht0)) fun vs hvs => ?_
      simp only [OK, ValTy]
      exact ⟨fts, hv, hvs⟩
    | @field _ _ _ targs td i ft he' htd hf =>
      simp only [eval]
      refine OK.bind (ih he' henv) fun v hv => ?_
      cases v <;> simp [ValTy] at hv
      rename_i k vs
      obtain ⟨fts, hfts, hvs⟩ := hv
      have hmem : fts ∈ td.variants := by
        simp only [variantFields, htd, Option.bind_some] at hfts
        exact List.mem_of_getElem? hfts
      have hft := hf fts hmem
      obtain ⟨w, hw, hwt⟩ := ValTys.get (i := i) (t := ft.subst (inst targs)) hvs
        (by simp [List.getElem?_map, hft])
      simp [hw, OK, hwt]
    | binop hop ha hb =>
      simp only [eval]
      exact OK.bind (ih ha henv) fun va hva => binopStep_ok hop hva (ih hb henv)
    | eqop hop ha hb =>
      simp only [eval]
      exact OK.bind (ih ha henv) fun _ _ => binopStep_eq_ok hop (ih hb henv)
    | negInt he' =>
      simp only [eval]
      refine OK.bind (ih he' henv) fun v hv => ?_
      cases v <;> simp [ValTy] at hv
      simp [OK, ValTy]
    | negBool he' =>
      simp only [eval]
      refine OK.bind (ih he' henv) fun v hv => ?_
      cases v <;> simp [ValTy] at hv
      simp [OK, ValTy]
    | case_ hs hex hsome hg hb =>
      simp only [eval]
      refine OK.bind (ih hs henv) fun v hv => ?_
      exact evalClauses_ok (fun _ _ _ _ h he => ih h he) henv hv _ hsome hg hb
        (hex v (ValTy.shape v _ hv))
    | panic_ hmsg =>
      simp only [eval]
      exact panicWith_ok ihl hmsg
    | todo_ hmsg =>
      simp only [eval]
      exact panicWith_ok ihl hmsg
    | assert_ hc hbody =>
      simp only [eval]
      refine OK.bind (ih hc henv) fun v hv => ?_
      cases v <;> simp [ValTy] at hv
      rename_i b
      cases b
      · trivial
      · exact ih hbody henv
    | echo he' =>
      simp only [eval]
      exact ih he' henv

/-- Type soundness: for a well-typed program, a well-typed expression run in a
well-typed environment never gets stuck, whatever the fuel, and any value it
produces has the expression's type. Panics (`panic`, `todo`, a failed
`let assert` or `assert`) and running out of fuel are allowed outcomes. -/
theorem soundness {S : Sig} {P : Prog} (hP : ProgOK S P) {Γ : List Ty} {env : List Val}
    {e : Expr} {τ : Ty} (he : HasTy S Γ e τ) (henv : EnvTy S env Γ) (n : Nat) :
    eval P n env e ≠ .stuck ∧ ∀ v, eval P n env e = .value v → ValTy S v τ := by
  have h := eval_ok hP n he henv
  constructor
  · intro hs
    rw [hs] at h
    exact h
  · intro v hv
    rw [hv] at h
    exact h

/-- Soundness for a closed expression, run in the empty environment. -/
theorem soundness_closed {S : Sig} {P : Prog} (hP : ProgOK S P) {e : Expr} {τ : Ty}
    (he : HasTy S [] e τ) (n : Nat) :
    eval P n [] e ≠ .stuck ∧ ∀ v, eval P n [] e = .value v → ValTy S v τ :=
  soundness hP he (by simp [EnvTy, ValTys]) n

end Gleam.Core
