// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 The Gleam contributors

//! The runtime support for effect handlers, generated into every module that
//! uses it, the same way as `echo`. Every copy agrees on the representation of
//! a yield, so yields can travel between modules freely.
//!
//! A yield is the tuple `{'$gleamx_yield', Label, Operation, Arguments, K}`:
//! `Label` is the effect's name as a binary, `Arguments` a list, and `K` the
//! continuation, a function of one argument. The atom can't be written in
//! Gleam, so no Gleam value is ever mistaken for a yield.

use erlang_generation::{ErlangBuilder, ErlangModuleName};
use src_span::SrcSpan;

pub const YIELD_TAG: &str = "$gleamx_yield";
pub const BIND: &str = "gleamx@bind";
pub const HANDLE: &str = "gleamx@handle";
const HANDLE_RESULT: &str = "gleamx@handle_result";
pub const AMBIENT: &str = "gleamx@ambient";
pub const HANDLE_AMBIENT: &str = "gleamx@handle_ambient";
const AMBIENT_RESULT: &str = "gleamx@ambient_result";
const WITH_HANDLER: &str = "gleamx@with_handler";
/// The process dictionary holds a stack of handlers for each ambient effect
/// under `{'$gleamx_handlers', Label}`.
const HANDLERS_KEY: &str = "$gleamx_handlers";

/// Generate the helper functions. Call this at the module's top level.
pub fn effect_helpers<Output>(builder: &mut impl ErlangBuilder<Output>) {
    bind(builder);
    handle(builder);
    handle_result(builder);
    ambient(builder);
    handle_ambient(builder);
    with_handler(builder);
    ambient_result(builder);
}

/// `Key = {'$gleamx_handlers', Label}`
fn handlers_key<Output>(builder: &mut impl ErlangBuilder<Output>, location: SrcSpan) {
    builder.match_operator(location);
    builder.variable_pattern(location, "Key");
    let tuple = builder.start_tuple(location);
    builder.atom_expression(location, HANDLERS_KEY);
    builder.variable(location, "Label");
    builder.end_tuple(tuple);
}

/// `erlang:put(Key, <value>)`
fn put_handlers<Output, Builder: ErlangBuilder<Output>>(
    builder: &mut Builder,
    location: SrcSpan,
    value: impl FnOnce(&mut Builder),
) {
    let put = builder.start_remote_call(location, ErlangModuleName::erlang(), "put");
    builder.variable(location, "Key");
    value(builder);
    builder.end_call(put);
}

/// Performs an operation of an ambient effect. The innermost handler's clause
/// runs right here, with that handler removed so the clause can perform the
/// same effect itself.
///
/// ```erl
/// 'gleamx@ambient'(Label, Operation, Arguments, Default) ->
///     Key = {'$gleamx_handlers', Label},
///     case erlang:get(Key) of
///         [Operations | Outer] ->
///             erlang:put(Key, Outer),
///             Result = erlang:apply(maps:get(Operation, Operations), Arguments),
///             erlang:put(Key, [Operations | Outer]),
///             Result;
///         _ ->
///             erlang:apply(Default, Arguments)
///     end.
/// ```
fn ambient<Output>(builder: &mut impl ErlangBuilder<Output>) {
    let location = SrcSpan::default();
    let function = builder.start_function(
        location,
        AMBIENT,
        4,
        [
            (location, "Label"),
            (location, "Operation"),
            (location, "Arguments"),
            (location, "Default"),
        ],
    );
    handlers_key(builder, location);

    let case = builder.start_case(location);
    let get = builder.start_remote_call(location, ErlangModuleName::erlang(), "get");
    builder.variable(location, "Key");
    builder.end_call(get);
    let case = builder.end_case_subject(case);

    let clause = builder.start_case_clause(location);
    builder.cons_list_pattern(location);
    builder.variable_pattern(location, "Operations");
    builder.variable_pattern(location, "Outer");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    put_handlers(builder, location, |builder| {
        builder.variable(location, "Outer")
    });
    builder.match_operator(location);
    builder.variable_pattern(location, "Result");
    let apply = builder.start_remote_call(location, ErlangModuleName::erlang(), "apply");
    {
        let get = builder.start_remote_call(location, ErlangModuleName::maps(), "get");
        builder.variable(location, "Operation");
        builder.variable(location, "Operations");
        builder.end_call(get);
    }
    builder.variable(location, "Arguments");
    builder.end_call(apply);
    put_handlers(builder, location, |builder| {
        builder.cons_list(location);
        builder.variable(location, "Operations");
        builder.variable(location, "Outer");
    });
    builder.variable(location, "Result");
    builder.end_clause_body(clause);

    let clause = builder.start_case_clause(location);
    builder.variable_pattern(location, "_");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    let apply = builder.start_remote_call(location, ErlangModuleName::erlang(), "apply");
    builder.variable(location, "Default");
    builder.variable(location, "Arguments");
    builder.end_call(apply);
    builder.end_clause_body(clause);

    builder.end_case(case);
    builder.end_function(function);
}

