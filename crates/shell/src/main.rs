//! phoneos-shell: experiment for our future screen manager (Wayland compositor).
//!
//! Started from Smithay's "smallvil" example (MIT licence, Copyright (c) the
//! Smithay contributors). It runs inside a window on a Linux desktop, or straight on the screen
//! of a phone or the virtual phone (see `udev.rs`).
//! Phone changes so far: apps fill the screen between the status bar and the
//! gesture area (see `layout.rs`).
//!
//! Run in a desktop window: `cargo run -p phoneos-shell -- --command foot`.
//! Run on the real screen (from a text console or as a session):
//! `phoneos-shell --backend screen --command foot`.
#![allow(irrefutable_let_patterns)]

mod apps;
mod bars;
mod gestures;
mod handlers;
mod home;
mod homeapp;
mod icons;
mod kbd;
mod launcher;
mod layout;
mod lock;
mod panel;
mod text;
mod textin;

mod grabs;
mod input;
mod state;
mod udev;
mod winit;

/// Every role interface this shell offers, so loading the components for
/// one role does not warn about manifests that fill another.
pub const OFFERED_ROLES: &[(phoneos_roles::Role, phoneos_roles::InterfaceVersion)] = &[
    (phoneos_roles::Role::LockScreen, lock::LOCK_INTERFACE),
    (
        phoneos_roles::Role::Notifications,
        panel::NOTIFICATIONS_INTERFACE,
    ),
    (phoneos_roles::Role::Keyboard, kbd::KEYBOARD_INTERFACE),
    (phoneos_roles::Role::Launcher, homeapp::LAUNCHER_INTERFACE),
];

use smithay::reexports::{
    calloop::EventLoop,
    wayland_server::{Display, DisplayHandle},
};
pub use state::ShellState;

pub struct CalloopData {
    state: ShellState,
    display_handle: DisplayHandle,
    /// Set only in real-screen mode.
    udev: Option<udev::UdevData>,
}

/// Command-line options.
#[derive(Default)]
struct Options {
    /// "window" (inside a desktop) or "screen" (real screen). Auto when unset.
    backend: Option<String>,
    /// App to start once the shell is up.
    command: Option<String>,
    /// Start locked, with the lock screen from the lock-screen role.
    lock: bool,
    /// Start locked with this lock screen app instead (for development).
    lock_command: Option<String>,
    /// Run the notifications role (panel pulled down from the top).
    notifications: bool,
    /// Run the keyboard role (on-screen keyboard).
    keyboard: bool,
    /// Run the launcher role (the home screen app).
    launcher: bool,
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut o = Options::default();
        while let Some(a) = args.next() {
            match a.as_str() {
                "-c" | "--command" => {
                    o.command = Some(args.next().ok_or("--command needs a value")?)
                }
                "--lock" => o.lock = true,
                "--notifications" => o.notifications = true,
                "--keyboard" => o.keyboard = true,
                "--launcher" => o.launcher = true,
                "-l" | "--lock-command" => {
                    o.lock_command = Some(args.next().ok_or("--lock-command needs a value")?)
                }
                "-b" | "--backend" => {
                    o.backend = Some(args.next().ok_or("--backend needs a value")?)
                }
                other => return Err(format!("unknown option {other:?}")),
            }
        }
        Ok(o)
    }
}

/// The language picked in Settings wins over the session's default: set it
/// for us and for everything we start. Runs first, before any thread.
fn apply_user_language() -> Option<&'static str> {
    let tag = phoneos_locale::choice::read(&phoneos_locale::choice::user_file()?)?;
    for (key, value) in phoneos_locale::choice::environment(tag) {
        std::env::set_var(key, value);
    }
    Some(tag)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let picked_language = apply_user_language();
    // A phone has no window title bars: Qt apps we start draw none.
    std::env::set_var("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1");
    // Colours only on a terminal; plain text in the journal.
    let ansi = std::io::IsTerminal::is_terminal(&std::io::stdout());
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .with_ansi(ansi)
            .init();
    } else {
        tracing_subscriber::fmt().with_ansi(ansi).init();
    }
    if let Some(tag) = picked_language {
        tracing::info!(language = tag, "language picked in settings");
    }

    let mut event_loop: EventLoop<'static, CalloopData> = EventLoop::try_new()?;

    let display: Display<ShellState> = Display::new()?;
    let display_handle = display.handle();
    let state = ShellState::new(&mut event_loop, display);

    let mut data = CalloopData {
        state,
        display_handle,
        udev: None,
    };

    let opts = Options::parse(std::env::args().skip(1))?;
    let use_window = match opts.backend.as_deref() {
        Some("window") | Some("winit") => true,
        Some("screen") | Some("udev") => false,
        Some(other) => {
            return Err(format!("unknown backend {other:?} (use window or screen)").into())
        }
        // Inside a desktop session, open a window; otherwise take the screen.
        None => {
            std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()
        }
    };
    if use_window {
        crate::winit::init_winit(&mut event_loop, &mut data)?;
    } else {
        crate::udev::init_udev(&mut event_loop, &mut data)?;
    }
    tracing::info!(socket = ?data.state.socket_name, window = use_window, "shell started");

    if let Some(lock) = opts.lock_command {
        let dh = data.state.display_handle.clone();
        data.state.session_lock = Some(handlers::session_lock::offer(
            &dh,
            data.state.lock.pid_cell(),
        ));
        data.state.lock.start(lock::Source::Fixed(vec![lock]));
    } else if opts.lock {
        let dh = data.state.display_handle.clone();
        data.state.session_lock = Some(handlers::session_lock::offer(
            &dh,
            data.state.lock.pid_cell(),
        ));
        data.state.lock.start(lock::Source::from_system());
    }
    if opts.notifications {
        data.state.panel.start_from_system();
    }
    if opts.launcher {
        data.state.home_app.start_from_system();
    }
    if opts.keyboard {
        data.state.keyboard.start_from_system();
        // Tell apps there is a keyboard for their text fields.
        let dh = data.state.display_handle.clone();
        data.state.text_inputs.offer(&dh);
        // Type what the keyboard sends without a noticeable delay.
        event_loop.handle().insert_source(
            smithay::reexports::calloop::timer::Timer::from_duration(
                std::time::Duration::from_millis(20),
            ),
            |_, _, data| {
                data.state.type_from_keyboard();
                data.state.follow_text_fields();
                smithay::reexports::calloop::timer::TimeoutAction::ToDuration(
                    std::time::Duration::from_millis(20),
                )
            },
        )?;
    }
    // Watch the lock screen: unlock when it accepts the PIN, start it again
    // if it ends any other way. Also restart the notifications panel if it ended.
    event_loop.handle().insert_source(
        smithay::reexports::calloop::timer::Timer::from_duration(std::time::Duration::from_millis(
            250,
        )),
        |_, _, data| {
            data.state.check_lock();
            data.state.check_panel();
            data.state.check_keyboard();
            data.state.check_home_app();
            smithay::reexports::calloop::timer::TimeoutAction::ToDuration(
                std::time::Duration::from_millis(250),
            )
        },
    )?;

    if let Some(command) = opts.command {
        std::process::Command::new(command).spawn().ok();
    } else if use_window {
        std::process::Command::new("weston-terminal").spawn().ok();
    }

    event_loop.run(None, &mut data, move |_| {
        // ShellState is running
    })?;

    Ok(())
}
