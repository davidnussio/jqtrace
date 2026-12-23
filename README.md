# jqtrace

[![CI](https://github.com/davidnussio/jqtrace/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/davidnussio/jqtrace/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Which pipe dropped my record?** jqtrace is a visual debugger for jq filters. Step through each pipe, see the records it dropped and follow any result back to its source.

**[Try it in your browser](https://jq.dambox.ch/debugger)**. Nothing to install, and your JSON stays on your device.

![The first step inside map drops cancelled order B202](docs/nested-map.png)

To reproduce this view, choose **Nested map**, select the `map` stage and click **Step into map**. Three orders go in and two come out. B202 is marked **Dropped** in Records. Click **Pen** in the results to see where its total of 48 came from.

## Why

A jq filter can be valid, exit without an error and still print nothing:

```sh
echo '[{"name":"Ada","active":true},{"name":"Lin","active":false}]' |
  jqtrace --explain '.[] | select(.active == "true") | .name'
```

```text
01  1 → 2  .[]
02  2 → 0  select(.active == "true")
    JQT001  .active was boolean in every input (2 checked), but the comparison uses a string.
    Try: .[] | select(.active == true) | .name
03  0 → 0  .name
```

The counts show where the stream went empty. The filter runs once, and you don't have to add `debug` calls to it.

## Use it

- **Browser:** open the [debugger](https://jq.dambox.ch/debugger).
- **VS Code:** click **Debug** above a query in [jq Playground](https://github.com/davidnussio/vscode-jq-playground).
- **Command line:** download a binary from [Releases](https://github.com/davidnussio/jqtrace/releases), or build it with stable Rust:

  ```sh
  cargo install --locked --git https://github.com/davidnussio/jqtrace
  ```

- **Rust or JavaScript:** see the [Rust API](docs/reference.md#rust-api) and the [WASM adapter](docs/reference.md#browser-and-node).

More things to try on the command line:

```sh
# Show up to two values per stage
echo '[1,2,3]' | jqtrace --samples 2 '.[] | . * 2'

# Trace the second result back through the pipeline
echo '[1,false,1]' | jqtrace --lineage 2 --samples 3 '.[] | select(.) | .'

# Step inside map
echo '[{"active":true,"name":"Ada"},{"active":false,"name":"Lin"}]' |
  jqtrace --nested 'map(select(.active) | .name)'
```

Results go to stdout and the trace goes to stderr. `--format json` writes one complete report.

## Good to know

- **It runs jaq, not jq.** [jaq](https://github.com/01mf02/jaq) is a jq implementation in Rust. Results can differ from jq, for example with very large numbers.
- **It is made for small samples.** The web debugger accepts up to 1 MiB of filter and input, 10,000 emitted values and five seconds per run.
- **Some filters stay opaque.** You can step into standalone `map(f)`, `[f]` and `(a | b)` stages, but not into pipelines inside predicates or object fields.
- **Use filters you trust.** The CLI has no timeout, so an infinite filter can hang.
- **It is experimental.** The API and report format can still change.

The [reference](docs/reference.md) covers limits, diagnostics, lineage and compatibility.

## The jq Playground suite

| Tool | Use it to |
| --- | --- |
| [jq Playground for VS Code](https://github.com/davidnussio/vscode-jq-playground) | Write and run jq filters in notebooks next to your code |
| **jqtrace** (this repo) | Find the pipe that dropped a record |
| [lazyjq](https://github.com/davidnussio/lazyjq) | Explore JSON from the keyboard in your terminal |

Just need to run a filter? Try the [online jq playground](https://jq.dambox.ch/playground).

## Contributing

Found a filter that jqtrace gets wrong? [Open an issue](https://github.com/davidnussio/jqtrace/issues) with the filter and a small JSON sample. Remove any private data first.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
node tests/jq.mjs # requires jq on PATH
```

If jqtrace helped you find a missing record, a star helps other people find it too.

## License

[MIT](LICENSE)
