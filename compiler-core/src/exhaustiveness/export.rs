//! Exports every case the compiler compiles, with the decision tree it
//! produced, so that `verification/` can check the tree against the decision
//! tree its verified model of this compiler produces.
//!
//! Set `GLEAM_EXPORT_DECISION_TREES` to a directory to turn it on. Each case
//! is written to its own JSON file named after a hash of its contents.

use super::{
    BoundValue, CaseToCompile, CompileCaseResult, ConstructorSpecialiser, Decision, FallbackCheck,
    Pattern, RuntimeCheck, Variable,
};
use crate::type_::{Environment, Type, TypeVar, collapse_links, is_prelude_module};
use id_arena::Id;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::{Arc, OnceLock},
};

fn export_directory() -> Option<&'static PathBuf> {
    static DIRECTORY: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIRECTORY
        .get_or_init(|| std::env::var_os("GLEAM_EXPORT_DECISION_TREES").map(PathBuf::from))
        .as_ref()
}

pub struct ExportedInput {
    types: Vec<Value>,
    subjects: Vec<Value>,
    branches: Vec<Value>,
    unsupported: Option<String>,
}

pub fn input(case: &CaseToCompile, env: &Environment<'_>) -> Option<ExportedInput> {
    let _ = export_directory()?;
    let mut exporter = Exporter {
        env,
        named: HashMap::new(),
        types: vec![],
        unsupported: None,
    };

    let subjects = case
        .subject_variables
        .iter()
        .map(|variable| exporter.type_(&variable.type_))
        .collect();

    let branches = case
        .branches
        .iter()
        .map(|branch| {
            let patterns = branch
                .checks
                .iter()
                .map(|check| exporter.pattern(case, check.pattern))
                .collect::<Vec<_>>();
            json!({
                "clause": branch.clause_index,
                "guard": branch.guard.is_some(),
                "patterns": patterns,
            })
        })
        .collect();

    if case.branches.is_empty() {
        exporter.unsupport("case with no branches");
    }

    Some(ExportedInput {
        types: exporter.types.into_iter().map(|t| t.unwrap_or(Value::Null)).collect(),
        subjects,
        branches,
        unsupported: exporter.unsupported,
    })
}

pub fn write(input: ExportedInput, result: &CompileCaseResult) {
    let Some(directory) = export_directory() else {
        return;
    };
    let mut unsupported = input.unsupported;
    let tree = decision(&result.compiled_case.tree, &mut unsupported);
    let case = json!({
        "types": input.types,
        "subjects": input.subjects,
        "branches": input.branches,
        "tree": tree,
        "missing": result.diagnostics.missing,
        "unsupported": unsupported,
    });
    let contents = case.to_string();
    let mut hasher = DefaultHasher::new();
    contents.hash(&mut hasher);
    let path = directory.join(format!("{:016x}.json", hasher.finish()));
    let _ = std::fs::create_dir_all(directory);
    let _ = std::fs::write(path, contents);
}

struct Exporter<'a, 'b> {
    env: &'a Environment<'b>,
    named: HashMap<String, usize>,
    types: Vec<Option<Value>>,
    unsupported: Option<String>,
}

impl Exporter<'_, '_> {
    fn unsupport(&mut self, reason: &str) {
        if self.unsupported.is_none() {
            self.unsupported = Some(reason.into());
        }
    }

