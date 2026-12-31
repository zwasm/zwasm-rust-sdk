use std::sync::{atomic::AtomicU64, Arc, Mutex, MutexGuard, PoisonError};

use zwasm_sys as sys;

use crate::{
    engine::Engine,
    error::{non_null, Error},
    wasi::WasiConfig,
};

static NEXT_STORE_ID: AtomicU64 = AtomicU64::new(0);

/// Runtime state for one thread, wrapping `wasm_store_t`.
///
/// The store owns everything created through it: modules, instances, functions,
/// memories, globals and tables. The other types are `Copy` handles naming an
/// object inside a store, so using one means passing the store back in, and the
/// borrow checker keeps every use inside the store's lifetime:
///
/// ```compile_fail
/// # use zwasm_sdk::{engine::Engine, store::Store, module::Module, instance::Instance, val::Val};
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let wasm: &[u8] = &[0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
/// let engine = Engine::new()?;
/// let mut store = Store::new(&engine)?;
/// let module = Module::new(&mut store, wasm)?;
/// let instance = Instance::new(&mut store, &module, &[])?;
/// drop(store);
/// instance.get_func(&mut store, "f"); // error: borrow of moved value
/// # Ok(())
/// # }
/// ```
///
/// This is wasmtime's ownership model. zwasm resolves every deallocation through
/// store and engine back-pointers, so the store deletes its children first and
/// itself last, and keeps its [`Engine`] alive until after that.
///
/// A store is neither `Send` nor `Sync`. The confinement is not per store but
/// per process — see [`Engine`] — so keeping a store on one thread is necessary
/// rather than sufficient.
///
/// There is no `Default`, because a store needs an [`Engine`], and engines are
/// meant to be created once and shared rather than made as a side effect.
pub struct Store {
    pub(crate) ptr: *mut sys::wasm_store_t,
    pub(crate) id: u64,
    pub(crate) funcs: Vec<*mut sys::wasm_func_t>,
    pub(crate) modules: Vec<*mut sys::wasm_module_t>,
    pub(crate) memories: Vec<*mut sys::wasm_memory_t>,
    pub(crate) globals: Vec<*mut sys::wasm_global_t>,
    pub(crate) tables: Vec<*mut sys::wasm_table_t>,
    live: Arc<Mutex<Live>>,
    _engine: Engine,
}

impl Store {
    /// Creates a store bound to `engine`, which has to outlive it.
    pub fn new(engine: &Engine) -> Result<Self, Error> {
        let ptr = non_null(
            unsafe { sys::wasm_store_new(engine.ptr()) },
            "failed to create store",
        )?;
        Ok(Store {
            ptr,
            id: NEXT_STORE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            funcs: Vec::new(),
            modules: Vec::new(),
            memories: Vec::new(),
            globals: Vec::new(),
            tables: Vec::new(),
            live: Arc::new(Mutex::new(Live::default())),
            _engine: engine.clone(),
        })
    }

    pub(crate) fn check(&self, store_id: u64) {
        assert_eq!(
            self.id, store_id,
            "object used with a store it does not belong to"
        );
    }

    /// Installs a WASI host so that imports of `wasi_snapshot_preview1.*` resolve
    /// against it.
    ///
    /// The config is taken by value because the C side takes ownership of it.
    /// Calling twice replaces the host an instantiation from here on will bind.
    ///
    /// # Replacing a host that instances already hold
    ///
    /// An instance binds the host it was created under, by address, and keeps
    /// that one for the rest of its life. Replacing the host therefore changes
    /// nothing for the instances that already exist — it only decides what the
    /// next instantiation binds.
    ///
    /// The replaced config is not freed. zwasm retires it onto the store and
    /// frees it with the store, because those instances still hold its address,
    /// and the directories it preopened stay open until then. A long-lived store
    /// that preopens per run should take a new store per configuration rather
    /// than re-setting this one, or the descriptors accumulate.
    ///
    /// Exit statuses survive the change. A guest that ends through `proc_exit`
    /// reports its status from whichever setup it was built under, so replacing
    /// or detaching one neither hides an earlier instance's exit nor lets a
    /// later instance's stand in for it.
    pub fn set_wasi(&mut self, config: WasiConfig) {
        let config = std::mem::ManuallyDrop::new(config);
        unsafe { sys::zwasm_store_set_wasi(self.ptr, config.ptr) }
    }

    /// Detaches the WASI host, so a later instantiation resolves no
    /// `wasi_snapshot_preview1.*` import.
    ///
    /// Detaching is a replacement like any other: instances that already exist
    /// keep the host they bound, the config is freed with the store rather than
    /// here, and the exit-status caveat on [`Store::set_wasi`] applies.
    pub fn unset_wasi(&mut self) {
        unsafe { sys::zwasm_store_set_wasi(self.ptr, std::ptr::null_mut()) }
    }

    /// Returns a handle that interrupts this store's guests from another
    /// thread.
    ///
    /// One handle covers every [`Instance`](crate::instance::Instance) of the
    /// store, those created later included. A guest can be running in an instance other than the one that
    /// was called — a function imported from another instance runs there — and
    /// only that instance's interrupt stops it.
    pub fn interrupt_handle(&self) -> InterruptHandle {
        InterruptHandle {
            live: Arc::clone(&self.live),
        }
    }

    /// Lowers the interrupt, so the store's instances run again.
    ///
    /// Nothing else lowers it; a call that trapped with
    /// [`TrapKind::Interrupted`](crate::error::TrapKind::Interrupted) leaves
    /// it raised. Lower it before arming the next timeout rather than after,
    /// or the interrupt lowered can be the one meant for the next call.
    pub fn clear_interrupt(&mut self) {
        let mut live = lock(&self.live);
        live.raised = false;
        for &InstancePtr(ptr) in live.instances.iter() {
            unsafe { sys::zwasm_instance_clear_interrupt(ptr) };
        }
    }

    /// Records a new instance as live, raising the interrupt on it first when
    /// one is up. Both happen under the one lock, so an
    /// [`InterruptHandle::interrupt`] on another thread lands either before
    /// this, and is applied here, or after it, and finds the instance listed.
    pub(crate) fn register(&mut self, ptr: *mut sys::wasm_instance_t) {
        let mut live = lock(&self.live);
        if live.raised {
            unsafe { sys::zwasm_instance_interrupt(ptr) };
        }
        live.instances.push(InstancePtr(ptr));
    }
}

/// Written out rather than derived. The store's six ownership registries are
/// lists of raw pointers, so a derived `Debug` would put dozens of raw addresses on one
/// line — and what a reader wants from them is how much the store holds, not
/// which pointers it holds. `id` stands in for `ptr`: it identifies the store
/// and is what a cross-store use is checked against, so printing both would say
/// the same thing twice.
impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("id", &self.id)
            .field("funcs", &self.funcs.len())
            .field("instances", &lock(&self.live).instances.len())
            .field("modules", &self.modules.len())
            .field("memories", &self.memories.len())
            .field("globals", &self.globals.len())
            .field("tables", &self.tables.len())
            .finish()
    }
}

