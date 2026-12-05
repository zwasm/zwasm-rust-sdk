//! Who serves a `wasi_snapshot_preview1` import: the WASI host or a slot.
//!
//! zwasm binds a WASI import by position like any other. An extern in its slot
//! is what the guest calls, and the store's WASI host serves only a slot that
//! lies past the end of `imports`. `&[Extern]` has no empty slot, so the host
//! can serve only the WASI imports after the module's last other import (#85).
//!
//! The first test is the case that works. The other two are the gap, pinned so
//! that the doc on `Instance::new` cannot drift from them and a fix has
//! something to turn over.

use std::cell::Cell;
use std::rc::Rc;

use zwasm_sdk::{
    Engine, EngineKind, Error, Extern, Func, Instance, Module, Store, Val, ValType, WasiConfig,
};

// Both modules share this body, and differ only in the order of the imports:
//
//   (memory (export "memory") 1)
//   (func (export "run") (result i32)
//     (call $log (i32.const 7))
//     (drop (call $sizes (i32.const 0) (i32.const 4)))
//     (i32.load (i32.const 0)))
//
// `run` returns the argc that `args_sizes_get` wrote, or 0 if nothing wrote it.

// (import "wasi_snapshot_preview1" "args_sizes_get"
//   (func $sizes (param i32 i32) (result i32)))
// (import "env" "log" (func $log (param i32)))
const WASI_FIRST: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x0f, 0x03, 0x60, 0x02, 0x7f, 0x7f, 0x01,
    0x7f, 0x60, 0x01, 0x7f, 0x00, 0x60, 0x00, 0x01, 0x7f, 0x02, 0x33, 0x02, 0x16, 0x77, 0x61, 0x73,
    0x69, 0x5f, 0x73, 0x6e, 0x61, 0x70, 0x73, 0x68, 0x6f, 0x74, 0x5f, 0x70, 0x72, 0x65, 0x76, 0x69,
    0x65, 0x77, 0x31, 0x0e, 0x61, 0x72, 0x67, 0x73, 0x5f, 0x73, 0x69, 0x7a, 0x65, 0x73, 0x5f, 0x67,
    0x65, 0x74, 0x00, 0x00, 0x03, 0x65, 0x6e, 0x76, 0x03, 0x6c, 0x6f, 0x67, 0x00, 0x01, 0x03, 0x02,
    0x01, 0x02, 0x05, 0x03, 0x01, 0x00, 0x01, 0x07, 0x10, 0x02, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72,
    0x79, 0x02, 0x00, 0x03, 0x72, 0x75, 0x6e, 0x00, 0x02, 0x0a, 0x14, 0x01, 0x12, 0x00, 0x41, 0x07,
    0x10, 0x01, 0x41, 0x00, 0x41, 0x04, 0x10, 0x00, 0x1a, 0x41, 0x00, 0x28, 0x02, 0x00, 0x0b,
];

// (import "env" "log" (func $log (param i32)))
// (import "wasi_snapshot_preview1" "args_sizes_get"
//   (func $sizes (param i32 i32) (result i32)))
const WASI_LAST: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x0f, 0x03, 0x60, 0x01, 0x7f, 0x00, 0x60,
    0x02, 0x7f, 0x7f, 0x01, 0x7f, 0x60, 0x00, 0x01, 0x7f, 0x02, 0x33, 0x02, 0x03, 0x65, 0x6e, 0x76,
    0x03, 0x6c, 0x6f, 0x67, 0x00, 0x00, 0x16, 0x77, 0x61, 0x73, 0x69, 0x5f, 0x73, 0x6e, 0x61, 0x70,
    0x73, 0x68, 0x6f, 0x74, 0x5f, 0x70, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x31, 0x0e, 0x61, 0x72,
    0x67, 0x73, 0x5f, 0x73, 0x69, 0x7a, 0x65, 0x73, 0x5f, 0x67, 0x65, 0x74, 0x00, 0x01, 0x03, 0x02,
    0x01, 0x02, 0x05, 0x03, 0x01, 0x00, 0x01, 0x07, 0x10, 0x02, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72,
    0x79, 0x02, 0x00, 0x03, 0x72, 0x75, 0x6e, 0x00, 0x02, 0x0a, 0x14, 0x01, 0x12, 0x00, 0x41, 0x07,
    0x10, 0x00, 0x41, 0x00, 0x41, 0x04, 0x10, 0x01, 0x1a, 0x41, 0x00, 0x28, 0x02, 0x00, 0x0b,
];

