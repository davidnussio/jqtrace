#![allow(unsafe_code)] // Export names are fixed by the spike ABI.
//! Minimal spike ABI. The host writes UTF-8 JSON, calls execute, then copies
//! the response before calling prepare again. No WASI or JS glue required.
use super::*;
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

#[no_mangle]
pub extern "C" fn execute() -> usize {
    BUFFER.with_borrow_mut(|b| {
        let result = serde_json::from_slice::<Value>(b)
            .map_err(|e| e.to_string())
            .and_then(|mut request| {
                let input = request.get_mut("input").ok_or("missing input")?.take();
                let filter = request["filter"].as_str().ok_or("missing filter")?;
                if request["baseline"] == true {
                    return run(filter, input, false).map(|output| json!({"output":output}));
                }
                trace(filter, input)
            });
        *b = result
            .unwrap_or_else(|error| json!({"error":error}))
            .to_string()
            .into_bytes();
        b.len()
    })
}

#[no_mangle]
pub extern "C" fn response() -> *const u8 {
    BUFFER.with_borrow(|b| b.as_ptr())
}
