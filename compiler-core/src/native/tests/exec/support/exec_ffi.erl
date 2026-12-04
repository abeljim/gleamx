%% Erlang externals of `exec_io.gleam`, for `regenerate.sh`: the same output
%% as `exec_ffi.c`.
-module(exec_ffi).
-export([print/1, int_to_string/1, float_to_string/1, float_exact/1, identity/1]).

print(Text) ->
    io:put_chars(Text),
    nil.

int_to_string(Value) -> erlang:integer_to_binary(Value).

float_to_string(Value) -> erlang:float_to_binary(Value, [{decimals, 6}]).

float_exact(Value) -> erlang:float_to_binary(Value, [{scientific, 16}]).

identity(Value) -> Value.