/// ```erl
/// 'gleamx@handle_ambient'(Label, Body, Operations, Return) ->
///     'gleamx@ambient_result'(
///         Label, 'gleamx@with_handler'(Label, Operations, Body), Operations, Return
///     ).
/// ```
fn handle_ambient<Output>(builder: &mut impl ErlangBuilder<Output>) {
    let location = SrcSpan::default();
    let function = builder.start_function(
        location,
        HANDLE_AMBIENT,
        4,
        [
            (location, "Label"),
            (location, "Body"),
            (location, "Operations"),
            (location, "Return"),
        ],
    );
    let call = local_call(builder, location, AMBIENT_RESULT);
    builder.variable(location, "Label");
    {
        let with = local_call(builder, location, WITH_HANDLER);
        builder.variable(location, "Label");
        builder.variable(location, "Operations");
        builder.variable(location, "Body");
        builder.end_call(with);
    }
    builder.variable(location, "Operations");
    builder.variable(location, "Return");
    builder.end_call(call);
    builder.end_function(function);
}

/// Runs `Fun` with a handler for `Label` installed.
///
/// ```erl
/// 'gleamx@with_handler'(Label, Operations, Fun) ->
///     Key = {'$gleamx_handlers', Label},
///     Previous = case erlang:get(Key) of undefined -> []; Handlers -> Handlers end,
///     erlang:put(Key, [Operations | Previous]),
///     Result = Fun(),
///     erlang:put(Key, Previous),
///     Result.
/// ```
fn with_handler<Output>(builder: &mut impl ErlangBuilder<Output>) {
    let location = SrcSpan::default();
    let function = builder.start_function(
        location,
        WITH_HANDLER,
        3,
        [
            (location, "Label"),
            (location, "Operations"),
            (location, "Fun"),
        ],
    );
    handlers_key(builder, location);

    builder.match_operator(location);
    builder.variable_pattern(location, "Previous");
    let case = builder.start_case(location);
    let get = builder.start_remote_call(location, ErlangModuleName::erlang(), "get");
    builder.variable(location, "Key");
    builder.end_call(get);
    let case = builder.end_case_subject(case);
    let clause = builder.start_case_clause(location);
    builder.atom_pattern(location, "undefined");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    builder.empty_list(location);
    builder.end_clause_body(clause);
    let clause = builder.start_case_clause(location);
    builder.variable_pattern(location, "Handlers");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    builder.variable(location, "Handlers");
    builder.end_clause_body(clause);
    builder.end_case(case);

    put_handlers(builder, location, |builder| {
        builder.cons_list(location);
        builder.variable(location, "Operations");
        builder.variable(location, "Previous");
    });
    builder.match_operator(location);
    builder.variable_pattern(location, "Result");
    let call = builder.start_call(location);
    builder.variable(location, "Fun");
    let call = builder.end_called_expression(call);
    builder.end_call(call);
    put_handlers(builder, location, |builder| {
        builder.variable(location, "Previous")
    });
    builder.variable(location, "Result");
    builder.end_function(function);
}

