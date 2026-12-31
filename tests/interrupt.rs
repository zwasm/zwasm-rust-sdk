//! `Store::interrupt_handle` is what makes `TrapKind::Interrupted` reachable:
//! without it the kind is public but nothing in this crate can produce it.
//!
//! Most tests raise the interrupt from a host function the guest calls, so the
//! guest is running when it arrives and no test depends on a sleep. Two use a
//! second thread, because that is what the handle is for.

use std::time::{Duration, Instant};

use zwasm_sdk::{
    Engine, EngineKind, Error, Extern, Func, Instance, InterruptHandle, Module, Store, TrapKind,
    Val, WasiConfig,
};

// (module
//   (import "env" "raise" (func $raise))
//   (func (export "spin") (loop $l (br $l)))
//   (func (export "raise_then_spin") (call $raise) (loop $l (br $l)))
//   (func (export "count") (param $n i32) (result i32) (local $i i32)
//     (block $done (loop $l
//       (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
//       (local.set $i (i32.add (local.get $i) (i32.const 1)))
//       (br $l)))
//     (local.get $i)))
const SPINS: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x09, 0x02, 0x60, 0x00, 0x00, 0x60, 0x01,
    0x7f, 0x01, 0x7f, 0x02, 0x0d, 0x01, 0x03, 0x65, 0x6e, 0x76, 0x05, 0x72, 0x61, 0x69, 0x73, 0x65,
    0x00, 0x00, 0x03, 0x04, 0x03, 0x00, 0x00, 0x01, 0x07, 0x22, 0x03, 0x04, 0x73, 0x70, 0x69, 0x6e,
    0x00, 0x01, 0x0f, 0x72, 0x61, 0x69, 0x73, 0x65, 0x5f, 0x74, 0x68, 0x65, 0x6e, 0x5f, 0x73, 0x70,
    0x69, 0x6e, 0x00, 0x02, 0x05, 0x63, 0x6f, 0x75, 0x6e, 0x74, 0x00, 0x03, 0x0a, 0x30, 0x03, 0x07,
    0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x0b, 0x09, 0x00, 0x10, 0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b,
    0x0b, 0x1c, 0x01, 0x01, 0x7f, 0x02, 0x40, 0x03, 0x40, 0x20, 0x01, 0x20, 0x00, 0x4f, 0x0d, 0x01,
    0x20, 0x01, 0x41, 0x01, 0x6a, 0x21, 0x01, 0x0c, 0x00, 0x0b, 0x0b, 0x20, 0x01, 0x0b,
];

// (module (func (export "spin") (loop $l (br $l))))
const SPINNER: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x04, 0x01, 0x60, 0x00, 0x00, 0x03, 0x02,
    0x01, 0x00, 0x07, 0x08, 0x01, 0x04, 0x73, 0x70, 0x69, 0x6e, 0x00, 0x00, 0x0a, 0x09, 0x01, 0x07,
    0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x0b,
];

// (module
//   (import "b" "spin" (func $spin))
//   (import "env" "raise" (func $raise))
//   (func (export "run") (call $raise) (call $spin)))
const CALLS_THE_SPINNER: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x04, 0x01, 0x60, 0x00, 0x00, 0x02, 0x16,
    0x02, 0x01, 0x62, 0x04, 0x73, 0x70, 0x69, 0x6e, 0x00, 0x00, 0x03, 0x65, 0x6e, 0x76, 0x05, 0x72,
    0x61, 0x69, 0x73, 0x65, 0x00, 0x00, 0x03, 0x02, 0x01, 0x00, 0x07, 0x07, 0x01, 0x03, 0x72, 0x75,
    0x6e, 0x00, 0x02, 0x0a, 0x08, 0x01, 0x06, 0x00, 0x10, 0x01, 0x10, 0x00, 0x0b,
];

