# Ribber

Ribber is a standalone Rust application for audiovisual live coding.
Write JavaScript to create sound and graphics without a browser or Node.js.
It includes an editable graphics overlay, offline help, and bundled examples.
Ribber follows a limited subset of Gibber 2.1.0.
It is an independent reimplementation, not a drop-in replacement.

## Installation

- Install a current stable [Rust toolchain](https://rustup.rs/).
- Install your platform's [native build prerequisites](DOCUMENTATION.md#run).
- Use a working desktop and graphics driver.
- Build from the project directory:

```sh
cargo build --release --locked
```

## Quick start

Open a bundled example:

```sh
cargo run --release -- --file examples/polyphony.js
```

Click **Run** to execute the code.
Press **Ctrl/Cmd+Enter** to execute selected text.
Press **F1** for searchable offline help.
Click **Stop** to reset sound and graphics without changing the editor text.
Only run trusted scripts; process isolation is not a security sandbox.

## Further information

See [DOCUMENTATION.md](DOCUMENTATION.md) for controls, examples, supported features, limitations, and packaging instructions.
See [the upstream reference](compatibility/upstream.toml) for the pinned compatibility baseline.

Ribber's original code is [MIT licensed](LICENSE).
Dependencies and embedded fonts retain their own licenses.
