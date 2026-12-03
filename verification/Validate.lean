import GleamVerify
import Lean.Data.Json

/-!
`lake exe validate <directory>` checks every `case` the Rust compiler exported
with `GLEAM_EXPORT_DECISION_TREES=<directory>`. A case validates when its
patterns are well-typed and the Rust decision tree, with variable ids turned
into access paths, equals the tree the verified model builds; then
`Gleam.Case.rust_tree_correct` applies to it.
-/

open Lean (Json)
open Gleam.Case

abbrev Parse := Except String

def arr (j : Json) : Parse (Array Json) := j.getArr?
def str (j : Json) : Parse String := j.getStr?
def nat (j : Json) : Parse Nat := j.getNat?
def at! (a : Array Json) (i : Nat) : Parse Json :=
  match a[i]? with
  | some j => pure j
  | none => throw s!"missing element {i}"

def parseInt (s : String) : Parse Int :=
  match s.toInt? with
  | some n => pure n
  | none => throw s!"bad integer {s}"

def parseBits (s : String) : Parse UInt64 :=
  match s.toNat? with
  | some n => pure n.toUInt64
  | none => throw s!"bad float bits {s}"

partial def parseTy (j : Json) : Parse Ty := do
  let a ← arr j
  match ← str (← at! a 0) with
  | "int" => pure .int
  | "float" => pure .float
  | "string" => pure .string
  | "opaque" => pure .opaque
  | "tuple" => return .tuple ((← (← arr (← at! a 1)).mapM parseTy).toList)
  | "list" => return .list (← parseTy (← at! a 1))
  | "named" => return .named (← nat (← at! a 1))
  | "inferred" => return .inferred (← nat (← at! a 1)) (← nat (← at! a 2))
  | tag => throw s!"unknown type {tag}"

partial def parsePattern (j : Json) : Parse Pattern := do
  let a ← arr j
  match ← str (← at! a 0) with
  | "discard" => pure .discard
  | "var" => return .var (← str (← at! a 1))
  | "assign" => return .assign (← str (← at! a 1)) (← parsePattern (← at! a 2))
  | "int" => return .int (← parseInt (← str (← at! a 1)))
  | "float" => return .float (← parseBits (← str (← at! a 1)))
  | "string" => return .string (← str (← at! a 1))
  | "tuple" => return .tuple ((← (← arr (← at! a 1)).mapM parsePattern).toList)
  | "variant" =>
      return .variant (← nat (← at! a 1)) ((← (← arr (← at! a 2)).mapM parsePattern).toList)
  | "empty" => pure .emptyList
  | "cons" => return .cons (← parsePattern (← at! a 1)) (← parsePattern (← at! a 2))
  | tag => throw s!"unknown pattern {tag}"

def parseCheck (j : Json) : Parse RCheck := do
  let a ← arr j
  match ← str (← at! a 0) with
  | "int" => return .int (← parseInt (← str (← at! a 1)))
  | "float" => return .float (← parseBits (← str (← at! a 1)))
  | "string" => return .string (← str (← at! a 1))
  | "tuple" => return .tuple (← nat (← at! a 1))
  | "variant" => return .variant (← nat (← at! a 1))
  | "empty" => pure .emptyList
  | "nonempty" => pure .nonEmptyList
  | tag => throw s!"unknown check {tag}"

/-- Rust variable ids, mapped to the paths they stand for. -/
abbrev Paths := Std.HashMap Nat Var

def lookupVar (paths : Paths) (id : Nat) : Parse Var :=
  match paths.get? id with
  | some v => pure v
  | none => throw s!"variable {id} used before its check"

def bindFields (paths : Paths) (v : Var) (fields : Array Json) : Parse Paths := do
  let mut paths := paths
  for h : i in [0:fields.size] do
    let id ← nat fields[i]
    paths := paths.insert id (v.child i .opaque).erase
  return paths