// A preview1 clock subscription at address 0, waiting 10 s on the monotonic
// clock; the event is written at 64.
//
// (module
//   (import "wasi_snapshot_preview1" "poll_oneoff"
//     (func $poll (param i32 i32 i32 i32) (result i32)))
//   (memory (export "memory") 1)
//   (func (export "sleep") (result i32)
//     (i32.store8 (i32.const 8) (i32.const 0))
//     (i32.store (i32.const 16) (i32.const 1))
//     (i64.store (i32.const 24) (i64.const 10000000000))
//     (call $poll (i32.const 0) (i32.const 64) (i32.const 1) (i32.const 128))))
const SLEEPS: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x0d, 0x02, 0x60, 0x04, 0x7f, 0x7f, 0x7f,
    0x7f, 0x01, 0x7f, 0x60, 0x00, 0x01, 0x7f, 0x02, 0x26, 0x01, 0x16, 0x77, 0x61, 0x73, 0x69, 0x5f,
    0x73, 0x6e, 0x61, 0x70, 0x73, 0x68, 0x6f, 0x74, 0x5f, 0x70, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77,
    0x31, 0x0b, 0x70, 0x6f, 0x6c, 0x6c, 0x5f, 0x6f, 0x6e, 0x65, 0x6f, 0x66, 0x66, 0x00, 0x00, 0x03,
    0x02, 0x01, 0x01, 0x05, 0x03, 0x01, 0x00, 0x01, 0x07, 0x12, 0x02, 0x06, 0x6d, 0x65, 0x6d, 0x6f,
    0x72, 0x79, 0x02, 0x00, 0x05, 0x73, 0x6c, 0x65, 0x65, 0x70, 0x00, 0x01, 0x0a, 0x29, 0x01, 0x27,
    0x00, 0x41, 0x08, 0x41, 0x00, 0x3a, 0x00, 0x00, 0x41, 0x10, 0x41, 0x01, 0x36, 0x02, 0x00, 0x41,
    0x18, 0x42, 0x80, 0xc8, 0xaf, 0xa0, 0x25, 0x37, 0x03, 0x00, 0x41, 0x00, 0x41, 0xc0, 0x00, 0x41,
    0x01, 0x41, 0x80, 0x01, 0x10, 0x00, 0x0b,
];

/// `Instance::new`, then each engine forced.
const KINDS: [Option<EngineKind>; 3] = [None, Some(EngineKind::Jit), Some(EngineKind::Interp)];

/// What a loop is given so that a test fails where a broken interrupt would
/// otherwise hang it. A raised interrupt is seen long before this runs out.
const BACKSTOP: u64 = 1_000_000;

fn instantiate(
    store: &mut Store,
    wasm: &[u8],
    imports: &[Extern],
    kind: Option<EngineKind>,
) -> Instance {
    let module = Module::new(store, wasm).unwrap();
    match kind {
        Some(kind) => Instance::new_with_engine(store, &module, imports, kind).unwrap(),
        None => Instance::new(store, &module, imports).unwrap(),
    }
}

/// A host function that raises the store's interrupt.
fn raise(store: &mut Store) -> Func {
    let handle = store.interrupt_handle();
    Func::new(store, &[], &[], move |_, _| {
        handle.interrupt();
        Ok(())
    })
    .unwrap()
}

/// A store holding one instance of `SPINS` on `kind`.
fn spins(kind: Option<EngineKind>) -> (Store, Instance) {
    let engine = Engine::new().unwrap();
    let mut store = Store::new(&engine).unwrap();
    let raise = raise(&mut store);
    let instance = instantiate(&mut store, SPINS, &[raise.into()], kind);
    (store, instance)
}

fn call(store: &mut Store, instance: &Instance, export: &str) -> Result<(), Error> {
    let f = instance.get_func(store, export).unwrap();
    f.call(store, &[], &mut [])
}

fn count(store: &mut Store, instance: &Instance, n: i32) -> Result<Val, Error> {
    let f = instance.get_func(store, "count").unwrap();
    let mut results = [Val::I32(0)];
    f.call(store, &[Val::I32(n)], &mut results)?;
    Ok(results[0])
}

// The issue's first acceptance criterion. The budget is not a backstop here:
// it has to outlast the 50 ms, and on a broken interrupt the test fails after
// it rather than never.
#[test]
fn a_looping_guest_interrupted_from_another_thread_traps_with_interrupted() {
    for kind in KINDS {
        let (mut store, instance) = spins(kind);
        instance.set_fuel(&mut store, 20_000_000_000);

        let handle = store.interrupt_handle();
        let other = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            handle.interrupt();
        });
        let err = call(&mut store, &instance, "spin").expect_err("the loop has no exit");
        other.join().unwrap();

        assert_eq!(err.trap_kind(), Some(TrapKind::Interrupted), "on {kind:?}");
    }
}

// The issue's second acceptance criterion. Each `assert_not_send` compiles
// only while its type is not `Send`: were it `Send`, both impls would apply and
// the `_` could not be inferred.
#[test]
fn the_handle_crosses_threads_and_the_store_does_not() {
    fn assert_send_sync_clone<T: Send + Sync + Clone>() {}
    assert_send_sync_clone::<InterruptHandle>();

    trait AmbiguousIfSend<A> {
        fn assert_not_send() {}
    }
    impl<T: ?Sized> AmbiguousIfSend<()> for T {}
    impl<T: ?Sized + Send> AmbiguousIfSend<u8> for T {}

    <Store as AmbiguousIfSend<_>>::assert_not_send();
    <Instance as AmbiguousIfSend<_>>::assert_not_send();
}

