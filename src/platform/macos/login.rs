//! Starting at login. macOS keeps this setting itself, under Login Items.

use auto_launch::{AutoLaunch, AutoLaunchBuilder, MacOSLaunchMode};

use super::system;

fn service() -> Result<AutoLaunch, String> {
    if system::bundle().is_none() {
        return Err("This works only when boomrust runs as an app.".into());
    }
    AutoLaunchBuilder::new()
        .set_app_name("boomrust")
        .set_app_path("/")
        .set_macos_launch_mode(MacOSLaunchMode::SMAppService)
        .build()
        .map_err(refused)
}

fn refused(_: auto_launch::Error) -> String {
    "macOS did not accept the change. Look under Login Items in System Settings.".into()
}

pub fn is_on() -> bool {
    service().is_ok_and(|service| service.is_enabled().unwrap_or(false))
}

pub fn set(on: bool) -> Result<(), String> {
    let service = service()?;
    if on {
        service.enable()
    } else {
        service.disable()
    }
    .map_err(refused)
}
