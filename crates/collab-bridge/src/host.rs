//! The one driver of this process and the runtime it runs on.
use collab_core::driver::{Config, Devices, Driver};
use std::sync::{Arc, OnceLock};

static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static DRIVER: OnceLock<Arc<Driver>> = OnceLock::new();

pub fn rt() -> &'static tokio::runtime::Runtime {
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().thread_name("collab-net").build().expect("runtime"))
}

/// Start the driver once; later calls return the running one.
pub fn start(cfg: Config, devices: Option<Box<dyn FnOnce() -> Result<Devices, String> + Send>>) -> Result<Arc<Driver>, String> {
    if let Some(d) = DRIVER.get() {
        return Ok(d.clone());
    }
    let rt = rt();
    let d = {
        let _g = rt.enter();
        Driver::start(cfg, rt.handle().clone(), devices)?
    };
    rt.spawn(d.clone().run());
    let _ = DRIVER.set(d.clone());
    Ok(DRIVER.get().cloned().unwrap_or(d))
}

pub fn driver() -> Result<Arc<Driver>, String> {
    DRIVER.get().cloned().ok_or_else(|| "not started".to_string())
}

/// The screen `screen_if_changed` last returned.
pub fn last_screen() -> &'static std::sync::Mutex<Option<collab_core::driver::Screen>> {
    static LAST: std::sync::Mutex<Option<collab_core::driver::Screen>> = std::sync::Mutex::new(None);
    &LAST
}
