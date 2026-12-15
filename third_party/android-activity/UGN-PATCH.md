# UGN Android activity patch

Source: `android-activity` 0.6.1 from crates.io.
Original crate SHA-256: `0f2a1bb052857d5dd49572219344a7332b31b76405648eabac5bc68978251bcd`.
Upstream source revision: `b4ddf059b77be12cdb955d394e65a92e7568d936`,
repository path `android-activity` in `rust-mobile/android-activity`.
The original MIT and Apache 2.0 license files and upstream notices are retained.

The native-activity glue starts its `android_main` Rust thread with a 136 MiB
virtual stack reservation instead of Rust's default. This matches
`horizon-guest-stack`'s existing 128 MiB guest plus 8 MiB host headroom and keeps
winit's Android polling on its required native app thread. The stack is inspected
at runtime; the guard is not bypassed. The reservation does not eagerly commit
136 MiB of physical memory. Desktop activity implementations are unchanged.