impl Drop for Store {
    /// Frees the store's objects children-first, then the store itself.
    ///
    /// The order is not cosmetic. zwasm's `wasm_func_delete` — and the memory,
    /// global and table deletes — reach their allocator through
    /// `handle.instance` when the handle came from an instance, so those have
    /// to go before the instances do. An instance in turn executes out of its
    /// module's byte copy, so modules go last of the children. Everything
    /// resolves through the store, which is why `wasm_store_delete` is last of
    /// all, and the store's `Engine` clone outlives even that because fields
    /// drop only after this function returns.
    ///
    /// Host functions passed to [`Instance::new`](crate::instance::Instance::new)
    /// as imports sit in the same `funcs` list and so are freed before the
    /// instances that imported them. That is safe: `wasm_instance_delete` runs
    /// the host-info finalizer, unregisters the instance and parks its runtime,
    /// and the parked runtime's later teardown frees only its own storage —
    /// neither reads the import bindings or the callback payloads those funcs
    /// own.
    ///
    /// This is also the only place anything is freed: nothing hands back an
    /// individual object, so a handle can never name something already gone
    /// while its store is alive. `Copy` handles are sound because of that.
    ///
    /// Deleting each object here and then the store assumes the C store does
    /// not own them too, or every one would be freed twice. It does not: a
    /// zwasm `Store` tracks its engine, its WASI host, its live instances and
    /// their parked runtimes, and nothing else — funcs, memories, globals,
    /// tables and modules are the caller's to release. Instances are the one
    /// overlap, and `wasm_instance_delete` unregisters each from the store's
    /// live list, so the cascade in `wasm_store_delete` does not reach them a
    /// second time.
    ///
    /// The instances leave the list an [`InterruptHandle`] walks before they
    /// are deleted, under the lock it takes, and are deleted once that lock is
    /// released. A handle that outlives the store therefore finds an empty
    /// list and never a freed pointer, and the only zwasm code that runs under
    /// the lock is the two interrupt calls.
    fn drop(&mut self) {
        unsafe {
            for &f in self.funcs.iter() {
                sys::wasm_func_delete(f);
            }
            for &m in self.memories.iter() {
                sys::wasm_memory_delete(m);
            }
            for &g in self.globals.iter() {
                sys::wasm_global_delete(g);
            }
            for &t in self.tables.iter() {
                sys::wasm_table_delete(t);
            }
            let instances = std::mem::take(&mut lock(&self.live).instances);
            for InstancePtr(i) in instances {
                sys::wasm_instance_delete(i);
            }
            for &m in self.modules.iter() {
                sys::wasm_module_delete(m);
            }
            sys::wasm_store_delete(self.ptr);
        }
    }
}