#[test]
fn an_interrupt_raised_by_a_host_call_stops_the_guest_that_made_it() {
    for kind in KINDS {
        let (mut store, instance) = spins(kind);
        instance.set_fuel(&mut store, BACKSTOP);

        let err = call(&mut store, &instance, "raise_then_spin").unwrap_err();
        assert_eq!(err.trap_kind(), Some(TrapKind::Interrupted), "on {kind:?}");
    }
}

// Nothing lowers the interrupt but `clear_interrupt`, so a watchdog that fires
// between two calls is not lost. 100,000 iterations, because a guest sees the
// interrupt at its next poll and a loop that ends before one returns normally.
#[test]
fn an_interrupt_stays_raised_until_it_is_cleared() {
    for kind in KINDS {
        let (mut store, instance) = spins(kind);
        store.interrupt_handle().interrupt();

        for _ in 0..2 {
            let err = count(&mut store, &instance, 100_000).unwrap_err();
            assert_eq!(err.trap_kind(), Some(TrapKind::Interrupted), "on {kind:?}");
        }

        store.clear_interrupt();
        let got = count(&mut store, &instance, 100_000).unwrap();
        assert_eq!(got, Val::I32(100_000), "on {kind:?}");
    }
}

// zwasm keeps the request on each instance, and a store that was interrupted
// before it had one would otherwise run its first guest to the end.
#[test]
fn an_interrupt_raised_before_an_instance_exists_reaches_it() {
    for kind in KINDS {
        let engine = Engine::new().unwrap();
        let mut store = Store::new(&engine).unwrap();
        store.interrupt_handle().interrupt();

        let raise = raise(&mut store);
        let instance = instantiate(&mut store, SPINS, &[raise.into()], kind);
        let err = count(&mut store, &instance, 100_000).unwrap_err();
        assert_eq!(err.trap_kind(), Some(TrapKind::Interrupted), "on {kind:?}");

        store.clear_interrupt();
        let later = instantiate(&mut store, SPINNER, &[], kind);
        later.set_fuel(&mut store, BACKSTOP);
        let err = call(&mut store, &later, "spin").unwrap_err();
        assert_eq!(err.trap_kind(), Some(TrapKind::OutOfFuel), "on {kind:?}");
    }
}

// The loop is in another instance than the one called. zwasm's request is per
// instance, and one on the caller alone leaves this guest running.
#[test]
fn an_interrupt_reaches_a_guest_looping_in_an_instance_it_imported_from() {
    for kind in KINDS {
        let engine = Engine::new().unwrap();
        let mut store = Store::new(&engine).unwrap();
        let spinner = instantiate(&mut store, SPINNER, &[], kind);
        spinner.set_fuel(&mut store, BACKSTOP);
        let spin = spinner.get_func(&mut store, "spin").unwrap();
        let raise = raise(&mut store);
        let caller = instantiate(
            &mut store,
            CALLS_THE_SPINNER,
            &[spin.into(), raise.into()],
            kind,
        );

        let err = call(&mut store, &caller, "run").unwrap_err();
        assert_eq!(err.trap_kind(), Some(TrapKind::Interrupted), "on {kind:?}");
    }
}

// What a container asked to stop looks like: the guest is not computing, it
// is asleep in the host.
#[test]
fn a_guest_asleep_in_a_wasi_clock_wait_is_interrupted() {
    for kind in KINDS {
        let engine = Engine::new().unwrap();
        let mut store = Store::new(&engine).unwrap();
        store.set_wasi(WasiConfig::new().unwrap());
        let instance = instantiate(&mut store, SLEEPS, &[], kind);
        let sleep = instance.get_func(&mut store, "sleep").unwrap();

        let handle = store.interrupt_handle();
        let other = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            handle.interrupt();
        });
        let started = Instant::now();
        let err = sleep
            .call(&mut store, &[], &mut [Val::I32(0)])
            .expect_err("the wait is cut short");
        other.join().unwrap();

        assert_eq!(err.trap_kind(), Some(TrapKind::Interrupted), "on {kind:?}");
        assert!(started.elapsed() < Duration::from_secs(5), "on {kind:?}");
    }
}

// The handle holds no instance alive. After the store is gone it has nothing
// to reach, and must not reach for what was freed.
#[test]
fn a_handle_that_outlives_its_store_does_nothing() {
    let (store, _instance) = spins(None);
    let handle = store.interrupt_handle();
    let elsewhere = handle.clone();
    drop(store);

    handle.interrupt();
    std::thread::spawn(move || elsewhere.interrupt())
        .join()
        .unwrap();
}
