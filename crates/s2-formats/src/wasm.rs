//! Single-threaded buffer exchange. JS copies the output before the next invocation.
use std::cell::RefCell;
#[derive(Default)]
struct Buffers {
    input: Vec<u8>,
    report: Vec<u8>,
    rgba: Vec<u8>,
}
thread_local! { static STATE:RefCell<Buffers>=RefCell::default(); }

#[unsafe(no_mangle)]
pub extern "C" fn prepare(size: usize) -> *mut u8 {
    STATE.with_borrow_mut(|b| {
        *b = Buffers::default();
        if size > crate::MAX_BLOCK_BYTES {
            return std::ptr::null_mut();
        }
        b.input.resize(size, 0);
        b.input.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn decode(text: bool) -> usize {
    STATE.with_borrow_mut(|b| {
        let (report, rgba) = crate::inspect(&b.input, text).unwrap_or_else(|e| {
            (
                serde_json::json!({"error":e.to_string()}).to_string(),
                vec![],
            )
        });
        b.report = report.into_bytes();
        b.rgba = rgba;
        b.report.len()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn report() -> *const u8 {
    STATE.with_borrow(|b| b.report.as_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn pixels() -> *const u8 {
    STATE.with_borrow(|b| b.rgba.as_ptr())
}
