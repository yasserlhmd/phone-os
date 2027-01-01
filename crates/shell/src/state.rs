use std::{ffi::OsString, sync::Arc};

use smithay::{
    desktop::{PopupManager, Space, Window, WindowSurfaceType},
    input::{Seat, SeatState},
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, LoopSignal, Mode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            Display, DisplayHandle,
        },
    },
    utils::{Logical, Point},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::xdg::XdgShellState,
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};

use crate::CalloopData;

/// A finger on the home screen, followed until it lifts.
pub struct HomePress {
    /// Which finger.
    pub slot: smithay::backend::input::TouchSlot,
    /// Where it touched down.
    pub start: (f64, f64),
    /// Where it is now.
    pub last: (f64, f64),
    /// The app under it when it touched down, if any.
    pub app: Option<crate::launcher::AppEntry>,
}

pub struct ShellState {
    pub start_time: std::time::Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,

    pub space: Space<Window>,
    /// Holds only the notification pop-up, drawn above everything (even the
    /// home screen) but below the lock screen, which takes it away.
    pub popup_space: Space<Window>,
    pub loop_signal: LoopSignal,

    // Smithay State
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub shm_state: ShmState,
    /// Lets apps hand us GPU buffers (linux-dmabuf). The global itself is
    /// created by the real-screen backend, which knows the graphics card.
    pub dmabuf_state: smithay::wayland::dmabuf::DmabufState,
    pub dmabuf_global: Option<smithay::wayland::dmabuf::DmabufGlobal>,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<ShellState>,
    pub data_device_state: DataDeviceState,
    pub popups: PopupManager,

    pub seat: Seat<Self>,

    /// Our status bar and gesture handle.
    pub bars: crate::bars::Bars,
    /// Open apps and which one is on screen.
    pub apps: crate::apps::Apps<Window>,
    /// The home screen (app grid), shown when no app is on screen.
    pub home: crate::home::Home,
    /// A finger on the home screen: a tap opens the app under it, a
    /// sideways swipe turns the page.
    pub home_press: Option<HomePress>,
    /// The launcher role's app, shown at home instead of our own grid
    /// once it has a window.
    pub home_app: crate::homeapp::HomeApp<Window>,
    /// Where a mouse button went down on the home screen.
    pub home_drag: Option<(f64, f64)>,
    /// The finger following a bottom-edge gesture, if any.
    pub gestures: crate::gestures::Tracker<smithay::backend::input::TouchSlot>,
    /// The lock screen, while the phone is locked.
    pub lock: crate::lock::Lock<Window>,
    /// The ext-session-lock global (made when the shell locks the phone).
    pub session_lock: Option<smithay::wayland::session_lock::SessionLockManagerState>,
    /// The lock screen's ext-session-lock surface, while it shows one.
    pub lock_surface: Option<smithay::wayland::session_lock::LockSurface>,
    /// The notifications panel (pulled down from the top).
    pub panel: crate::panel::Panel<Window>,
    /// A finger that went down on a notification pop-up.
    pub popup_press: Option<smithay::backend::input::TouchSlot>,
    /// The on-screen keyboard (keyboard role).
    pub keyboard: crate::kbd::Keyboard<Window>,
    /// Text fields in apps (text-input-v3), to show the keyboard by itself.
    pub text_inputs: crate::textin::TextInputs,
    /// The keyboard is showing because a text field asked for it.
    pub keyboard_for_field: bool,
    /// A text field in the focused app is active now.
    pub field_active: bool,
    /// The keymap we type the keyboard's characters with.
    pub typer: phoneos_keyboard::keymap::Keymap,
    /// Whether apps have our typing keymap now (instead of the normal one).
    pub typer_active: bool,
}

impl ShellState {
    pub fn new(event_loop: &mut EventLoop<CalloopData>, display: Display<Self>) -> Self {
        let start_time = std::time::Instant::now();

        let dh = display.handle();

        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let popups = PopupManager::default();

        // A seat is a group of keyboards, pointer and touch devices.
        // A seat typically has a pointer and maintains a keyboard focus and a pointer focus.
        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "winit");