def parseBindings (paths : Paths) (j : Json) : Parse (List (Name × Var)) := do
  let mut out := #[]
  for b in ← arr j do
    let b ← arr b
    out := out.push (← str (← at! b 0), ← lookupVar paths (← nat (← at! b 1)))
  return out.toList

partial def parseTree (paths : Paths) (j : Json) : Parse Decision := do
  let a ← arr j
  match ← str (← at! a 0) with
  | "run" => return .run (← nat (← at! a 1)) (← parseBindings paths (← at! a 2))
  | "guard" =>
      return .guard (← nat (← at! a 1)) (← nat (← at! a 2)) (← parseBindings paths (← at! a 3))
        (← parseTree paths (← at! a 4))
  | "switch" =>
      let v ← lookupVar paths (← nat (← at! a 1))
      let mut choices := #[]
      for c in ← arr (← at! a 2) do
        let c ← arr c
        let paths' ← bindFields paths v (← arr (← at! c 1))
        choices := choices.push (← parseCheck (← at! c 0), ← parseTree paths' (← at! c 2))
      let paths' ← bindFields paths v (← arr (← at! a 4))
      return .switch v choices.toList (← parseTree paths' (← at! a 3))
  | "fail" => pure .fail
  | tag => throw s!"unknown tree node {tag}"

structure Case where
  env : Env
  tys : List Ty
  clauses : List Clause
  tree : Decision
  missing : Bool

def parseCase (j : Json) : Parse (Option Case) := do
  if !(j.getObjValD "unsupported").isNull then return none
  let types ← (← arr (j.getObjValD "types")).mapM fun t => do
    (← arr t).toList.mapM fun c => do (← arr c).toList.mapM parseTy
  let env : Env := ⟨fun n => types[n]?.getD []⟩
  let tys := (← (← arr (j.getObjValD "subjects")).mapM parseTy).toList
  let clauses ← (← arr (j.getObjValD "branches")).toList.mapM fun b => do
    let clause ← nat (b.getObjValD "clause")
    let guard ← (b.getObjValD "guard").getBool?
    let patterns ← (← arr (b.getObjValD "patterns")).toList.mapM parsePattern
    pure ({ clause, patterns, guard := if guard then some clause else none } : Clause)
  let subjects : Paths := (List.range tys.length).foldl
    (fun m i => m.insert i ({ subject := i, path := [], ty := .opaque } : Var)) {}
  let tree ← parseTree subjects (j.getObjValD "tree")
  let missing ← (j.getObjValD "missing").getBool?
  return some { env, tys, clauses, tree, missing }

def main (args : List String) : IO UInt32 := do
  let some dir := args.head? | IO.eprintln "usage: validate <directory>"; return 2
  let files ← System.FilePath.readDir dir
  let mut validated := 0
  let mut unsupported := 0
  let mut failures : Array String := #[]
  for entry in files.qsort (fun a b => a.fileName < b.fileName) do
    if entry.path.extension != some "json" then continue
    let contents ← IO.FS.readFile entry.path
    let result : Parse (Option Case) := do parseCase (← Json.parse contents)
    match result with
    | .error e => failures := failures.push s!"{entry.fileName}: cannot read: {e}"
    | .ok none => unsupported := unsupported + 1
    | .ok (some c) =>
        if !clausesWTB c.env c.tys c.clauses then
          failures := failures.push s!"{entry.fileName}: patterns are not well-typed"
        else
          let model := compileCase c.env (rustPick c.env) c.tys c.clauses
          if decide (validates c.env c.tys c.clauses c.tree) then
            if c.missing == model.noFail then
              failures := failures.push s!"{entry.fileName}: missing-patterns report disagrees"
            else
              validated := validated + 1
          else
            failures := failures.push
              s!"{entry.fileName}: tree differs\n  rust:  {repr c.tree}\n  model: {repr model.erase}"
  IO.println s!"validated: {validated}"
  IO.println s!"outside the modelled subset: {unsupported}"
  IO.println s!"failed: {failures.size}"
  for f in failures do IO.println f
  return if failures.isEmpty then 0 else 1
