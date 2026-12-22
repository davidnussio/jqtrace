#![allow(unsafe_code)] // The exported function names are part of the WASM ABI.
//! The host writes a UTF-8 JSON request, calls execute, then copies the
//! response before calling prepare again. Only the I/O buffer survives a run.
use super::*;
use serde_json::json;
use std::cell::RefCell;

thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn prepare(len: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|b| {
        b.resize(len, 0);
        b.as_mut_ptr()
    })
}

#[derive(Deserialize)]
struct Request {
    filter: String,
    input: Value,
    #[serde(default)]
    options: Options,
    #[serde(default)]
    baseline: bool,
    #[serde(default)]
    nested: bool,
}

fn handle(request: Request) -> Result<Value, Error> {
    if request.baseline {
        return runtime::baseline(&request.filter, request.input)
            .map(|output| json!({"output":output}));
    }
    let compile = if request.nested {
        Plan::compile_nested
    } else {
        Plan::compile
    };
    let trace = compile(&request.filter)?.run(request.input, request.options)?;
    Ok(json!(trace))
}

#[no_mangle]
pub extern "C" fn execute() -> usize {
    BUFFER.with_borrow_mut(|b| {
        let result = match serde_json::from_slice(b) {
            Ok(request) => {
                handle(request).unwrap_or_else(|e| json!({"error":e.to_string(),"detail":e}))
            }
            Err(e) => json!({"error":e.to_string(),"detail":{"kind":"request"}}),
        };
        *b = result.to_string().into_bytes();
        b.len()
    })
}

#[no_mangle]
pub extern "C" fn response() -> *const u8 {
    BUFFER.with_borrow(|b| b.as_ptr())
}
