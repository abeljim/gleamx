import GleamVerify.Core.Match

namespace Gleam.Core

/-- Gleam's `/` on Int: truncating division, and `x / 0 = 0`. -/
def intDiv (a b : Int) : Int := if b = 0 then 0 else a.tdiv b

/-- Gleam's `%` on Int: remainder with the sign of the dividend, and `x % 0 = 0`. -/
def intRem (a b : Int) : Int := if b = 0 then 0 else a.tmod b

/-- Gleam's `/.` on Float: `x /. 0.0 = 0.0`. -/
def floatDiv (a b : Float) : Float := if b == 0.0 then 0.0 else a / b

/-- The strict operators on two evaluated operands. -/
def arith : BinOp → Val → Val → Outcome Val
  | .eq, a, b => .value (.bool (valEq a b))
  | .neq, a, b => .value (.bool (!valEq a b))
  | .ltInt, .int a, .int b => .value (.bool (decide (a < b)))
  | .leInt, .int a, .int b => .value (.bool (decide (a ≤ b)))
  | .gtInt, .int a, .int b => .value (.bool (decide (a > b)))
  | .geInt, .int a, .int b => .value (.bool (decide (a ≥ b)))
  | .ltFloat, .float a, .float b => .value (.bool (decide (a < b)))
  | .leFloat, .float a, .float b => .value (.bool (decide (a ≤ b)))
  | .gtFloat, .float a, .float b => .value (.bool (decide (a > b)))
  | .geFloat, .float a, .float b => .value (.bool (decide (a ≥ b)))
  | .addInt, .int a, .int b => .value (.int (a + b))
  | .subInt, .int a, .int b => .value (.int (a - b))
  | .mulInt, .int a, .int b => .value (.int (a * b))
  | .divInt, .int a, .int b => .value (.int (intDiv a b))
  | .remInt, .int a, .int b => .value (.int (intRem a b))
  | .addFloat, .float a, .float b => .value (.float (a + b))
  | .subFloat, .float a, .float b => .value (.float (a - b))
  | .mulFloat, .float a, .float b => .value (.float (a * b))
  | .divFloat, .float a, .float b => .value (.float (floatDiv a b))
  | .concat, .str a, .str b => .value (.str (a ++ b))
  | _, _, _ => .stuck

/-- A binary operator given its evaluated left operand and the outcome of its
right operand. `&&` and `||` short-circuit: the right outcome is ignored when
the left operand decides the result. -/
def binopStep (op : BinOp) (va : Val) (rb : Outcome Val) : Outcome Val :=
  match op, va with
  | .and, .bool false => .value (.bool false)
  | .and, .bool true => rb
  | .and, _ => .stuck
  | .or, .bool true => .value (.bool true)
  | .or, .bool false => rb
  | .or, _ => .stuck
  | op, va => rb.bind (arith op va)

/-- Evaluates a list of expressions left to right. -/
def evalList (ev : Expr → Outcome Val) : List Expr → Outcome (List Val)
  | [] => .value []
  | e :: es => (ev e).bind fun v => (evalList ev es).bind fun vs => .value (v :: vs)

/-- Tries the clauses of a `case` in order against the subject value `v`. A
clause is taken when one of its alternatives matches and its guard (if any)
evaluates to `True`. -/
def evalClauses (ev : List Val → Expr → Outcome Val) (env : List Val) (v : Val) :
    List Clause → Outcome Val
  | [] => .stuck
  | (alts, guard, body) :: cs =>
    match matchAlts alts v with
    | none => evalClauses ev env v cs
    | some bs =>
      match guard with
      | none => ev (bs ++ env) body
      | some g =>
        match ev (bs ++ env) g with
        | .value (.bool true) => ev (bs ++ env) body
        | .value (.bool false) => evalClauses ev env v cs
        | .value _ => .stuck
        | .panic => .panic
        | .timeout => .timeout
        | .stuck => .stuck

/-- Evaluates a `panic` or `todo` message, if any, then panics. -/
def panicWith (ev : Expr → Outcome Val) : Option Expr → Outcome Val
  | none => .panic
  | some m => (ev m).bind fun _ => .panic

/-- The definitional interpreter. `fuel` bounds the depth of evaluation;
running out gives `timeout`. -/
def eval (P : Prog) : Nat → List Val → Expr → Outcome Val
  | 0, _, _ => .timeout
  | _ + 1, _, .lit l => .value l.val
  | _ + 1, env, .var i =>
    match env[i]? with
    | some v => .value v
    | none => .stuck
  | _ + 1, _, .global f =>
    match P.fns[f]? with
    | some d => .value (.closure [] d.arity d.body)
    | none => .stuck
  | _ + 1, env, .lam k body => .value (.closure env k body)
  | n + 1, env, .call f args =>
    (eval P n env f).bind fun fv =>
    (evalList (fun e => eval P n env e) args).bind fun vs =>
    match fv with
    | .closure cenv k body => if vs.length = k then eval P n (vs ++ cenv) body else .stuck
    | _ => .stuck
  | n + 1, env, .let_ p e body =>
    (eval P n env e).bind fun v =>
    match matchPat p v with
    | some bs => eval P n (bs ++ env) body
    | none => .stuck
  | n + 1, env, .letAssert p e body =>
    (eval P n env e).bind fun v =>
    match matchPat p v with
    | some bs => eval P n (bs ++ env) body
    | none => .panic
  | n + 1, env, .tuple es =>
    (evalList (fun e => eval P n env e) es).bind fun vs => .value (.tuple vs)
  | n + 1, env, .tupleIndex e i =>
    (eval P n env e).bind fun v =>
    match v with
    | .tuple vs =>
      match vs[i]? with
      | some w => .value w
      | none => .stuck
    | _ => .stuck
  | _ + 1, _, .listNil => .value (.list [])
  | n + 1, env, .listCons h t =>
    (eval P n env h).bind fun vh =>
    (eval P n env t).bind fun vt =>
    match vt with
    | .list vs => .value (.list (vh :: vs))
    | _ => .stuck
  | n + 1, env, .construct _ k args =>
    (evalList (fun e => eval P n env e) args).bind fun vs => .value (.ctor k vs)
  | n + 1, env, .field e i =>
    (eval P n env e).bind fun v =>
    match v with
    | .ctor _ vs =>
      match vs[i]? with
      | some w => .value w
      | none => .stuck
    | _ => .stuck
  | n + 1, env, .binop op a b =>
    (eval P n env a).bind fun va => binopStep op va (eval P n env b)
  | n + 1, env, .negInt e =>
    (eval P n env e).bind fun v =>
    match v with
    | .int a => .value (.int (-a))
    | _ => .stuck
  | n + 1, env, .negBool e =>
    (eval P n env e).bind fun v =>
    match v with
    | .bool b => .value (.bool (!b))
    | _ => .stuck
  | n + 1, env, .case_ s cs =>
    (eval P n env s).bind fun v => evalClauses (fun env' e => eval P n env' e) env v cs
  | n + 1, env, .panic_ msg => panicWith (fun e => eval P n env e) msg
  | n + 1, env, .todo_ msg => panicWith (fun e => eval P n env e) msg
  | n + 1, env, .assert_ c body =>
    (eval P n env c).bind fun v =>
    match v with
    | .bool true => eval P n env body
    | .bool false => .panic
    | _ => .stuck
  | n + 1, env, .echo e => eval P n env e

end Gleam.Core