/// Interrupts the guests running in a store's instances, from any thread.
///
/// Taken from [`Store::interrupt_handle`]. Unlike the store it is `Send` and
/// `Sync`, and it is `Clone`, so a watchdog thread can hold one while the
/// store's own thread is inside [`Func::call`](crate::func::Func::call):
///
/// ```
/// use std::{thread, time::Duration};
/// use zwasm_sdk::{Engine, Instance, Module, Store, TrapKind};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// // (module (func (export "spin") (loop $l (br $l))))
/// let wasm: &[u8] = &[
///     0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x04, 0x01, 0x60, 0x00, 0x00, 0x03,
///     0x02, 0x01, 0x00, 0x07, 0x08, 0x01, 0x04, 0x73, 0x70, 0x69, 0x6e, 0x00, 0x00, 0x0a, 0x09,
///     0x01, 0x07, 0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x0b,
/// ];
///
/// let engine = Engine::new()?;
/// let mut store = Store::new(&engine)?;
/// let module = Module::new(&mut store, wasm)?;
/// let instance = Instance::new(&mut store, &module, &[])?;
/// let spin = instance.get_func(&mut store, "spin").ok_or("no export named spin")?;
///
/// let handle = store.interrupt_handle();
/// let watchdog = thread::spawn(move || {
///     thread::sleep(Duration::from_millis(50));
///     handle.interrupt();
/// });
///
/// let err = spin.call(&mut store, &[], &mut []).unwrap_err();
/// assert_eq!(err.trap_kind(), Some(TrapKind::Interrupted));
///
/// watchdog.join().unwrap();
/// store.clear_interrupt();
/// # Ok(())
/// # }
/// ```
///
/// A handle may outlive its store; [`interrupt`](Self::interrupt) then does
/// nothing. It takes a lock, so call it from a thread and not from inside a
/// signal handler.
///
/// wasmtime had this type, and `Store::interrupt_handle` with it, before epoch
/// interruption replaced them.
#[derive(Clone)]
pub struct InterruptHandle {
    live: Arc<Mutex<Live>>,
}

impl InterruptHandle {
    /// Raises the interrupt on every [`Instance`](crate::instance::Instance) of
    /// the store, and on each one created while it stays raised.
    ///
    /// A running guest traps with
    /// [`TrapKind::Interrupted`](crate::error::TrapKind::Interrupted) at its
    /// next poll: a loop back-edge, a function entry the engine polls at — the
    /// ones [`Instance::set_fuel`](crate::instance::Instance::set_fuel) charges
    /// for — or a WASI `poll_oneoff` clock wait. A host function the guest is
    /// blocked in is not cut short; the trap comes once it returns and the
    /// guest reaches a poll.
    ///
    /// The interrupt stays raised until [`Store::clear_interrupt`], so one that
    /// arrives between two calls is not lost: the next call traps at its first
    /// poll. A call that reaches no poll returns normally all the same.
    ///
    /// A start function cannot be interrupted. It runs inside
    /// [`Instance::new`](crate::instance::Instance::new), before the instance
    /// is one a handle reaches (#41).
    pub fn interrupt(&self) {
        let mut live = lock(&self.live);
        live.raised = true;
        for &InstancePtr(ptr) in live.instances.iter() {
            unsafe { sys::zwasm_instance_interrupt(ptr) };
        }
    }
}

impl std::fmt::Debug for InterruptHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InterruptHandle").finish_non_exhaustive()
    }
}

/// What a store shares with its interrupt handles.
///
/// `instances` are the store's live instances. `raised` records that an
/// interrupt is up, so that an instance created afterwards gets it too. Every
/// read and write of either is under the one lock, which is what lets a handle
/// on another thread walk the list while the store adds to it or empties it.
#[derive(Default)]
struct Live {
    raised: bool,
    instances: Vec<InstancePtr>,
}

/// One of a store's instances, as the address an interrupt is sent to.
struct InstancePtr(*mut sys::wasm_instance_t);

// SAFETY: another thread does one thing with this pointer. It passes it to
// `zwasm_instance_interrupt`, the one call `zwasm.h` declares safe from any
// thread, and it holds the lock on `Live` while it does. `Store`'s drop takes
// the pointers out of `Live` under the same lock before it deletes the
// instances, so no thread is handed one that has been freed.
unsafe impl Send for InstancePtr {}

/// Locks the shared state, poisoned or not. Nothing done under the lock can
/// leave the state half-written, so poison says nothing here, and `Drop` locks
/// too, where a panic could abort the process.
fn lock(live: &Mutex<Live>) -> MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(PoisonError::into_inner)
}