    fn type_(&mut self, type_: &Arc<Type>) -> Value {
        let type_ = collapse_links(type_.clone());
        match type_.as_ref() {
            Type::Fn { .. } | Type::Var { .. } => json!(["opaque"]),
            Type::Tuple { elements } => {
                let elements = elements.iter().map(|e| self.type_(e)).collect::<Vec<_>>();
                json!(["tuple", elements])
            }
            Type::Named {
                module,
                name,
                arguments,
                inferred_variant,
                ..
            } => {
                if is_prelude_module(module) {
                    match name.as_str() {
                        "Int" => return json!(["int"]),
                        "Float" => return json!(["float"]),
                        "String" => return json!(["string"]),
                        "BitArray" => {
                            self.unsupport("bit array type");
                            return json!(["opaque"]);
                        }
                        "List" => {
                            let element = arguments.first().expect("list has a type argument");
                            return json!(["list", self.type_(element)]);
                        }
                        _ => {}
                    }
                }
                let key = type_key(&type_);
                let reference = |id: usize| match inferred_variant {
                    Some(index) => json!(["inferred", id, index]),
                    None => json!(["named", id]),
                };
                if let Some(id) = self.named.get(&key) {
                    return reference(*id);
                }
                let id = self.types.len();
                let _ = self.named.insert(key, id);
                self.types.push(None);
                let constructors = match self.env.get_constructors_for_type(module, name) {
                    Ok(constructors) => ConstructorSpecialiser::specialise_constructors(
                        constructors,
                        arguments.as_slice(),
                        &self.env.current_module,
                        module,
                    ),
                    Err(_) => vec![],
                };
                let constructors = constructors
                    .iter()
                    .map(|constructor| {
                        constructor
                            .parameters
                            .iter()
                            .map(|parameter| self.type_(&parameter.type_))
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>();
                self.types[id] = Some(json!(constructors));
                reference(id)
            }
        }
    }

    fn pattern(&mut self, case: &CaseToCompile, id: Id<Pattern>) -> Value {
        let pattern = case.patterns.get(id).expect("pattern must exist");
        match pattern {
            Pattern::Discard => json!(["discard"]),
            Pattern::Variable { name } => json!(["var", name.as_str()]),
            Pattern::Assign { name, pattern } => {
                json!(["assign", name.as_str(), self.pattern(case, *pattern)])
            }
            Pattern::Int { int_value } => json!(["int", int_value.to_string()]),
            Pattern::Float { float_value } => {
                json!(["float", float_value.value().to_bits().to_string()])
            }
            Pattern::String { value } => json!(["string", value.as_str()]),
            Pattern::Tuple { elements } => {
                let elements = elements
                    .iter()
                    .map(|e| self.pattern(case, *e))
                    .collect::<Vec<_>>();
                json!(["tuple", elements])
            }
            Pattern::Variant { index, fields, .. } => {
                let fields = fields
                    .iter()
                    .map(|f| self.pattern(case, *f))
                    .collect::<Vec<_>>();
                json!(["variant", index, fields])
            }
            Pattern::NonEmptyList { first, rest } => {
                json!([
                    "cons",
                    self.pattern(case, *first),
                    self.pattern(case, *rest)
                ])
            }
            Pattern::EmptyList => json!(["empty"]),
            Pattern::StringPrefix { .. } => {
                self.unsupport("string prefix pattern");
                json!(["discard"])
            }
            Pattern::BitArray { .. } => {
                self.unsupport("bit array pattern");
                json!(["discard"])
            }
        }
    }
}

fn type_key(type_: &Arc<Type>) -> String {
    let type_ = collapse_links(type_.clone());
    match type_.as_ref() {
        Type::Fn { .. } => "fn".into(),
        Type::Var { type_ } => match &*type_.borrow() {
            TypeVar::Link { type_ } => type_key(type_),
            TypeVar::Unbound { .. } | TypeVar::Generic { .. } => "var".into(),
        },
        Type::Tuple { elements } => {
            let elements = elements.iter().map(type_key).collect::<Vec<_>>();
            format!("#({})", elements.join(","))
        }
        Type::Named {
            module,
            name,
            arguments,
            ..
        } => {
            let arguments = arguments.iter().map(type_key).collect::<Vec<_>>();
            format!("{module}.{name}({})", arguments.join(","))
        }
    }
}

fn variable(variable: &Variable) -> Value {
    json!(variable.id)
}

fn check(check: &RuntimeCheck, unsupported: &mut Option<String>) -> (Value, Vec<Value>) {
    match check {
        RuntimeCheck::Int { int_value } => (json!(["int", int_value.to_string()]), vec![]),
        RuntimeCheck::Float { float_value } => (
            json!(["float", float_value.value().to_bits().to_string()]),
            vec![],
        ),
        RuntimeCheck::String { value } => (json!(["string", value.as_str()]), vec![]),
        RuntimeCheck::Tuple { size, elements } => (
            json!(["tuple", size]),
            elements.iter().map(variable).collect(),
        ),
        RuntimeCheck::Variant { index, fields, .. } => (
            json!(["variant", index]),
            fields.iter().map(variable).collect(),
        ),
        RuntimeCheck::NonEmptyList { first, rest } => {
            (json!(["nonempty"]), vec![variable(first), variable(rest)])
        }
        RuntimeCheck::EmptyList => (json!(["empty"]), vec![]),
        RuntimeCheck::StringPrefix { .. } | RuntimeCheck::BitArray { .. } => {
            if unsupported.is_none() {
                *unsupported = Some("string prefix or bit array check".into());
            }
            (json!(["unsupported"]), vec![])
        }
    }
}

fn bindings(bindings: &[(ecow::EcoString, BoundValue)], unsupported: &mut Option<String>) -> Value {
    let bindings = bindings
        .iter()
        .map(|(name, value)| match value {
            BoundValue::Variable(var) => json!([name.as_str(), variable(var)]),
            BoundValue::LiteralString(_)
            | BoundValue::LiteralInt(_)
            | BoundValue::LiteralFloat(_)
            | BoundValue::BitArraySlice { .. } => {
                if unsupported.is_none() {
                    *unsupported = Some("bound literal or bit array slice".into());
                }
                json!([name.as_str(), null])
            }
        })
        .collect::<Vec<_>>();
    json!(bindings)
}

fn decision(decision: &Decision, unsupported: &mut Option<String>) -> Value {
    match decision {
        Decision::Run { body } => json!([
            "run",
            body.clause_index,
            bindings(&body.bindings, unsupported)
        ]),
        Decision::Guard {
            guard,
            if_true,
            if_false,
        } => json!([
            "guard",
            guard,
            if_true.clause_index,
            bindings(&if_true.bindings, unsupported),
            self::decision(if_false, unsupported)
        ]),
        Decision::Switch {
            var,
            choices,
            fallback,
            fallback_check,
        } => {
            let choices = choices
                .iter()
                .map(|(runtime_check, tree)| {
                    let (runtime_check, fields) = check(runtime_check, unsupported);
                    json!([runtime_check, fields, self::decision(tree, unsupported)])
                })
                .collect::<Vec<_>>();
            let fallback_fields = match fallback_check.as_ref() {
                FallbackCheck::RuntimeCheck { check: last } => check(last, unsupported).1,
                FallbackCheck::InfiniteCatchAll | FallbackCheck::CatchAll { .. } => vec![],
            };
            json!([
                "switch",
                variable(var),
                choices,
                self::decision(fallback, unsupported),
                fallback_fields
            ])
        }
        Decision::Fail => json!(["fail"]),
    }
}
