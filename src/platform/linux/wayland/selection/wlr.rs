//! `wlr-data-control`, which is older. The KDE of Ubuntu 24.04 has only this one.

mod device {
    pub use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_device_v1::{
        ZwlrDataControlDeviceV1 as Device, *,
    };
}
mod manager {
    pub use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_manager_v1::{
        ZwlrDataControlManagerV1 as Manager, *,
    };
}
mod offer {
    pub use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_offer_v1::{
        ZwlrDataControlOfferV1 as Offer, *,
    };
}
mod source {
    pub use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_source_v1::{
        ZwlrDataControlSourceV1 as Source, *,
    };
}

#[path = "board.rs"]
#[allow(clippy::duplicate_mod, reason = "the types differ")]
mod board;
pub use board::*;