        // Notify clients that we have a keyboard, for the sake of the example we assume that keyboard is always present.
        // You may want to track keyboard hot-plug in real compositor.
        seat.add_keyboard(Default::default(), 200, 25).unwrap();

        // Notify clients that we have a pointer (mouse)
        // Here we assume that there is always pointer plugged in
        seat.add_pointer();
        // Touchscreen (phones, and the virtual phone's tablet device).
        seat.add_touch();

        // A space represents a two-dimensional plane. Windows and Outputs can be mapped onto it.
        //
        // Windows get a position and stacking order through mapping.
        // Outputs become views of a part of the Space and can be rendered via Space::render_output.
        let space = Space::default();

        let socket_name = Self::init_wayland_listener(display, event_loop);

        // Get the loop signal, used to stop the event loop
        let loop_signal = event_loop.get_signal();

        Self {
            start_time,
            display_handle: dh,

            space,
            popup_space: Space::default(),
            loop_signal,
            socket_name,

            compositor_state,
            xdg_shell_state,
            shm_state,
            dmabuf_state: smithay::wayland::dmabuf::DmabufState::new(),
            dmabuf_global: None,
            output_manager_state,
            seat_state,
            data_device_state,
            popups,
            seat,
            bars: crate::bars::Bars::new(),
            home: {
                let tag = crate::bars::env_tag();
                crate::home::Home::new(
                    crate::bars::Lang::from_tag(&tag),
                    crate::bars::lang_code(&tag),
                )
            },
            home_press: None,
            home_drag: None,
            apps: Default::default(),
            gestures: Default::default(),
            lock: crate::lock::Lock::new(),
            session_lock: None,
            lock_surface: None,
            panel: crate::panel::Panel::default(),
            home_app: crate::homeapp::HomeApp::default(),
            popup_press: None,
            keyboard: crate::kbd::Keyboard::default(),
            text_inputs: Default::default(),
            keyboard_for_field: false,
            field_active: false,
            typer: phoneos_keyboard::keymap::Keymap::new(),
            typer_active: false,
        }
    }

    fn init_wayland_listener(
        display: Display<ShellState>,
        event_loop: &mut EventLoop<CalloopData>,
    ) -> OsString {
        // Creates a new listening socket, automatically choosing the next available `wayland` socket name.
        let listening_socket = ListeningSocketSource::new_auto().unwrap();

        // Get the name of the listening socket.
        // Clients will connect to this socket.
        let socket_name = listening_socket.socket_name().to_os_string();

        let loop_handle = event_loop.handle();

        loop_handle
            .insert_source(listening_socket, move |client_stream, _, state| {
                // Inside the callback, you should insert the client into the display.
                //
                // You may also associate some data with the client when inserting the client.
                let data = Arc::new(ClientState::default());
                let client = state
                    .display_handle
                    .insert_client(client_stream, data.clone())
                    .unwrap();
                // Remember the process id now: global filters run while the
                // display is busy and must not ask it (that would deadlock).
                if let Ok(c) = client.get_credentials(&state.display_handle) {
                    let _ = data.pid.set(c.pid);
                }
            })
            .expect("Failed to init the wayland event source.");

        // You also need to add the display itself to the event loop, so that client events will be processed by wayland-server.
        loop_handle
            .insert_source(
                Generic::new(display, Interest::READ, Mode::Level),
                #[allow(unsafe_code)]
                |_, display, state| {
                    // SAFETY: Smithay requires `unsafe` to borrow the display
                    // from the event source. We never drop the display here.
                    unsafe {
                        display
                            .get_mut()
                            .dispatch_clients(&mut state.state)
                            .unwrap();
                    }
                    Ok(PostAction::Continue)
                },
            )
            .unwrap();

        socket_name
    }

    pub fn surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        if self.lock.is_locked() {
            if let Some(s) = self.live_lock_surface() {
                return smithay::desktop::utils::under_from_surface_tree(
                    s.wl_surface(),
                    pos,
                    (0, 0),
                    WindowSurfaceType::ALL,
                )
                .map(|(s, p)| (s, p.to_f64()));
            }
        }
        self.keyboard_under(pos).or_else(|| self.app_under(pos))
    }

    /// The on-screen keyboard's surface under this point, when it shows.
    pub fn keyboard_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let kb = self
            .keyboard
            .window()
            .filter(|_| self.keyboard.is_shown())?;
        let loc = self.popup_space.element_location(kb)?;
        kb.surface_under(pos - loc.to_f64(), WindowSurfaceType::ALL)
            .map(|(s, p)| (s, (p + loc).to_f64()))
    }

    fn app_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        self.space
            .element_under(pos)
            .and_then(|(window, location)| {
                window
                    .surface_under(pos - location.to_f64(), WindowSurfaceType::ALL)
                    .map(|(s, p)| (s, (p + location).to_f64()))
            })
    }
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    /// The client's process id, read when it connected.
    pub pid: std::sync::OnceLock<i32>,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