/// The subject of an ambient handler may yield other effects. When resumed,
/// the rest of the subject runs with the handler installed again.
///
/// ```erl
/// 'gleamx@ambient_result'(Label, Result, Operations, Return) ->
///     case Result of
///         {'$gleamx_yield', Other, Operation, Arguments, K} ->
///             {'$gleamx_yield', Other, Operation, Arguments, fun(X) ->
///                 'gleamx@ambient_result'(
///                     Label,
///                     'gleamx@with_handler'(Label, Operations, fun() -> K(X) end),
///                     Operations,
///                     Return
///                 )
///             end};
///         _ ->
///             Return(Result)
///     end.
/// ```
fn ambient_result<Output>(builder: &mut impl ErlangBuilder<Output>) {
    let location = SrcSpan::default();
    let function = builder.start_function(
        location,
        AMBIENT_RESULT,
        4,
        [
            (location, "Label"),
            (location, "Result"),
            (location, "Operations"),
            (location, "Return"),
        ],
    );
    let case = builder.start_case(location);
    builder.variable(location, "Result");
    let case = builder.end_case_subject(case);

    let clause = builder.start_case_clause(location);
    yield_pattern(builder, location, "Other");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    extended_yield(builder, location, "Other", |builder| {
        let call = local_call(builder, location, AMBIENT_RESULT);
        builder.variable(location, "Label");
        {
            let with = local_call(builder, location, WITH_HANDLER);
            builder.variable(location, "Label");
            builder.variable(location, "Operations");
            let resume = builder.start_anonymous_function::<&str>(location, []);
            apply_continuation(builder, location);
            builder.end_function(resume);
            builder.end_call(with);
        }
        builder.variable(location, "Operations");
        builder.variable(location, "Return");
        builder.end_call(call);
    });
    builder.end_clause_body(clause);

    let clause = builder.start_case_clause(location);
    builder.variable_pattern(location, "_");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    let call = builder.start_call(location);
    builder.variable(location, "Return");
    let call = builder.end_called_expression(call);
    builder.variable(location, "Result");
    builder.end_call(call);
    builder.end_clause_body(clause);

    builder.end_case(case);
    builder.end_function(function);
}

/// `fun(Effect@value) -> Effect@value end`
pub fn identity_function<Output>(builder: &mut impl ErlangBuilder<Output>, location: SrcSpan) {
    let function = builder.start_anonymous_function(location, [(location, "Effect@value")]);
    builder.variable(location, "Effect@value");
    builder.end_function(function);
}

/// ```erl
/// 'gleamx@bind'(Value, Next) ->
///     case Value of
///         {'$gleamx_yield', Label, Operation, Arguments, K} ->
///             {'$gleamx_yield', Label, Operation, Arguments,
///                 fun(X) -> 'gleamx@bind'(K(X), Next) end};
///         _ ->
///             Next(Value)
///     end.
/// ```
fn bind<Output>(builder: &mut impl ErlangBuilder<Output>) {
    let location = SrcSpan::default();
    let function =
        builder.start_function(location, BIND, 2, [(location, "Value"), (location, "Next")]);

    let case = builder.start_case(location);
    builder.variable(location, "Value");
    let case = builder.end_case_subject(case);

    let clause = builder.start_case_clause(location);
    yield_pattern(builder, location, "Label");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    extended_yield(builder, location, "Label", |builder| {
        // 'gleamx@bind'(K(X), Next)
        let call = local_call(builder, location, BIND);
        apply_continuation(builder, location);
        builder.variable(location, "Next");
        builder.end_call(call);
    });
    builder.end_clause_body(clause);

    let clause = builder.start_case_clause(location);
    builder.variable_pattern(location, "_");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    let call = builder.start_call(location);
    builder.variable(location, "Next");
    let call = builder.end_called_expression(call);
    builder.variable(location, "Value");
    builder.end_call(call);
    builder.end_clause_body(clause);

    builder.end_case(case);
    builder.end_function(function);
}

/// ```erl
/// 'gleamx@handle'(Label, Body, Operations, Return) ->
///     'gleamx@handle_result'(Label, Body(), Operations, Return).
/// ```
fn handle<Output>(builder: &mut impl ErlangBuilder<Output>) {
    let location = SrcSpan::default();
    let function = builder.start_function(
        location,
        HANDLE,
        4,
        [
            (location, "Label"),
            (location, "Body"),
            (location, "Operations"),
            (location, "Return"),
        ],
    );
    let call = local_call(builder, location, HANDLE_RESULT);
    builder.variable(location, "Label");
    let body = builder.start_call(location);
    builder.variable(location, "Body");
    let body = builder.end_called_expression(body);
    builder.end_call(body);
    builder.variable(location, "Operations");
    builder.variable(location, "Return");
    builder.end_call(call);
    builder.end_function(function);
}

