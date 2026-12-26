//! Window-independent application services. The composition root owns all UI adapters.
#[path = "../shared/archive_types.rs"]
pub mod archive_types;
pub mod engine;
pub mod preview;
pub mod shellicon;
mod shellthumb;
pub mod units;
pub mod update;
pub mod vault;

#[path = "platform/adapters.rs"]
mod platform;
pub use platform::web::client as web_client;

#[path = "services/queue.rs"]
pub mod queue;
#[path = "services/tasks.rs"]
pub mod tasks;

#[path = "services/archives.rs"]
pub mod archives;
#[path = "services/inputs.rs"]
pub mod inputs;
#[path = "services/settings.rs"]
pub mod settings;
#[path = "services/tools.rs"]
pub mod tools;
pub type Wake = std::sync::Arc<dyn Fn() + Send + Sync>;
struct Notify(Wake);
impl Drop for Notify {
    fn drop(&mut self) {
        (self.0)()
    }
}
fn background<T: Send + 'static>(
    wake: Wake,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::sync::mpsc::Receiver<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    let notify = Notify(wake);
    let _ = std::thread::Builder::new()
        .name("mio-service".into())
        .spawn(move || {
            let _wake = notify;
            let sender = tx;
            let _ = sender.send(work());
        });
    rx
}

#[path = "services/options.rs"]
pub mod options;

pub mod assoc;
pub mod cli;
pub mod icons;
#[path = "services/integration.rs"]
pub mod integration;
pub mod menu;
mod userchoice;
pub fn logo_data() -> &'static [u8] {
    include_bytes!("../res/logo.rgba")
}

pub const LOGO_SIZE: usize = 128;

#[path = "services/files.rs"]
pub mod files;
