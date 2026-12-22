# jqtrace

Find the stage where a jq pipeline stops producing results. jqtrace runs the filter once using [jaq](https://github.com/01mf02/jaq) and records counts and optional samples at each top-level pipe.

## Web debugger

Build the WASM library as shown under [Browser and Node](#browser-and-node), then run:

```sh
sh web/build.sh
node tests/web.mjs
python3 -m http.server 4173 --directory target/web --bind 127.0.0.1
```

Open [jqtrace](http://127.0.0.1:4173/). Click **Apply fix** in the boolean mismatch example. Pick **"Max"** in the final output and use ← and → to follow the same emission across stages. Click Lin to see the path stop at the filter. For fan-out, the path follows the first emission until you select another. Edit the filter or input and press Ctrl/⌘ + Enter to run again.

Try **Paid items · 7 steps** and compare results #1 and #3. Both are 48. At step 5, the first comes from two mice in A101 and the third from six pens in C303. The compact pipeline shows output ordinals along the selected path. **Clear path** resumes unrestricted navigation.

In **Order summary · 6 steps**, step 2 passes one array through `map(select(...))`. The records view shows its length changing from three to two. Pipeline counts refer to stream values. Click **Step into map** to see which order disappeared. Choose **Nested map** to step through four inner filters or **Nested mismatch** to apply a fix inside a filter. **Step out** or Escape restores the previous view.

The static app runs jaq in a disposable Web Worker. Data stays in the browser. Use small, trusted inputs. Limits are 1 MiB combined source, 10,000 emissions, 100 samples per stage with a shared 1 MiB budget, 1 MiB final output and five seconds per run. These limits do not cap all WASM memory use. The browser uses JavaScript numbers. Large integers can lose precision, including when formatting input.

## CLI

Build from the checkout with stable Rust. The CLI accepts one JSON document from a file or stdin.

```sh
cargo build --release --locked
echo '[{"name":"Ada","active":true},{"name":"Lin","active":false}]' |
  ./target/release/jqtrace --explain '.[] | select(.active == "true") | .name'
```

```text
01  1 → 2  .[]
02  2 → 0  select(.active == "true")
    Stream became empty here. Inspect the input to this stage.
03  0 → 0  .name
```

Replace the string `"true"` with the boolean `true` to get `"Ada"`. Text mode writes one compact JSON result per line to stdout and the trace to stderr. An empty stream produces no stdout. Use `--samples 2` to inspect intermediate values. These may contain sensitive data.

```sh
./target/release/jqtrace --samples 2 '.users[] | select(.active) | .name' users.json
echo '[1,2,3]' | ./target/release/jqtrace --format json '.[] | . * 2'
```

JSON mode writes one complete report. Stage IDs are zero-based and the human-readable rows are numbered from one. Errors go to stderr. Exit codes are 0 for success, 1 for input or execution failures and 2 for CLI usage errors detected by Clap. Results are buffered until the run succeeds.

## Nested pipelines

```sh
echo '[{"active":true,"name":"Ada"},{"active":false,"name":"Lin"}]' |
  ./target/release/jqtrace --nested 'map(select(.active) | .name)'
```

Use `Plan::compile_nested(source)` in Rust or `trace(filter, input, {nested: true})` with the browser adapter. The web debugger opts in. The default CLI and library keep the original flat report. The observers run in the same jaq evaluation. No filter is run again to expand a stage.

- Complete stages shaped like `map(f)`, `[f]` or `(a | b)` can expose child pipelines, up to eight levels. Bodies requiring ungrouped bindings or control flow stay opaque, as do filters inside arbitrary expressions, predicates or object fields.
- Each `nested` element names a parent `stage` and a `kind`. Its `trace` has local stage IDs, original source byte ranges and its own diagnostics. Calls are combined in execution order. Each first-stage input corresponds to an `entries` link. Its `input` identifies the parent stage input and its optional `sample` indexes `samples`. Missing samples are distinct from JSON null.
- Only the root stores full `output`. A child's `trace.output` is empty. Use its last stage's output count, links and sampled events or call `lineage` on that child. The engine does not infer element-level paths through an aggregate, sort or object projection.
- All nested entries and emissions count against the shared event budget. Samples share the byte budget. A nested run can reach a limit sooner than a flat run.

## Rust API

```rust
use jqtrace::{Options, Plan};
use serde_json::json;

let plan = Plan::compile(".[] | select(.active) | .name")?;
let result = plan.run(json!([{"name":"Ada", "active":true}]), Options::default())?;
assert_eq!(result.output, vec![json!("Ada")]);
assert_eq!(result.stages[1].outputs, 1);
Ok::<(), jqtrace::Error>(())
```

Reuse a compiled plan with different inputs. Each run owns its collector. For one-off queries, use `jqtrace::trace(filter, input)`. The typed result contains:

- `stages` with original expression, half-open UTF-8 byte offsets, input/output counts and omitted sample count. Convert offsets to UTF-16 for VS Code.
- `events` with sampled values in execution order and their stage IDs. Each stage has a link per emission, even when samples are off.
- `output` with the complete final stream, including explicit null and false values.

Match on `Error::Syntax`, `Unsupported`, `Compile`, `Runtime` or `Limit`. Syntax offsets refer to the original filter.

## Replay, diagnostics and lineage

```sh
echo '[{"ok":true}]' | jqtrace --explain --step 2 '.[] | select(.ok == "true")'
echo '[1,false,1]' | jqtrace --lineage 2 --samples 3 '.[] | select(.) | .'
```

Use the built binary at `./target/release/jqtrace` or add it to PATH. Text inspection uses one-based stage and result numbers. It leaves the complete output stream on stdout. JSON, Rust and JavaScript use zero-based indices.

```rust
let trace = jqtrace::trace(".[] | select(.) | .", serde_json::json!([1,false,1]))?;
let mut cursor = trace.replay().unwrap();
cursor.forward(); // select(.)
assert!(cursor.children(1).unwrap().is_empty());
assert_eq!(trace.lineage(1).unwrap()[0].output, 2);
cursor.seek(2);
cursor.backward();
Ok::<(), jqtrace::Error>(())
```

- Cursors borrow a completed trace. Invalid moves return None without moving. Use `ancestry(stage, output)` for intermediate results. In JavaScript, `createReplay(report)` exposes current, forward, backward, seek and lineage.
- Each stage's links array maps an output ordinal to an input ordinal and an optional sample index in events. The first stage consumes one document. The pinned jaq interpreter evaluates the top-level pipeline depth first, so duplicate payloads, fan-out and dropped inputs retain distinct paths. Links cost O(max_events) space independently of sampling. No field-level ancestry inside nested filters is inferred.
- Reports include diagnostics at the first stage that empties a nonempty stream. JQT001 suggests a UTF-8 byte-range edit for a direct select comparing an always-boolean field to the string "true" or "false". JQT002 identifies a field absent from every input object in a simple select. JQT003 reports an empty stream for other cases. Checks use all inputs and never apply an edit automatically. An empty stream can be intentional.

## Resource limits

| Options field | CLI flag | Default | On exhaustion |
| --- | --- | ---: | --- |
| samples | --samples | 20 per stage, 0 in CLI text | Keep counting |
| sample_bytes | --sample-bytes | 1 MiB | Skip samples that do not fit |
| max_events | --max-events | 100,000 | Stop with a limit error |
| output_bytes | --output-bytes | 8 MiB | Stop with a limit error |

Samples are drawn from the first N emissions of each stage. Unsupported intermediate JSON values are omitted. Byte budgets cover compact JSON payloads, excluding metadata and allocation overhead. They do not bound input size, interpreter memory or CPU time. A non-emitting infinite filter can still hang. Run trusted filters only and isolate interactive workloads in a disposable worker or process.

## Browser and Node

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --lib --release --target wasm32-unknown-unknown
node tests/wasm.mjs
python3 -m http.server 8000 --bind 127.0.0.1
```

Open the [browser smoke test](http://127.0.0.1:8000/examples/). The [adapter](examples/trace.mjs) accepts WASM bytes, uses no host imports and executes synchronously.

```js
const trace = await createTracer(bytes)
const result = trace('.[] | . + 1', [2147483647], { samples: 1 })
if (result.error) throw new Error(result.error)
console.log(result.output) // [2147483648]
```

## Compatibility

- jaq 3 supplies run-scoped data and jaq-json 2 promotes overflowing integers to big integers. The native and WASM suites check both signed 32-bit boundaries and multiplication. JavaScript numbers still lose precision outside the safe integer range. The JSON interface does not guarantee arbitrary precision.
- The lexer groups quoted strings and nested blocks. Each top-level stage is parsed and instrumented with an identity observer. Group scope and control-flow constructs such as `as`, `if` and `reduce` in parentheses. Flat mode treats nested pipelines as opaque. The name `__jqtrace_emit` is reserved.
- The runtime is jaq. Official jq is an optional comparison tool. The WASM target lacks a system clock, so `now` reports an execution error. The API and report format are experimental.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node tests/jq.mjs # requires jq on PATH
```

The [shared cases](tests/cases.json) compare expected outputs and stage counts with instrumented execution. Native Rust and Node also compare the original jaq filter against the traced one. The official jq check compares final values only.

MIT · [License](LICENSE)