/// The WASI host is given this many arguments, so an argc of 3 is its answer.
const ARGS: &[&str] = &["prog", "a", "b"];

/// Which slots `imports` carries. `log` is always the embedder's.
enum Slots {
    /// `[log]`.
    Log,
    /// `[stub, log]`, where `stub` stands in for `args_sizes_get`, writes
    /// nothing and returns success.
    StubThenLog,
}

/// What one run observed.
#[derive(Debug, PartialEq)]
struct Seen {
    /// What `run` returned.
    argc: i32,
    /// The argument `log` was called with, 0 if it was not called.
    logged: i32,
    /// Whether the stub was called.
    stub_called: bool,
}

/// Instantiates `wasm` in a store that has a WASI host and calls `run`.
/// `kind` is `None` for `Instance::new`.
fn run(wasm: &[u8], slots: Slots, kind: Option<EngineKind>) -> Result<Seen, Error> {
    let engine = Engine::new().unwrap();
    let mut store = Store::new(&engine).unwrap();
    let mut config = WasiConfig::new().unwrap();
    config.set_args(ARGS).unwrap();
    store.set_wasi(config);
    let module = Module::new(&mut store, wasm).unwrap();

    let logged = Rc::new(Cell::new(0));
    let log = {
        let logged = Rc::clone(&logged);
        Func::new(&mut store, &[ValType::I32], &[], move |params, _| {
            if let Val::I32(v) = params[0] {
                logged.set(v);
            }
            Ok(())
        })
        .unwrap()
    };

    let stub_called = Rc::new(Cell::new(false));
    let imports: Vec<Extern> = match slots {
        Slots::Log => vec![log.into()],
        Slots::StubThenLog => {
            let stub_called = Rc::clone(&stub_called);
            let stub = Func::new(
                &mut store,
                &[ValType::I32, ValType::I32],
                &[ValType::I32],
                move |_, results| {
                    stub_called.set(true);
                    results[0] = Val::I32(0);
                    Ok(())
                },
            )
            .unwrap();
            vec![stub.into(), log.into()]
        }
    };

    let instance = match kind {
        Some(kind) => Instance::new_with_engine(&mut store, &module, &imports, kind)?,
        None => Instance::new(&mut store, &module, &imports)?,
    };
    let func = instance.get_func(&mut store, "run").unwrap();
    let mut results = [Val::I32(-1)];
    func.call(&mut store, &[], &mut results)?;
    let argc = match results[0] {
        Val::I32(v) => v,
        other => panic!("run returned {other:?}"),
    };
    Ok(Seen {
        argc,
        logged: logged.get(),
        stub_called: stub_called.get(),
    })
}

/// `Instance::new`, then each engine forced.
const KINDS: [Option<EngineKind>; 3] = [None, Some(EngineKind::Jit), Some(EngineKind::Interp)];

#[test]
fn a_wasi_import_after_the_last_other_import_is_served_by_the_wasi_host() {
    for kind in KINDS {
        let seen = run(WASI_LAST, Slots::Log, kind).unwrap();
        assert_eq!(
            seen,
            Seen {
                argc: ARGS.len() as i32,
                logged: 7,
                stub_called: false,
            },
            "on {kind:?}"
        );
    }
}

// The slot is not skipped for being a WASI import: what the embedder put there
// is what the guest calls, and the WASI host is not asked.
#[test]
fn an_extern_in_a_wasi_imports_slot_is_called_in_place_of_the_wasi_host() {
    for kind in KINDS {
        let seen = run(WASI_FIRST, Slots::StubThenLog, kind).unwrap();
        assert_eq!(
            seen,
            Seen {
                argc: 0,
                logged: 7,
                stub_called: true,
            },
            "on {kind:?}"
        );
    }
}

// The gap (#85). `log` lands in `args_sizes_get`'s slot, where its type does
// not match, and there is no value to put there that means "the WASI host".
#[test]
fn a_wasi_import_before_another_import_cannot_be_left_to_the_wasi_host() {
    for kind in KINDS {
        let err = run(WASI_FIRST, Slots::Log, kind)
            .expect_err("`log` sits in the slot of a function of another type");
        assert!(
            matches!(err, Error::Message(_)),
            "on {kind:?}: unexpected error {err:?}"
        );
    }
}