impl ShellState {
    /// Size of the (first) screen in logical pixels.
    pub fn screen_size(&self) -> Option<(i32, i32)> {
        let o = self.space.outputs().next()?;
        let g = self.space.output_geometry(o)?;
        Some((g.size.w, g.size.h))
    }

    /// Carry out an app switch: take one app off screen, put another on
    /// (filling the app area) and give it the keyboard.
    pub fn apply_switch(&mut self, sw: crate::apps::Switch<Window>) {
        if let Some(w) = sw.hide {
            w.set_activated(false);
            if let Some(t) = w.toplevel() {
                t.send_pending_configure();
            }
            self.space.unmap_elem(&w);
        }
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let keyboard = self.seat.get_keyboard();
        match sw.show {
            Some(w) => {
                self.hide_home_app();
                let (x, y) = self
                    .screen_size()
                    .map(|(sw, sh)| {
                        let a = crate::layout::app_area(sw, sh);
                        (a.x, a.y)
                    })
                    .unwrap_or((0, 0));
                self.space.map_element(w.clone(), (x, y), true);
                self.fit_app(&w);
                if let (Some(k), Some(t)) = (keyboard, w.toplevel()) {
                    k.set_focus(self, Some(t.wl_surface().clone()), serial);
                    t.send_pending_configure();
                }
            }
            None if self.apps.current().is_none() => {
                let focus = self.show_home_app();
                if let Some(k) = keyboard {
                    k.set_focus(self, focus, serial);
                }
            }
            None => {}
        }
        self.place_popup();
        self.raise_lock();
        // Back in an app whose text field is still active.
        self.show_keyboard_for_field();
    }

    /// Put the notification pop-up on screen above apps, or take it off
    /// while the phone is locked or the panel is pulled down. It never gets
    /// the keyboard.
    pub fn place_popup(&mut self) {
        let Some(p) = self.panel.popup().cloned() else {
            return;
        };
        if self.lock.is_locked() || self.panel.is_shown() {
            self.popup_space.unmap_elem(&p);
            return;
        }
        let Some((w, _)) = self.screen_size() else {
            return;
        };
        let a = crate::layout::popup_area(w);
        self.popup_space.map_element(p.clone(), (a.x, a.y), false);
    }

    /// Whether this point is on the notification pop-up now on screen.
    pub fn on_popup(&self, x: f64, y: f64) -> bool {
        let Some(p) = self.panel.popup() else {
            return false;
        };
        self.popup_space
            .element_geometry(p)
            .is_some_and(|g| g.to_f64().contains((x, y)))
    }

    /// Keep the lock screen above every app and give it the keyboard.
    /// While locked with no lock screen window (it is starting again after
    /// a crash), take the apps off screen so nothing private shows.
    pub fn raise_lock(&mut self) {
        if !self.lock.is_locked() {
            return;
        }
        // The keyboard is drawn above everything, so it never shows while
        // locked (the lock screen has its own PIN pad).
        self.hide_keyboard();
        let Some(lock) = self.lock.window().cloned() else {
            let shown: Vec<Window> = self.space.elements().cloned().collect();
            for w in shown {
                self.space.unmap_elem(&w);
            }
            // A lock screen on ext-session-lock gets the keys; otherwise
            // nobody does until the lock screen is back.
            let focus = self.live_lock_surface().map(|s| s.wl_surface().clone());
            if let Some(k) = self.seat.get_keyboard() {
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                k.set_focus(self, focus, serial);
            }
            return;
        };
        self.space.raise_element(&lock, true);
        if let (Some(k), Some(t)) = (self.seat.get_keyboard(), lock.toplevel()) {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            k.set_focus(self, Some(t.wl_surface().clone()), serial);
        }
    }

