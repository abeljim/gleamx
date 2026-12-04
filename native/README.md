# Native packages

Forks of Gleam packages with implementations for the native target
(`@external(native, "file.c", "symbol")`, see `docs/native-backend.md`).

- `gleam_stdlib`: `gleam_stdlib` 1.3.0 (requiring Gleam >= 1.13.0, the version
  of this compiler, instead of 1.14.0) with a native external for each function
  without a Gleam implementation, in `src/gleam_stdlib*.c`. Its tests run with
  `gleam test --target native`, through a native runner in its vendored
  gleeunit (`test/gleeunit_ffi.c`); arguments limit the run to modules whose
  names contain one of them, as in `gleam test --target native -- dict_test`.

To use it, depend on it by path:

```toml
[dependencies]
gleam_stdlib = { path = "<gleamx>/native/gleam_stdlib" }
```
