# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]
### Added
- `Store::interrupt_handle` returns an `InterruptHandle`, which is `Send`, `Sync` and `Clone`. `InterruptHandle::interrupt`, from any thread, ends a guest running in any of the store's instances with `TrapKind::Interrupted` at its next poll, a WASI `poll_oneoff` clock wait included (#23). One handle covers every `Instance` of the store, because a guest looping in a function imported from another instance is stopped only through that instance. The interrupt stays raised until `Store::clear_interrupt`. These wrap `zwasm_instance_interrupt` and `zwasm_instance_clear_interrupt`

## [0.9.0] - 2026-12-30
### Changed
- Updated the bundled zwasm C API to 2.13.0, a security release. The headers and the Zig version did not change
- Validation refuses more modules, and `Module::new` returns the error: one with a supertype chain deeper than 63, one with a type that names a later rec group, and one whose unreachable code after `ref.cast`, `ref.as_non_null`, `br_on_null` or `br_on_non_null` is not typed as the specification requires
- The JIT declines a `throw` or a `catch` of a tag with a `v128` parameter. `EngineKind::Jit` fails on such a module, and `EngineKind::Auto` falls back to the interpreter, which does not run SIMD instructions
### Fixed
- On musl, a call from a thread other than the main one no longer traps `call stack exhausted` on every call (zwasm/zwasm#533). On every platform the interpreter's stack limit is now the calling thread's; it was cached from the first thread that called (zwasm/zwasm#695)
- The JIT compiles a function whose `v128` value spills at a call argument, a call result, a return, `global.get` or `global.set`. Before, such a module ran on no engine (zwasm/zwasm#850)
- Two equal GC types are taken as equal however deeply their references nest, at validation and in `ref.test` and `ref.cast` (zwasm/zwasm#856)
### Security
- Nine advisories that reach this crate are fixed, five of them rated high. On the JIT, a call into a function imported from another instance ran under a stack limit that was not the calling thread's, so deep recursion could write outside the stack (GHSA-4gwq-26wx-5jh2). A collection freed GC objects that only a table, an element segment or a caught exception held, and on the JIT a global as well, so a later read returned another object's value (GHSA-j755-vpfv-cm4v). The validator accepted a struct or array accessor on a reference of another type (GHSA-w8xm-g6x6-39jc). On the interpreter, a call into another instance that ended in an error left the callee's values on the operand stack (GHSA-cmp3-6xgr-jvrj). On musl, a process with many mappings lost the main thread's stack bounds, so a collection freed objects a JIT frame still held (GHSA-4vfq-8p28-37j8). The other four are a memory index that names no memory (GHSA-m6q9-28r2-5m2j), a 64-bit memory access whose address plus static offset passes 2^64 (GHSA-8hj8-w3v5-vfgx), a `v128` in an exception payload on the JIT (GHSA-fxm2-wjmf-rvcg) and a loop of tail calls on the interpreter (GHSA-wm3c-h2wh-69gw). They are in the validator, the collector and both engines, so on 0.8.2 no one `EngineKind` avoids them all
- zwasm 2.13.0 has two more advisories that do not reach this crate: one in components, which it does not wrap (GHSA-vjh7-pvr4-hq2x), and one on Windows, which it does not build for (GHSA-3w6v-vrm5-5hvf)
- Four more fixes carry no advisory; zwasm's CHANGELOG has each. Instantiation could take time exponential in how deeply a module's GC types nest, past a fuel limit. On the interpreter, an exception thrown by another instance's function could be taken by the wrong handler. On the JIT, an instance whose instantiation failed after its start function ran was freed while another instance could still call it. On musl, a collection that started near the JIT's stack limit ended the process

## [0.8.2] - 2026-12-30
### Changed
- Updated the bundled zwasm C API to 2.12.2, a security release. No declaration in the headers changed, and neither did the Zig version
- The JIT declines two more kinds of module: one with a function that throws a tag of more than 16 parameters; and on arm64, one with a function whose `i32` or `f32` parameter arrives on the stack more than 16 KiB above the frame. `EngineKind::Jit` fails on such a module, and `EngineKind::Auto` runs it on the interpreter, where a throw of such a tag traps `TrapKind::Unreachable`. On arm64, a module that imports another instance's function with 518 or more `i32` parameters fails to instantiate with `Auto` as with `Jit`
### Fixed
- A collection frees its temporary buffers when it returns. Before, a GC guest could hold about twice the host memory its live heap needed
### Security
- Three advisories are fixed. On the interpreter, a garbage collection took an even integer a guest held for a reference, so a guest could change a field or a reference inside a GC object, or stop the host process (GHSA-r97j-q8fv-gg5r, high). On the x86_64 JIT, a call that passes a `v128` on the stack could write it over a slot of the caller's frame, so bits the guest chose were used as an address or a reference (GHSA-592x-9xmj-r4cg, high). On the JIT, `array.new` and `array.fill` on an array of `f32` or `f64` filled the elements from a general register, which on x86_64 could hold a host address (GHSA-3vrq-86vg-4f72). The first is in the interpreter and the other two in the JIT, so on 0.8.1 no one `EngineKind` avoids all three
- Four ways a guest could stop the host process are fixed and carry no advisory; zwasm's CHANGELOG has each. A GC allocation that reached the heap's 4 GiB cap. A collection over a chain of about 90,000 GC objects, on either engine. On the JIT, compiling a `throw` of a tag with more than 16 parameters. On arm64, instantiating either of the two shapes named under Changed

## [0.8.1] - 2026-11-21
### Changed
- Updated the bundled zwasm C API to 2.12.1, a security release. The headers and the Zig version did not change
- The JIT declines some modules it compiled before: one that uses `array.new` on an array of `v128` elements; and on arm64, one with a function in which a branch or a literal load cannot reach its target, which takes more than about 1 MiB of machine code, or with an entry wrapper more than 128 MiB from its function. `EngineKind::Jit` fails on such a module. `EngineKind::Auto` runs it on the interpreter, which `Instance::engine` reports, unless the interpreter cannot run it either: it does not run `v128.const`, for one, and then `Auto` fails as well
### Fixed
- Three fixes in zwasm 2.12.1 carry no advisory and reach this crate; zwasm's CHANGELOG has each. On the arm64 JIT, `br_on_null` to a loop with no params was always taken once `Instance::set_fuel` had armed a budget, so the call ended in `TrapKind::OutOfFuel`, and never taken without one. On the JIT, an `if` with no else whose then arm branches to the `if`'s own label gave the wrong values when the condition was zero. On both engines, a `try_table` catch clause whose label is the function's own did not return the values it was delivered
### Security
- Seven advisories are fixed, all in the JIT, which `Instance::new` uses by default. A valid module could take an `if`'s result from a value below it when the then arm ends in a terminator (GHSA-grpg-98rp-93g7, high), or lose a value at a merge to another one moved over it (GHSA-4wxj-2fwr-xxwq). It could stop the host process while `Instance::new` compiled it (GHSA-pxpg-mx84-x9c9), catch a `throw_ref` of a null reference that has to trap (GHSA-wwr2-84fx-2j37), or run on with a null reference after a GC allocation past the heap's cap, which now traps `TrapKind::OutOfMemory` (GHSA-pjxf-4q9v-jpwq). Two are arm64 only (GHSA-9v38-4fvh-wjp6, GHSA-493c-fvh2-2pv7). On 0.8.0 the way around all seven is `EngineKind::Interp`

## [0.8.0] - 2026-11-17
### Changed
- Updated the bundled zwasm C API to 2.12.0. The headers did not change. zwasm is now built and tested with Zig 0.17.1, and so is this crate; 0.17.0 still builds it
### Security
- A guest given a directory through `WasiConfig::preopen_dir` stays beneath it. Before, a guest could read and write files outside the directory through a symlink it made inside, with the host process's permissions, and 0.7.0 has no setting that prevents it (GHSA-vh35-jrc2-qj4q). A path that leaves the preopen now fails with `notcapable`, and that includes one through a symlink the host put there on purpose
- zwasm's validator rejects a module whose GC constant expression, element segment item or reference operand has the wrong type. Before, such a module could read or write at an address it chose on the JIT, or stop the host process (GHSA-rg2g-8x8j-3pm9, GHSA-fv27-pjx7-p4m3). On 0.7.0 the way around it is to validate the module with another validator first, such as `wasm-tools validate --features all`
- On the JIT, a `try_table` catch clause whose label is a `loop` branches to the loop's header. Before, it landed after the loop, so a valid module returned a wrong value or stopped the host process (GHSA-3983-xv7h-r8vx). On 0.7.0 the way around it is `EngineKind::Interp`

## [0.7.0] - 2026-11-13
### Changed
- Updated the bundled zwasm C API to 2.11.1. The headers did not change, and Zig stays at 0.17.0. On the JIT, a reference a block carries out through `br_on_null`, `br_on_non_null`, `br_on_cast` or `br_on_cast_fail` keeps its register until it is used; before, a module could make the JIT read or write outside the GC heap, and `Instance::new` runs a module on the JIT by default (GHSA-4p74-j99r-p339). On 0.6.0 the way around it is `EngineKind::Interp`. On the interpreter, a call chain deeper than 256 no longer traps `call stack exhausted` while the host stack has room (zwasm/zwasm#638). 2.11.1 is 2.11.0 plus one build fix: 2.11.0 did not build from a tree without zwasm's `test/`, which is the tree `zwasm-sys` ships (zwasm/zwasm#724)

## [0.6.0] - 2026-11-10
### Changed
- Updated the bundled zwasm C API to 2.10.0. The headers did not change, and Zig stays at 0.17.0. `Module::imports` lists a memory64 import whose minimum does not fit `u32`, where 2.9.0 failed the whole list (zwasm/zwasm#670). A table another instance exported can be imported: zwasm now stops it growing on both sides, as it does a host-made one, so the refusal 0.5.0 added is gone (zwasm/zwasm#449). On the interpreter, an element segment whose table64 offset lies past the table is refused instead of stopping the host process (GHSA-ph9p-gw3q-7chp)

## [0.5.0] - 2026-11-08
### Added
- `Error::frames`, wrapping the `wasm_trap_trace` the 0.4.0 entry below left unwrapped: the frames a trap unwound, innermost first, each a `FrameInfo` with the function index and the offsets in the module and in the function. zwasm fills them on an interpreter-backed instance (zwasm/zwasm#498); on the JIT they are empty, as they are for an exception no frame caught and for a trap that never passed through a guest. The module offset points at the trapping opcode itself. At most 64 frames, outermost dropped first
### Changed
- **Breaking.** Updated the bundled zwasm C API to 2.9.0, which builds with Zig 0.17.0 and only 0.17.0 (zwasm's ADR-0235: one Zig minor is pinned, and the pin moves only in a zwasm minor). Building this crate now needs Zig 0.17.0 on `PATH`; 0.16.0 fails inside zwasm's `build.zig`. The C API itself did not change. On the interpreter, calls are faster and `nearest`, `min` and `max` follow IEEE on ties, signalling NaNs and signed zeros (zwasm/zwasm#655)
- **Breaking.** `Error::Trap` has a third field, `frames`, so a pattern that names its fields without `..` no longer compiles
- **Breaking.** `Module::imports` returns `Result<Vec<ImportType>, Error>`. It now calls `zwasm_module_imports_ex`, which says whether the list is complete; the stock call it used before could not, so a failure inside zwasm came back as an empty list, indistinguishable from a module that imports nothing. That failure is not only an out-of-memory one: a memory64 import whose minimum does not fit `u32` reaches it on 2.8.1 (zwasm/zwasm#670). A caller adds `?`
- **Breaking.** `Error` and `Error::Trap` are `#[non_exhaustive]`, as `TrapKind` already was: a `match` on `Error` outside this crate needs a `_` arm, and a pattern on `Error::Trap` needs `..`. A variant or a field added later is then not a breaking change (#65)
- **Breaking.** `Instance::new` and `new_with_engine` take `&[Extern]`, so a module that imports a memory, global or table can be instantiated; a `Func` goes in as `func.into()`. `Extern` mirrors wasmtime's. A memory, global or table the host made binds on the interpreter only: `EngineKind::Auto` runs such a module there, and `Jit` fails with `Error::Message`. A table the host made stops growing once imported, and a table another instance exported is refused as an import, both because zwasm binds a table import by value (zwasm/zwasm#449). zwasm gives no reason for a count, kind or limits mismatch, so those fail with the same `Error::Message` as before (zwasm/zwasm#353)

## [0.4.0] - 2026-10-31
### Changed
- Updated the bundled zwasm C API to 2.8.1. `Module::imports` now reports a tag import at the position the module declares it, where 2.7.0 dropped it and shifted what followed (zwasm/zwasm#475); the x86_64 JIT runs the bench's shootout fixtures 23–25% faster. The C API gained `zwasm_module_imports_ex`, `wasm_trap_origin` and `wasm_trap_trace` now carry frames on the interpreter, and a `Func::new` callback whose type does not match its import now fails instantiation instead of being called with the wrong signature — none of these is wrapped yet. 2.8.1 is 2.8.0 plus one fix: on the interpreter, a float-to-int truncation of exactly 2^31, 2^32, 2^63 or 2^64 traps `integer overflow` instead of stopping the host process (GHSA-xcf3-8ww5-fwxh)

## [0.3.0] - 2026-09-27
### Changed
- **Breaking.** `Engine` is no longer `Send` or `Sync`. zwasm 2.7.0 states that its engine is single-threaded per *process*, not per store: stores share process-global state, so a thread deleting one store can free memory a call on another thread is still reading, even with no handle shared between them. The `unsafe impl` this crate carried let safe code build exactly that. Removing it is necessary rather than sufficient — two engines created independently on two threads are no safer — and nothing here prevents that yet
- Updated the bundled zwasm C API to 2.7.0

### Added
- `Engine::set_compile_hook`, `set_instantiate_hook`, `set_trap_hook`, `set_fuel_exhausted_hook` and `set_memory_growth_hook`, with a `clear_*` for each, wrapping the five engine events zwasm 2.7.0 added. They are what lets an embedder observe a guest without instrumenting it — a shim or a server feeding its own metrics. Each is an event rather than a duration: zwasm's core carries no clock, so a hook reports that something happened and the embedder times it. An `instance_id` of 0 means "no instance" in the C ABI and arrives here as `None`, which is what separates a guest's `memory.grow` from a host growing a `Memory::new` it made itself. The trap hook's message is borrowed for the call and is not NUL-terminated, so the closure takes a `&str` and has to copy to keep it. Calling back into the engine from inside a hook is undefined — the hook fires in the middle of the operation it reports — and a panic in a hook is swallowed, because the C callback returns `void` and there is nowhere to turn one into a trap the way `Func::new` does. Three measured surprises are documented on the methods: a trap the embedder minted with `wasm_trap_new` is not reported, so an `Err` or a panic out of a `Func::new` closure never reaches the trap hook; a failed instantiation raises nothing but still consumes an id, so ids are not dense; and a start function that traps reports a trap carrying an id the instantiate hook never emits (#34)
- `Func::new`, which takes a Rust closure instead of a raw C callback, and `ValType` for declaring its signature. `Func::new_host` stays as the escape hatch for an embedder that already has an `extern "C"` function. The closure is `Fn` rather than `FnMut`, because a guest can reach the same import re-entrantly, and needs neither `Send` nor `Sync`, because nothing here can move a store to another thread — so it can capture an `Rc`. An `Err` from it becomes a trap, and so does a panic, which would otherwise abort the process on its way out of `extern "C"`. So does a result of the wrong type, or a count that does not match the slots zwasm supplied — both refused rather than passed on to the guest. It cannot read the caller's memory: zwasm's callback carries no instance to resolve an export against, asked upstream as zwasm/zwasm#486. With this, all three traits `wasmi-benchmarks` asks of a runtime are reachable (zwasm/zwasm#296)
- `Module::imports`, which reports a module's import section — module name, field name and kind — in declaration order. `Instance::new` takes its imports by position, which only works for a caller who wrote the module; this is what lets one who did not order its own functions by name, and is what `wasmi-benchmarks` needs for `link_func` (zwasm/zwasm#296). The names are owned rather than borrowed from the module, unlike wasmtime's, because they live in a C vector the call has to free before returning. A name that is not valid UTF-8 arrives as U+FFFD: the binary format rules such a name out, but zwasm decodes it anyway (zwasm/zwasm#474). The list can also be shorter than the module's import section — zwasm drops tag imports, and an allocation failure inside it drops an entry — with no status for either, so the doc says what cannot be detected from here (zwasm/zwasm#475)
- `Instance::get_memory`, `Instance::get_global` and `Instance::get_table`, so a module's exported memory, global and table can be reached rather than only its functions. Reaching a guest's own memory is what was missing: `Memory::new` builds one the host owns and no module can see, so there was no path from an instantiated module to the bytes it actually uses. This is what `wasmi-benchmarks` needs for `read_memory` / `write_memory` (zwasm/zwasm#296). The four accessors share one walk over the export section, so a name that is not exported and an export of the wrong kind both come back as `None`. `get_global` also declines a global holding a reference rather than a number: `Val` models only the four numeric types, so a handle to one could only be read by panicking (#45)
- `Val` is `Copy`. It holds only the four numeric types, so a result can be read out of a slice by pattern match rather than by reference or a clone. wasmtime's `Val` is `Copy` too, with reference variants on it: those work because its `Rooted<T>` is a `Copy` handle into the store, which is the same model the handles here already use
- `Instance::set_memory_pages_limit` and `Instance::clear_memory_pages_limit`, a host ceiling on how far one instance can grow memory 0. The unit is wasm pages of 64 KiB, so a ceiling meant as 64 MiB is `1024`. It does not trap: a `memory.grow` past the cap returns the spec's own grow failure, `-1`, and leaves the memory where it was — in particular this is unrelated to `TrapKind::OutOfMemory`, which zwasm raises for an allocator failure or the GC heap's ceiling. It is also not the module's declared maximum, which belongs to the module and is what `Memory::grow` checks; this one is per instance and may sit below it
- `Instance::set_fuel`, `Instance::disable_fuel` and `Instance::fuel_remaining`, which make `TrapKind::OutOfFuel` reachable — the kind was public but nothing here could give a guest a budget to exhaust. The budget is per instance, where wasmtime meters a whole `Store`, and `set_fuel` re-arms rather than adds, so an instance that ran out runs again once re-armed. `fuel_remaining` is `None` for an unmetered instance and `Some(0)` for one that ran out, which are different states. A unit is engine-specific — the interpreter counts instructions executed, the JIT counts poll-site crossings — so a budget only means something portable when the engine is pinned with `new_with_engine`
- `Instance::new_with_engine` and `Instance::engine`, wrapping `zwasm_instance_new_ex` and `zwasm_instance_engine`. The engine stays zwasm's choice by default — `Instance::new` is `new_with_engine` with `EngineKind::Auto`, which is what stock `wasm_instance_new` already passed — and the accessor reports which engine actually ran, never `Auto`, so a caller can record what the default resolved to instead of assuming it
- `TrapKind::InvalidModule` and `TrapKind::Unsupported`, for the two kinds zwasm 2.7.0 added. Neither is a guest fault, and neither is something a different engine choice fixes where it appears: the first comes from instantiation when the JIT judges a module invalid, the second from a call the engine has no implementation for, and `AUTO` falls back to the interpreter for neither
- The Zig target can be set with `ZWASM_ZIG_TARGET`, and is otherwise taken from `CARGO_ZIGBUILD_TARGET_<target>` or `CARGO_ZIGBUILD_TARGET` when cargo-zigbuild 0.23.4 or later exports them. Without any of these the triple is computed as before, so a build that sets nothing is unchanged. This is what lets a build ask for a glibc floor: the version in `--target x86_64-unknown-linux-gnu.2.28` never reached the C half before, so it was built for whatever glibc Zig defaults to

### Fixed
- `Error::Trap` no longer carries a trailing NUL in its message, so a trap printed as `unreachable\0` now prints as `unreachable`. `wasm.h` has always declared the message null-terminated and counted the terminator in its size; zwasm began honouring that in 2.7.0, and this crate had been reading the size verbatim

## [0.2.0] - 2026-08-31
### Changed
- **Breaking.** Rewrote the SDK against zwasm 2.x. zwasm 2.0 replaced its custom C API with the standard [wasm-c-api](https://github.com/WebAssembly/wasm-c-api), so nothing from 0.1 carries over. `Module::new` no longer takes bytes alone, `Module::invoke` is gone, and `Config`, `Imports` and `CancelHandle` have no replacement yet
- **Breaking.** The store owns everything. `Func`, `Global`, `Instance`, `Memory`, `Module` and `Table` are `Copy` handles with no destructor of their own; the methods on them borrow the store, and using one with a store it does not belong to panics rather than reaching freed memory. This follows wasmtime's model, and it is what makes the handles safe to hold: in the wasm-c-api every object is freed through the store, so nothing can outlive it
- Updated the bundled zwasm C API to 2.6.0
- The C library is now linked statically. Consumers no longer need `libzwasm.so` on the machine that runs the binary
- Building needs no network. zwasm's root package declares no dependencies, so `zig build static-lib` fetches nothing even on a cold Zig cache
- Bindings are now generated from `wasm.h`, `zwasm.h` and `wasi.h` rather than a single header
- `Error::Trap` now carries a machine-readable `TrapKind` beside the message, so a host can tell a guest trap from a cancellation or a fuel exhaustion without matching on the message text

### Added
- `Engine`, `Store`, `Module`, `Instance` and `Func`, mirroring the wasm-c-api object model
- `Val`, a typed enum over `wasm_val_t`, replacing the `u64` arrays of 0.1
- `Memory`, `Global` and `Table`
- `Instance::get_func` for looking up an exported function by name
- `Func::new_host` and an `imports` argument on `Instance::new`, so a guest can call into Rust. Such a function can also be called directly, which runs its callback with no instance in between
- `WasiConfig` covering the whole `wasi.h` surface (args, envs, preopens, stdio and env inheritance), installed with `Store::set_wasi` and removed with `Store::unset_wasi`
- `Error::WasiExit { code }`, the status a WASI guest passed to `proc_exit`. A WASI command reaches `proc_exit` even when it succeeds, so this is the ordinary end of a successful run and `code` is what says which it was — wasmtime reports the same event as `I32Exit`
- `runtime_version()`, the semver of the linked zwasm. Not this crate's version, and not a build identity: zwasm's compile-time options do not appear in it, so nothing should branch on it to decide whether a feature is present
- `Debug` on every public type, per the Rust API guidelines
- Every public type is re-exported from the crate root, so `use zwasm_sdk::{Engine, Store, Module}` replaces one `use` line per module. The modules stay public and the longer paths keep working
- Cross-compilation. `cargo zigbuild --target <triple>` builds the C library for the target rather than the host; `aarch64-unknown-linux-musl` and `x86_64-unknown-linux-musl` are covered in CI

### Fixed
- The C library was built for the build host even when cross-compiling, so `cargo zigbuild --target aarch64-unknown-linux-musl` produced a host-architecture `libzwasm.a` and failed at link time
- Moving the vendored zwasm did not rebuild anything. The build script declared no inputs, so a submodule bump left the previously built library and its bindings in place while the tests reported green against them
- The crate that reaches crates.io is now built and checked in CI, and asserted to carry no vendored Zig packages
- Missing `-lm`, which zwasm requires on glibc older than 2.34
- Missing `-Wl,-z,noexecstack` on Linux, needed because Zig emits no `.note.GNU-stack` section
- Removed an `-Wl,-rpath` pointing into `OUT_DIR`, which baked a build-host path into the binary
- Corrected the `CONTRIBUTING.md` link in the zwasm-sys README

### Removed
- The `examples/` directory and the `nix` dev-dependency, both of which only built against the 0.1 API

## [0.1.1] - 2026-08-13
### Changed
- Moved the repository to the zwasm organization and updated the repository and upstream URLs
- Updated the bundled zwasm C API to 1.11.1, the final release of the v1 line. The C header is unchanged, so the generated bindings are identical
- Pinned all GitHub Actions to full-length commit SHAs and added a Dependabot config

### Fixed
- docs.rs builds. The build script now skips the Zig build when `DOCS_RS` is set and generates the bindings from the bundled header
- Unresolved intra-doc links to `Config`, `Module`, `WasiConfig`, and `Imports`
- Removed Windows from the supported platform list in the crate docs. Only Linux and macOS are supported

## [0.1.0] - 2026-04-26
### Added
- Initial release of zwasm-sdk core API
- Safe Rust bindings for zwasm C API via zwasm-sys
- Unit tests (normal, error, edge cases)
- Integration tests and E2E tests using examples
- Practical examples: run_wasm, host_imports, memory_io, wasi_config
- CI with cargo fmt, clippy, test (Linux/macOS)