    /// Act on what the lock noticed (see [`crate::lock::Lock::poll`]).
    pub fn check_lock(&mut self) {
        let event = self.lock.poll();
        self.after_lock_event(event);
    }

    /// The lock screen's ext-session-lock surface, if it is alive.
    pub fn live_lock_surface(&self) -> Option<&smithay::wayland::session_lock::LockSurface> {
        self.lock_surface.as_ref().filter(|s| s.alive())
    }

    /// Act on a change of the lock (from polling the program or from
    /// ext-session-lock).
    pub fn after_lock_event(&mut self, event: crate::lock::Event) {
        let lock_window = self.lock.window().cloned();
        match event {
            crate::lock::Event::Unlocked => {
                self.lock_surface = None;
                tracing::info!("unlocked");
                if let Some(w) = lock_window {
                    self.space.unmap_elem(&w);
                }
                // Back to whatever was on screen before (an app, or home).
                let sw = crate::apps::Switch {
                    hide: None,
                    show: self.apps.current().cloned(),
                };
                self.apply_switch(sw);
            }
            crate::lock::Event::Restarted => {
                // The old program's lock surface went with it.
                self.lock_surface = None;
                self.raise_lock();
            }
            crate::lock::Event::None => {}
        }
    }

    /// Start an app from the home screen.
    pub fn launch(&mut self, app: &crate::launcher::AppEntry) {
        tracing::info!(name = %app.name, cmd = ?app.exec, "launching app");
        if let Some((cmd, args)) = app.exec.split_first() {
            if let Err(e) = std::process::Command::new(cmd).args(args).spawn() {
                tracing::warn!("could not start {}: {e}", app.name);
            }
        }
    }

    /// Whether the home screen is showing (no app or panel on screen).
    pub fn at_home(&self) -> bool {
        self.apps.current().is_none() && !self.lock.is_locked() && !self.panel.is_shown()
    }

    /// Whether home is our own app grid: at home, and no launcher window
    /// (role not used, or the launcher is starting or crashed).
    pub fn own_home(&self) -> bool {
        self.at_home() && self.home_app.window().is_none()
    }

    /// Put the launcher's window in the app area (at home). Returns its
    /// surface for keyboard focus.
    pub fn show_home_app(&mut self) -> Option<WlSurface> {
        let w = self.home_app.window().cloned()?;
        let (x, y) = self
            .screen_size()
            .map(|(sw, sh)| {
                let a = crate::layout::app_area(sw, sh);
                (a.x, a.y)
            })
            .unwrap_or((0, 0));
        self.space.map_element(w.clone(), (x, y), true);
        // Under the panel if it is pulled down.
        if let Some(p) = self.panel.window().filter(|_| self.panel.is_shown()) {
            self.space.raise_element(p, true);
        }
        let t = w.toplevel()?;
        t.send_pending_configure();
        Some(t.wl_surface().clone())
    }

    /// Take the launcher's window off screen (an app is showing).
    pub fn hide_home_app(&mut self) {
        let Some(w) = self.home_app.window().cloned() else {
            return;
        };
        self.space.unmap_elem(&w);
        w.set_activated(false);
        if let Some(t) = w.toplevel() {
            t.send_pending_configure();
        }
    }

    /// Check on the launcher program (restart it if it ended).
    pub fn check_home_app(&mut self) {
        if let Some(w) = self.home_app.poll() {
            self.space.unmap_elem(&w);
        }
    }

