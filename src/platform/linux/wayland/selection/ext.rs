//! `ext-data-control`, the standard. The KDE of Ubuntu 26.04 has only this one.

mod device {
    pub use wayland_protocols::ext::data_control::v1::client::ext_data_control_device_v1::{
        ExtDataControlDeviceV1 as Device, *,
    };
}
mod manager {
    pub use wayland_protocols::ext::data_control::v1::client::ext_data_control_manager_v1::{
        ExtDataControlManagerV1 as Manager, *,
    };
}
mod offer {
    pub use wayland_protocols::ext::data_control::v1::client::ext_data_control_offer_v1::{
        ExtDataControlOfferV1 as Offer, *,
    };
}
mod source {
    pub use wayland_protocols::ext::data_control::v1::client::ext_data_control_source_v1::{
        ExtDataControlSourceV1 as Source, *,
    };
}

#[path = "board.rs"]
#[allow(clippy::duplicate_mod, reason = "the types differ")]
mod board;
pub use board::*;
