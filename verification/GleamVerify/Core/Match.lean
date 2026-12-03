import GleamVerify.Core.Syntax

namespace Gleam.Core

def Lit.matches : Lit → Val → Bool
  | .int a, .int b => a == b
  | .float a, .float b => a == b
  | .string a, .str b => a == b
  | .bool a, .bool b => a == b
  | .nil, .nil => true
  | _, _ => false

/-- `"pre" <> rest` against `s`: the remainder when `pre` is a prefix of `s`. -/
def stripPrefix (pre s : String) : Option String :=
  if pre.toList.isPrefixOf s.toList then some (String.ofList (s.toList.drop pre.length)) else none

mutual
/-- Matching a pattern against a value yields the bound values, in the
order the pattern's typing (`patTy`) lists their types. -/
def matchPat : Pat → Val → Option (List Val)
  | .discard, _ => some []
  | .var, v => some [v]
  | .lit l, v => if l.matches v then some [] else none
  | .strPrefix pre, .str s => (stripPrefix pre s).map fun rest => [.str rest]
  | .tuple ps, .tuple vs => matchPats ps vs
  | .ctor _ k ps, .ctor k' vs => if k = k' then matchPats ps vs else none
  | .listNil, .list [] => some []
  | .listCons h t, .list (v :: vs) =>
    match matchPat h v, matchPat t (.list vs) with
    | some b1, some b2 => some (b1 ++ b2)
    | _, _ => none
  | .as_ p, v => (matchPat p v).map fun bs => bs ++ [v]
  | _, _ => none

def matchPats : List Pat → List Val → Option (List Val)
  | [], [] => some []
  | p :: ps, v :: vs =>
    match matchPat p v, matchPats ps vs with
    | some b1, some b2 => some (b1 ++ b2)
    | _, _ => none
  | _, _ => none
end

/-- The bindings of the first alternative (`p1 | p2 | ...`) that matches. -/
def matchAlts : List Pat → Val → Option (List Val)
  | [], _ => none
  | p :: ps, v =>
    match matchPat p v with
    | some bs => some bs
    | none => matchAlts ps v

mutual
/-- Structural equality (`==`). Functions compare unequal. -/
def valEq : Val → Val → Bool
  | .int a, .int b => a == b
  | .float a, .float b => a == b
  | .str a, .str b => a == b
  | .nil, .nil => true
  | .bool a, .bool b => a == b
  | .tuple as, .tuple bs => valEqs as bs
  | .list as, .list bs => valEqs as bs
  | .ctor k as, .ctor k' bs => k == k' && valEqs as bs
  | _, _ => false

def valEqs : List Val → List Val → Bool
  | [], [] => true
  | a :: as, b :: bs => valEq a b && valEqs as bs
  | _, _ => false
end

theorem matchAlts_sound : ∀ {ps : List Pat} {v : Val} {bs : List Val},
    matchAlts ps v = some bs → ∃ p ∈ ps, matchPat p v = some bs
  | [], _, _, h => by simp [matchAlts] at h
  | p :: ps, v, bs, h => by
    simp only [matchAlts] at h
    split at h
    · rename_i bs' hm
      cases h
      exact ⟨p, List.mem_cons_self, hm⟩
    · obtain ⟨q, hq, hm⟩ := matchAlts_sound h
      exact ⟨q, List.mem_cons_of_mem _ hq, hm⟩

theorem matchAlts_none : ∀ {ps : List Pat} {v : Val},
    matchAlts ps v = none → ∀ p ∈ ps, matchPat p v = none
  | [], _, _, p, hp => by simp at hp
  | q :: ps, v, h, p, hp => by
    simp only [matchAlts] at h
    split at h
    · cases h
    · rename_i hq
      rcases List.mem_cons.mp hp with rfl | hp
      · exact hq
      · exact matchAlts_none h p hp

end Gleam.Core