    /// Pull the notifications panel down over whatever is on screen.
    pub fn open_panel(&mut self) {
        if self.lock.is_locked() || self.panel.is_shown() {
            return;
        }
        self.hide_keyboard();
        let Some(w) = self.panel.show() else {
            tracing::info!("notifications panel not ready yet");
            return;
        };
        let (x, y) = self
            .screen_size()
            .map(|(sw, sh)| {
                let a = crate::layout::app_area(sw, sh);
                (a.x, a.y)
            })
            .unwrap_or((0, 0));
        self.space.map_element(w.clone(), (x, y), true);
        self.space.raise_element(&w, true);
        if let (Some(k), Some(t)) = (self.seat.get_keyboard(), w.toplevel()) {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            k.set_focus(self, Some(t.wl_surface().clone()), serial);
            // Active tells the panel it is on screen (it then stops pop-ups
            // for what it lists).
            w.set_activated(true);
            t.send_pending_configure();
        }
        tracing::info!("notifications panel shown");
        self.place_popup();
        self.raise_lock();
    }

    /// Put the notifications panel away; back to the app or home screen.
    pub fn close_panel(&mut self) {
        let Some(w) = self.panel.hide() else {
            return;
        };
        self.space.unmap_elem(&w);
        w.set_activated(false);
        if let Some(t) = w.toplevel() {
            t.send_pending_configure();
        }
        tracing::info!("notifications panel hidden");
        let sw = crate::apps::Switch {
            hide: None,
            show: self.apps.current().cloned(),
        };
        self.apply_switch(sw);
    }

    /// Check on the notifications panel program (restart it if it ended).
    pub fn check_panel(&mut self) {
        let window = self.panel.window().cloned();
        if self.panel.poll() {
            if let Some(w) = window {
                self.space.unmap_elem(&w);
            }
        }
    }

    /// Act on a finished bottom-edge gesture.
    pub fn run_gesture(&mut self, g: crate::gestures::Gesture) {
        use crate::gestures::Gesture;
        tracing::info!(?g, "gesture");
        if g == Gesture::OpenPanel {
            self.open_panel();
            return;
        }
        if g == Gesture::ToggleKeyboard {
            self.toggle_keyboard();
            return;
        }
        if g == Gesture::Home {
            self.hide_keyboard();
        }
        if self.panel.is_shown() {
            // Any bottom-edge gesture first puts the panel away.
            self.close_panel();
            if g == Gesture::Home {
                let sw = self.apps.home();
                self.apply_switch(sw);
            }
            return;
        }
        let sw = match g {
            Gesture::Home => self.apps.home(),
            Gesture::PreviousApp => self.apps.previous(),
            Gesture::NextApp => self.apps.next(),
            Gesture::OpenPanel | Gesture::ToggleKeyboard => return,
        };
        self.apply_switch(sw);
    }

    /// Give an app the space above the keyboard while it shows, or the
    /// whole app area otherwise.
    pub fn fit_app(&self, w: &Window) {
        let Some((sw, sh)) = self.screen_size() else {
            return;
        };
        let a = crate::layout::app_area(sw, sh);
        let h = if self.keyboard.is_shown() {
            a.h - crate::kbd::area(sw, sh).h
        } else {
            a.h
        };
        if let Some(t) = w.toplevel() {
            t.with_pending_state(|state| state.size = Some((a.w, h.max(1)).into()));
            t.send_pending_configure();
        }
    }

    /// Show or hide the on-screen keyboard (a tap on the end of the
    /// gesture bar).
    pub fn toggle_keyboard(&mut self) {
        if self.keyboard.is_shown() {
            self.hide_keyboard();
        } else {
            self.show_keyboard();
        }
    }

    /// Put the keyboard on screen at the bottom. Never while locked; it
    /// never gets the keyboard focus (the app keeps it).
    pub fn show_keyboard(&mut self) {
        if self.lock.is_locked() || self.keyboard.is_shown() {
            return;
        }
        if self.panel.is_shown() {
            self.close_panel();
        }
        let Some(w) = self.keyboard.show() else {
            tracing::info!("keyboard not ready yet");
            return;
        };
        let Some((sw, sh)) = self.screen_size() else {
            return;
        };
        let a = crate::kbd::area(sw, sh);
        // Drawn with the pop-up, above home and apps.
        self.popup_space.map_element(w.clone(), (a.x, a.y), false);
        if let Some(app) = self.apps.current().cloned() {
            self.fit_app(&app);
        }
        tracing::info!("keyboard shown");
        self.raise_lock();
    }

