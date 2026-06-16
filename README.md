# dioxus-const-builder

A prototype const view builder for the published `dioxus-core` API.

The crate builds Dioxus `VNode` values from typed element, attribute, text, and
fragment builders. Static template nodes, attributes, and dynamic paths are
assembled through associated constants backed by `const_vec::ConstVec`, while
runtime dynamic nodes and attributes are collected by slot id when a view is
converted into a `VNode`.

## Status

This is experimental prototype code.

The repository vendors `const-vec` as a local workspace member at
`const-vec/`, so it does not require the original external checkout.

## Usage

```rust
use dioxus_const_builder::{html, prelude::*};

let vnode = html::main()
    .class("dashboard")
    .id(static_value!("root"))
    .child(
        html::section()
            .data_status("ready")
            .child(static_text!("Status: "))
            .child("online"),
    )
    .child(" tail")
    .keyed("root")
    .into_vnode();
```

The prototype supports:

- typed HTML element builders such as `html::main()`, `html::section()`, and
  `html::button()`
- generated-style global attribute methods such as `.class(...)`, `.id(...)`,
  `.data_status(...)`, and `.onclick(...)`
- static text and attribute values through `static_text!` and `static_value!`
- arbitrary dynamic attributes through `attr_dyn(...)`
- multi-root views through `fragment()`
- root keys through `.keyed(...)`

## Development

Run the test suite with:

```sh
cargo test --workspace
```

The tests render built `VNode` values with `dioxus-ssr` and assert that dynamic
node and attribute paths are collected in the expected order.
