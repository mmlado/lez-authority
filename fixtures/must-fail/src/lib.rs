//! Under the feature `broken`, five programs that `cargo check` must refuse, one for each of
//! the guard's compile-time rules. Without it the crate is empty.

#[cfg(feature = "broken")]
mod broken;