    /// Take the keyboard off screen and give the app its full height back.
    pub fn hide_keyboard(&mut self) {
        self.keyboard_for_field = false;
        let Some(w) = self.keyboard.hide() else {
            return;
        };
        self.popup_space.unmap_elem(&w);
        if let Some(app) = self.apps.current().cloned() {
            self.fit_app(&app);
        }
        tracing::info!("keyboard hidden");
    }

    /// Show the keyboard when a text field in the app in front becomes
    /// active, and put it away when that field is left (unless the user
    /// opened the keyboard by hand).
    pub fn follow_text_fields(&mut self) {
        use crate::textin::Change;
        for c in self.text_inputs.take_changes() {
            match c {
                Change::Enabled => {
                    self.field_active = true;
                    self.show_keyboard_for_field();
                }
                Change::Disabled => {
                    self.field_active = false;
                    if self.keyboard_for_field {
                        self.hide_keyboard();
                        tracing::info!("keyboard put away: the text field was left");
                    }
                }
            }
        }
    }

    /// Show the keyboard for the active text field, if it is not showing.
    /// Also called when the keyboard program's window first appears, so a
    /// field that became active before then still gets the keyboard.
    pub fn show_keyboard_for_field(&mut self) {
        // Not on the home screen: the app's field is out of sight there.
        if !self.field_active || self.keyboard.is_shown() || self.at_home() {
            return;
        }
        self.show_keyboard();
        if self.keyboard.is_shown() {
            self.keyboard_for_field = true;
            tracing::info!("keyboard shown for a text field");
        }
    }

    /// Check on the keyboard program (restart it if it ended).
    pub fn check_keyboard(&mut self) {
        let window = self.keyboard.window().cloned();
        if self.keyboard.poll() {
            if let Some(w) = window {
                self.popup_space.unmap_elem(&w);
            }
        }
    }

    /// Type what the keyboard sent into the app in front. Never logs the
    /// text. Nothing is typed while the phone is locked.
    pub fn type_from_keyboard(&mut self) {
        use phoneos_keyboard::keymap::Sym;
        use phoneos_keyboard::message::Message;
        for m in self.keyboard.take_messages() {
            if self.lock.is_locked() {
                continue;
            }
            match m {
                Message::Text(t) => {
                    tracing::info!("typed from the keyboard");
                    for c in t.chars() {
                        self.type_sym(Sym::Char(c));
                    }
                }
                Message::Key(k) => {
                    tracing::info!("typed from the keyboard");
                    self.type_sym(Sym::Special(k));
                }
                Message::Hide => self.hide_keyboard(),
            }
        }
    }

    /// Press and release one key for this symbol, switching apps to our
    /// typing keymap first if needed.
    fn type_sym(&mut self, sym: phoneos_keyboard::keymap::Sym) {
        use smithay::backend::input::KeyState;
        use smithay::input::keyboard::FilterResult;
        let Some(k) = self.seat.get_keyboard() else {
            return;
        };
        let (code, changed) = self.typer.code(sym);
        if changed || !self.typer_active {
            if let Err(e) = k.set_keymap_from_string(self, self.typer.to_xkb()) {
                tracing::warn!("typing keymap rejected: {e:?}");
                return;
            }
            self.typer_active = true;
        }
        let time = u32::try_from(self.start_time.elapsed().as_millis()).unwrap_or(0);
        for state in [KeyState::Pressed, KeyState::Released] {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            k.input::<(), _>(self, code.into(), state, serial, time, |_, _, _| {
                FilterResult::Forward
            });
        }
    }

    /// A real keyboard was used: give apps the normal keymap back.
    pub fn restore_keymap(&mut self) {
        if !self.typer_active {
            return;
        }
        if let Some(k) = self.seat.get_keyboard() {
            if let Err(e) = k.set_xkb_config(self, Default::default()) {
                tracing::warn!("could not restore the keymap: {e:?}");
            }
        }
        self.typer_active = false;
    }
}