/// ```erl
/// 'gleamx@handle_result'(Label, Result, Operations, Return) ->
///     case Result of
///         {'$gleamx_yield', Label, Operation, Arguments, K} ->
///             erlang:apply(maps:get(Operation, Operations), Arguments ++ [
///                 fun(X) -> 'gleamx@handle_result'(Label, K(X), Operations, Return) end
///             ]);
///         {'$gleamx_yield', Other, Operation, Arguments, K} ->
///             {'$gleamx_yield', Other, Operation, Arguments,
///                 fun(X) -> 'gleamx@handle_result'(Label, K(X), Operations, Return) end};
///         _ ->
///             Return(Result)
///     end.
/// ```
///
/// The first clause matches only yields for this handler's effect, as `Label`
/// is already bound. Yields for other effects pass through to enclosing
/// handlers, with this handler reinstated around their continuation.
fn handle_result<Output>(builder: &mut impl ErlangBuilder<Output>) {
    let location = SrcSpan::default();
    let function = builder.start_function(
        location,
        HANDLE_RESULT,
        4,
        [
            (location, "Label"),
            (location, "Result"),
            (location, "Operations"),
            (location, "Return"),
        ],
    );

    let case = builder.start_case(location);
    builder.variable(location, "Result");
    let case = builder.end_case_subject(case);

    // This handler's effect: run the clause with the continuation as `resume`.
    let clause = builder.start_case_clause(location);
    yield_pattern(builder, location, "Label");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    let apply = builder.start_remote_call(location, ErlangModuleName::erlang(), "apply");
    {
        let get = builder.start_remote_call(location, ErlangModuleName::maps(), "get");
        builder.variable(location, "Operation");
        builder.variable(location, "Operations");
        builder.end_call(get);
    }
    builder.binary_operator(location, "++");
    builder.variable(location, "Arguments");
    builder.cons_list(location);
    rehandle_continuation(builder, location);
    builder.empty_list(location);
    builder.end_call(apply);
    builder.end_clause_body(clause);

    // Another effect: pass the yield on, still handling ours when resumed.
    let clause = builder.start_case_clause(location);
    yield_pattern(builder, location, "Other");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    extended_yield(builder, location, "Other", |builder| {
        let call = local_call(builder, location, HANDLE_RESULT);
        builder.variable(location, "Label");
        apply_continuation(builder, location);
        builder.variable(location, "Operations");
        builder.variable(location, "Return");
        builder.end_call(call);
    });
    builder.end_clause_body(clause);

    // A value: the body finished.
    let clause = builder.start_case_clause(location);
    builder.variable_pattern(location, "_");
    let clause = builder.end_clause_pattern(clause);
    let clause = builder.end_clause_guards(clause);
    let call = builder.start_call(location);
    builder.variable(location, "Return");
    let call = builder.end_called_expression(call);
    builder.variable(location, "Result");
    builder.end_call(call);
    builder.end_clause_body(clause);

    builder.end_case(case);
    builder.end_function(function);
}

/// `fun(X) -> 'gleamx@handle_result'(Label, K(X), Operations, Return) end`
fn rehandle_continuation<Output>(builder: &mut impl ErlangBuilder<Output>, location: SrcSpan) {
    let function = builder.start_anonymous_function(location, [(location, "X")]);
    let call = local_call(builder, location, HANDLE_RESULT);
    builder.variable(location, "Label");
    apply_continuation(builder, location);
    builder.variable(location, "Operations");
    builder.variable(location, "Return");
    builder.end_call(call);
    builder.end_function(function);
}

/// `{'$gleamx_yield', Label, Operation, Arguments, K}`
fn yield_pattern<Output>(builder: &mut impl ErlangBuilder<Output>, location: SrcSpan, label: &str) {
    let tuple = builder.start_tuple_pattern(location);
    builder.atom_pattern(location, YIELD_TAG);
    builder.variable_pattern(location, label);
    builder.variable_pattern(location, "Operation");
    builder.variable_pattern(location, "Arguments");
    builder.variable_pattern(location, "K");
    builder.end_tuple_pattern(tuple);
}

/// `{'$gleamx_yield', Label, Operation, Arguments, fun(X) -> <continue> end}`
fn extended_yield<Output, Builder: ErlangBuilder<Output>>(
    builder: &mut Builder,
    location: SrcSpan,
    label: &str,
    continue_: impl FnOnce(&mut Builder),
) {
    let tuple = builder.start_tuple(location);
    builder.atom_expression(location, YIELD_TAG);
    builder.variable(location, label);
    builder.variable(location, "Operation");
    builder.variable(location, "Arguments");
    let function = builder.start_anonymous_function(location, [(location, "X")]);
    continue_(builder);
    builder.end_function(function);
    builder.end_tuple(tuple);
}

/// `K(X)`
fn apply_continuation<Output>(builder: &mut impl ErlangBuilder<Output>, location: SrcSpan) {
    let call = builder.start_call(location);
    builder.variable(location, "K");
    let call = builder.end_called_expression(call);
    builder.variable(location, "X");
    builder.end_call(call);
}

fn local_call<Output, Builder: ErlangBuilder<Output>>(
    builder: &mut Builder,
    location: SrcSpan,
    function: &'static str,
) -> Builder::Call {
    let call = builder.start_call(location);
    builder.atom_expression(location, function);
    builder.end_called_expression(call)
}
