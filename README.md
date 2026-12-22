# jqtrace

See where values disappear in a jq pipeline. This experimental Rust library runs a filter once with [jaq](https://github.com/01mf02/jaq) and records each top-level stage's output in execution order.

**M0 technical spike.** Use small, trusted, deterministic examples only. The collector retains every emitted value. There is no timeout, resource budget or cancellation yet.

## Try it

From the repository root with stable Rust, run the same three-user example twice.

```sh
cargo run --locked --example trace -- '.users[] | select(.active == "true") | .name'
cargo run --locked --example trace -- '.users[] | select(.active == true) | .name'
```

The first comparison is against a string. The second matches the boolean field.

```text
1 → 3  .users[]
3 → 0  select(.active == "true")
0 → 0  .name
[]

1 → 3  .users[]
3 → 2  select(.active == true)
2 → 2  .name
["Ada","Max"]
```

## Reproduce the spike

```sh
cargo test --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
node tests/jq.mjs   # optional, requires jq on PATH

rustup target add wasm32-unknown-unknown
cargo build --locked --lib --release --target wasm32-unknown-unknown
node tests/wasm.mjs
```

For the browser check, serve the checkout locally with `python3 -m http.server 8000 --bind 127.0.0.1` and open [the test page](http://127.0.0.1:8000/examples/). It runs the shared fixtures and displays a trace. The JS adapter uses the standard WebAssembly API with a UTF-8 JSON buffer. The ABI is experimental.

## Results and decisions

| Question | Evidence | Decision |
| --- | --- | --- |
| Can we locate pipeline stages? | jaq-core 2.2.1 validates the complete term and each stage. Lexer tokens retain original slices for strings, nested blocks and comments between tokens. | Use half-open UTF-8 byte offsets. Convert to UTF-16 for editor integrations. Nested pipes remain opaque. |
| Can we observe values in one evaluation? | A native identity filter after each stage records ordered emissions. The 12 [fixtures](tests/cases.json) match uninstrumented jaq and expected output on native and WASM. Official jq 1.7.1 also matched those outputs. | Keep the probe for linear pipelines. Counts describe streams, not individual value ancestry. |
| Does the same code run in a browser? | The wasm32 release module has zero imports. Tested in Node and headless Chrome on macOS. | Proceed with a worker prototype after addressing numeric fidelity and resource limits. |

### Known divergence

For input `2147483647` and filter `. | . + 1`, 64-bit native jaq returned `2147483648`. Release wasm32 returned `-2147483648` **with and without probes**. The jaq-json 1.1.3 integer representation uses `isize`. See [native check](tests/native.rs) and [WASM comparison](tests/wasm.mjs). Evaluate a fixed-width value representation or another runtime before promising cross-platform parity. JavaScript number precision is a separate constraint.

### Scope

- One JSON input. The first stage receives one value. Subsequent input counts are upstream emission counts. An empty stream, null and false are distinct.
- The planner rejects ungrouped scope and control-flow constructs such as `as`, `if` and `reduce`. Parenthesized expressions can be observed as one stage. The probe name is reserved.
- Errors discard partial traces. Diagnostics refer to the instrumented program after rewriting. The thread-local collector supports one synchronous trace per thread.
- No live breakpoints, debugger UI, native jq tracing backend or published package. The jq executable is only an optional test oracle.

MIT · [License](LICENSE)
