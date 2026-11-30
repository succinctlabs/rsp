# Using rsp-mpt with Reth 2.11

Copy both `[patch]` tables from the [standalone manifest](examples/standalone/Cargo.toml)
into your workspace root. Cargo reads patches from the root manifest. These pins give
Reth and your application the same evm2 account and execution bundle types.
If your SP1 guest has its own workspace, add the patches to its root as well.

The [example](examples/standalone/src/main.rs) passes an evm2 `BundleState` to
`EthereumState::update_from_bundle`. Run it from the RSP checkout with
`cargo run --manifest-path crates/mpt/examples/standalone/Cargo.toml`.
