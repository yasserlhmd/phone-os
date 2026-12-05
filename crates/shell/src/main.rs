//! phoneos-shell: experiment for our future screen manager (Wayland compositor).
//!
//! Started from Smithay's "smallvil" example (MIT licence, Copyright (c) the
//! Smithay contributors). It runs inside a window on a Linux desktop for now.
//! Phone changes so far: apps fill the screen between the status bar and the
//! gesture area (see `layout.rs`).
//!
//! Run: `cargo run -p phoneos-shell -- --command foot` (any Wayland app).
#![allow(irrefutable_let_patterns)]

mod handlers;
mod layout;

mod grabs;
mod input;
mod state;
mod winit;

use smithay::reexports::{
    calloop::EventLoop,
    wayland_server::{Display, DisplayHandle},
};
pub use state::ShellState;

pub struct CalloopData {
    state: ShellState,
    display_handle: DisplayHandle,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    let mut event_loop: EventLoop<CalloopData> = EventLoop::try_new()?;

    let display: Display<ShellState> = Display::new()?;
    let display_handle = display.handle();
    let state = ShellState::new(&mut event_loop, display);

    let mut data = CalloopData {
        state,
        display_handle,
    };

    crate::winit::init_winit(&mut event_loop, &mut data)?;

    let mut args = std::env::args().skip(1);
    let flag = args.next();
    let arg = args.next();

    match (flag.as_deref(), arg) {
        (Some("-c") | Some("--command"), Some(command)) => {
            std::process::Command::new(command).spawn().ok();
        }
        _ => {
            std::process::Command::new("weston-terminal").spawn().ok();
        }
    }

    event_loop.run(None, &mut data, move |_| {
        // ShellState is running
    })?;

    Ok(())
}
