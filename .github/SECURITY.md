# Security Policy

`zwasm-sys` builds [zwasm](https://github.com/zwasm/zwasm) from source and
links it statically, and `zwasm-sdk` is a safe wrapper over it. A vulnerability
in zwasm is therefore present in every program built with these crates, and
most security fixes here arrive as a newer bundled zwasm.

These crates are maintained by a small group. This policy states what that
group can keep doing.

## Supported versions

Security fixes land in the latest release only.

zwasm fixes its latest release and nothing older, and each minor of these
crates is tied to one zwasm minor (the
[compatibility table](https://github.com/zwasm/zwasm-rust-sdk/blob/main/README.md#version-compatibility)),
so an older line has no fixed zwasm to move to.

- A fix zwasm ships in a patch release arrives here as a patch release, and
  `cargo update` picks it up.
- A fix zwasm ships in a minor release arrives here as a new minor, which
  `cargo update` does not cross: the version requirement in `Cargo.toml` has
  to move.

## Reporting a vulnerability

**Please do not open a public issue for a security problem.**

- **In the bundled runtime** (the engines, the validator, WASI): report it to
  zwasm, as [its security policy](https://github.com/zwasm/zwasm/blob/main/.github/SECURITY.md)
  describes. That is where it is fixed, and what a guest may and may not do is
  defined by [zwasm's threat model](https://github.com/zwasm/zwasm/blob/main/docs/threat_model.md).
- **In these crates' own code** (the safe API in `src/`, the build script):
  use
  [Private Vulnerability Reporting](https://github.com/zwasm/zwasm-rust-sdk/security/advisories/new)
  on this repository.
- **If you cannot tell which**, report it here.

In scope for these crates: undefined behaviour reachable from safe code in
`zwasm-sdk`, and a build that fetches or runs something it should not. One gap
of the first kind is known and documented on `Engine`: two threads can each
create an engine, which zwasm forbids and the types do not prevent
([#33](https://github.com/zwasm/zwasm-rust-sdk/issues/33)).

## How a zwasm fix reaches you

- A zwasm release that carries security fixes is followed by a release of both
  crates that bundles it.
- The [CHANGELOG](https://github.com/zwasm/zwasm-rust-sdk/blob/main/CHANGELOG.md)
  lists, under **Security**, the zwasm advisories that release fixes. It lists
  the ones the C API can reach: core modules on the JIT and the interpreter,
  the validator, and WASI 0.1. Components, WASI 0.2 and 0.3, and
  `zwasm compile` have no C API, so nothing here reaches them.
- A [security advisory](https://github.com/zwasm/zwasm-rust-sdk/security/advisories)
  against `zwasm-sys` is published here with each such release. zwasm files
  its advisories under no package ecosystem, so without one a Rust project has
  nothing to match its `Cargo.lock` against.
