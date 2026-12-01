//! Spike: three ways a Rust NX core can hand a UI to a host, for timing in a browser.
//!
//! - `json`: today's runtime evaluates the page, the value goes to JS as JSON, and JS diffs it
//!   against the last one and patches the DOM.
//! - `ops`: today's runtime evaluates the page, Rust diffs the value against a mirror of what
//!   the host shows and writes a binary mutation stream, and a small JS applier runs it.
//! - `tmpl`: no evaluation at all. A hand-written template-with-holes core, standing in for a
//!   runtime that keeps static structure as templates and knows which holes changed, writes the
//!   mutation stream directly. It is the floor for the wasm route.

pub mod data;
pub mod ops;
pub mod reactive;

use data::Rows;
use nx_ir_runtime::{Program, RuntimeOptions};
use nx_value::NxValue;
use ops::{Mirror, OpWriter};
use std::cell::RefCell;

struct State {
    program: Option<Program>,
    rows: Rows,
    rendered: Option<NxValue>,
    json: String,
    writer: OpWriter,
    mirror: Option<Mirror>,
    root_parent: u32,
    tmpl: ops::TemplateCore,
    rx: reactive::Reactive,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        program: None,
        rows: Rows::default(),
        rendered: None,
        json: String::new(),
        writer: OpWriter::default(),
        mirror: None,
        root_parent: 0,
        tmpl: ops::TemplateCore::default(),
        rx: reactive::Reactive::default(),
    });
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

#[no_mangle]
pub extern "C" fn nx_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Loads an image (one module plus the bundled prelude).
///
/// # Safety
/// `ptr` must point to `len` bytes the module allocated with `nx_alloc`.
#[no_mangle]
pub unsafe extern "C" fn nx_load(ptr: *mut u8, len: usize) -> u32 {
    let bytes = Vec::from_raw_parts(ptr, len, len);
    match Program::prepare(bytes) {
        Ok(program) => {
            with(|s| s.program = Some(program));
            1
        }
        Err(_) => 0,
    }
}

// ---- The data the page shows. The runtime owns it, as the design under discussion would. ----

/// Starts the data over: same ids and labels as a fresh page.
#[no_mangle]
pub extern "C" fn nx_data_reset() {
    with(|s| s.rows = Rows::default());
}

#[no_mangle]
pub extern "C" fn nx_data_create(count: u32) {
    with(|s| s.rows.create(count as usize));
}

#[no_mangle]
pub extern "C" fn nx_data_append(count: u32) {
    with(|s| s.rows.append(count as usize));
}

#[no_mangle]
pub extern "C" fn nx_data_update10() {
    with(|s| s.rows.update_every_10th());
}

#[no_mangle]
pub extern "C" fn nx_data_select(index: u32) {
    with(|s| s.rows.select(index as usize));
}

#[no_mangle]
pub extern "C" fn nx_data_swap() {
    with(|s| s.rows.swap());
}

#[no_mangle]
pub extern "C" fn nx_data_clear() {
    with(|s| s.rows.clear());
}

// ---- Evaluation with today's runtime. ----

/// Evaluates `page(selected, rows)`. Returns 1 on success.
#[no_mangle]
pub extern "C" fn nx_eval() -> u32 {
    with(|s| {
        let program = s.program.as_ref().expect("a loaded program");
        let args = [NxValue::Int(s.rows.selected), s.rows.to_value()];
        match program.evaluate_function("page", &args, &RuntimeOptions::default()) {
            Ok(value) => {
                s.rendered = Some(value);
                1
            }
            Err(_) => 0,
        }
    })
}

/// Writes the last evaluation as JSON; returns its length. `nx_json_ptr` gives where.
#[no_mangle]
pub extern "C" fn nx_json() -> u32 {
    with(|s| {
        s.json = s.rendered.as_ref().unwrap().to_json_string().unwrap();
        s.json.len() as u32
    })
}

#[no_mangle]
pub extern "C" fn nx_json_ptr() -> *const u8 {
    with(|s| s.json.as_ptr())
}

/// Diffs the last evaluation against the mirror and writes the mutation stream.
#[no_mangle]
pub extern "C" fn nx_diff_ops() -> u32 {
    with(|s| {
        let State {
            rendered,
            writer,
            mirror,
            root_parent,
            ..
        } = s;
        writer.begin();
        let value = rendered.as_ref().unwrap();
        match mirror {
            None => {
                let built = Mirror::build(value, writer);
                writer.append(*root_parent, built.id());
                *mirror = Some(built);
            }
            Some(old) => {
                old.diff(value, writer, *root_parent);
            }
        }
        writer.finish()
    })
}

/// Forgets the mirror (the host cleared its container).
#[no_mangle]
pub extern "C" fn nx_reset_mirror() {
    with(|s| {
        s.mirror = None;
        s.writer.reset();
    });
}

// ---- The template-with-holes core. ----

#[no_mangle]
pub extern "C" fn nx_tmpl_render() -> u32 {
    with(|s| {
        let State {
            rows,
            writer,
            tmpl,
            root_parent,
            ..
        } = s;
        writer.begin();
        tmpl.sync(rows, writer, *root_parent);
        writer.finish()
    })
}

#[no_mangle]
pub extern "C" fn nx_tmpl_reset() {
    with(|s| {
        s.tmpl = ops::TemplateCore::default();
        s.writer.reset();
    });
}

#[no_mangle]
pub extern "C" fn nx_buf_ptr() -> *const u32 {
    with(|s| s.writer.ptr())
}

// ---- The interpreter variant: templates as data, hole expressions interpreted under a reactive graph. ----

fn rx_op(f: impl FnOnce(&mut reactive::Reactive, &mut OpWriter)) -> u32 {
    with(|s| {
        let State {
            rx,
            writer,
            root_parent,
            ..
        } = s;
        writer.begin();
        rx.begin(writer, *root_parent);
        f(rx, writer);
        writer.finish()
    })
}

#[no_mangle]
pub extern "C" fn nx_rx_reset() {
    with(|s| {
        s.rx = reactive::Reactive::default();
        s.writer.reset();
    });
}

#[no_mangle]
pub extern "C" fn nx_rx_start() -> u32 {
    rx_op(|_, _| {})
}

#[no_mangle]
pub extern "C" fn nx_rx_create(count: u32) -> u32 {
    rx_op(|rx, w| rx.create(count as usize, w))
}

#[no_mangle]
pub extern "C" fn nx_rx_append(count: u32) -> u32 {
    rx_op(|rx, w| rx.append(count as usize, w))
}

#[no_mangle]
pub extern "C" fn nx_rx_update10() -> u32 {
    rx_op(|rx, w| rx.update10(w))
}

#[no_mangle]
pub extern "C" fn nx_rx_select(index: u32) -> u32 {
    rx_op(|rx, w| rx.select(index as usize, w))
}

#[no_mangle]
pub extern "C" fn nx_rx_swap() -> u32 {
    rx_op(|rx, w| rx.swap(w))
}

#[no_mangle]
pub extern "C" fn nx_rx_clear() -> u32 {
    rx_op(|rx, w| rx.clear(w))
}
