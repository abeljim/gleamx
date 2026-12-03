namespace Gleam.Core

/-- Types of the core calculus. `named n args` is the custom type with index `n`
in the program's type table applied to `args`; `tvar i` is a type variable. -/
inductive Ty where
  | int
  | float
  | string
  | nil
  | bool
  | tuple (ts : List Ty)
  | list (t : Ty)
  | fn (args : List Ty) (ret : Ty)
  | named (n : Nat) (args : List Ty)
  | tvar (i : Nat)

mutual
/-- Parallel substitution of type variables. -/
def Ty.subst (σ : Nat → Ty) : Ty → Ty
  | .int => .int
  | .float => .float
  | .string => .string
  | .nil => .nil
  | .bool => .bool
  | .tuple ts => .tuple (Ty.substList σ ts)
  | .list t => .list (Ty.subst σ t)
  | .fn as r => .fn (Ty.substList σ as) (Ty.subst σ r)
  | .named n as => .named n (Ty.substList σ as)
  | .tvar i => σ i

def Ty.substList (σ : Nat → Ty) : List Ty → List Ty
  | [] => []
  | t :: ts => Ty.subst σ t :: Ty.substList σ ts
end

/-- The substitution that instantiates the parameters of a custom type or
generic function with `args`; out-of-range parameters become `Nil`. -/
def inst (args : List Ty) (i : Nat) : Ty := (args[i]?).getD .nil

inductive Lit where
  | int (n : Int)
  | float (f : Float)
  | string (s : String)
  | bool (b : Bool)
  | nil

def Lit.ty : Lit → Ty
  | .int _ => .int
  | .float _ => .float
  | .string _ => .string
  | .bool _ => .bool
  | .nil => .nil

def Lit.hasTy : Lit → Ty → Bool
  | .int _, .int => true
  | .float _, .float => true
  | .string _, .string => true
  | .bool _, .bool => true
  | .nil, .nil => true
  | _, _ => false

/-- Gleam's binary operators (`ast::BinOp`), one constructor each. -/
inductive BinOp where
  | and | or
  | eq | neq
  | ltInt | leInt | gtInt | geInt
  | ltFloat | leFloat | gtFloat | geFloat
  | addInt | subInt | mulInt | divInt | remInt
  | addFloat | subFloat | mulFloat | divFloat
  | concat

/-- Patterns. Bindings are produced left to right; `as_ p` binds the
bindings of `p` followed by the whole value. `strPrefix s` is
`"s" <> rest` and binds `rest`. -/
inductive Pat where
  | discard
  | var
  | lit (l : Lit)
  | strPrefix (pre : String)
  | tuple (ps : List Pat)
  | ctor (n tag : Nat) (ps : List Pat)
  | listNil
  | listCons (h t : Pat)
  | as_ (p : Pat)

/-- Expressions. Variables are de Bruijn indices into the local environment;
`global f` refers to the program's `f`-th top-level function. A `case_`
clause is `(alternatives, guard, body)`. -/
inductive Expr where
  | lit (l : Lit)
  | var (i : Nat)
  | global (f : Nat)
  | lam (arity : Nat) (body : Expr)
  | call (f : Expr) (args : List Expr)
  | let_ (p : Pat) (e body : Expr)
  | letAssert (p : Pat) (e body : Expr)
  | tuple (es : List Expr)
  | tupleIndex (e : Expr) (i : Nat)
  | listNil
  | listCons (h t : Expr)
  | construct (n tag : Nat) (args : List Expr)
  | field (e : Expr) (i : Nat)
  | binop (op : BinOp) (a b : Expr)
  | negInt (e : Expr)
  | negBool (e : Expr)
  | case_ (subject : Expr) (clauses : List (List Pat × Option Expr × Expr))
  | panic_ (msg : Option Expr)
  | todo_ (msg : Option Expr)
  | assert_ (cond body : Expr)
  | echo (e : Expr)

abbrev Clause := List Pat × Option Expr × Expr

/-- Runtime values. A closure holds its captured environment, its arity and
its body. Constructor values carry only their variant tag. -/
inductive Val where
  | int (n : Int)
  | float (f : Float)
  | str (s : String)
  | nil
  | bool (b : Bool)
  | tuple (vs : List Val)
  | list (vs : List Val)
  | ctor (tag : Nat) (fields : List Val)
  | closure (env : List Val) (arity : Nat) (body : Expr)

def Lit.val : Lit → Val
  | .int n => .int n
  | .float f => .float f
  | .string s => .str s
  | .bool b => .bool b
  | .nil => .nil

/-- A custom type: its number of type parameters and, per variant, the field
types (which may mention `tvar 0 .. tvar (params - 1)`). -/
structure TypeDef where
  params : Nat
  variants : List (List Ty)

/-- The static signature of a program: its custom types and the type of each
top-level function as (parameter types, return type). Type variables in a
function type are implicitly generalised. -/
structure Sig where
  types : List TypeDef
  fns : List (List Ty × Ty)

def variantFields (S : Sig) (n k : Nat) : Option (List Ty) :=
  (S.types[n]?).bind fun td => td.variants[k]?

structure FnDef where
  arity : Nat
  body : Expr

structure Prog where
  fns : List FnDef

inductive Outcome (α : Type) where
  | value (a : α)
  | panic
  | timeout
  | stuck

def Outcome.bind {α β : Type} : Outcome α → (α → Outcome β) → Outcome β
  | .value a, f => f a
  | .panic, _ => .panic
  | .timeout, _ => .timeout
  | .stuck, _ => .stuck

end Gleam.Core
