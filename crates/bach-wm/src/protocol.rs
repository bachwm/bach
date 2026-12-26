#![allow(
    dead_code,
    non_camel_case_types,
    non_upper_case_globals,
    non_snake_case,
    unused_imports,
    unused_variables,
    missing_docs,
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use wayland_client;
use wayland_client::protocol::*;

pub mod __interfaces {
    use wayland_client::backend as wayland_backend;
    use wayland_client::protocol::__interfaces::*;
    wayland_scanner::generate_interfaces!("../bach-core/protocol/bach-wm-v1.xml");
}
use self::__interfaces::*;

wayland_scanner::generate_client_code!("../bach-core/protocol/bach-wm-v1.xml");

const _READ_AGAIN_WHEN_CHANGED: &[u8] = include_bytes!("../../bach-core/protocol/bach-wm-v1.xml");
