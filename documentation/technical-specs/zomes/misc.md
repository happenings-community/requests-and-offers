# Misc Zome (`misc`)

## Overview

The `misc` coordinator answers questions about the running network.
It has no integrity zome, no entry types and no link types.

## Coordinator externs

Every `#[hdk_extern]` in `zomes/coordinator/misc/src/lib.rs`, with its signature.

```rust
pub fn get_network_seed(_: ()) -> ExternResult<String>
pub fn get_network_info(_: ()) -> ExternResult<NetworkInfo>
pub fn ping(_: ()) -> ExternResult<String>
```

## Return type

```rust
#[serde(rename_all = "camelCase")]
pub struct NetworkInfo {
  pub network_seed: String,
  pub dna_hash: String,
  pub role_name: String,
  /// The DNA's integrity zomes, in `dna_info()` order.
  pub integrity_zome_names: Vec<String>,
}
```

## Behaviour

- `get_network_seed` returns the DNA's network seed.
- `get_network_info` returns the network seed, the DNA hash, the role name `requests_and_offers` and the names of the integrity zomes. The interface reads them to know which optional modules a network has.
- `ping` returns `"Pong"`.
