use smithay::{
    delegate_xdg_shell,
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords, PopupKind, PopupManager, Window,
    },
    input::{
        pointer::{Focus, GrabStartData as PointerGrabStartData},
        Seat,
    },
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            protocol::{wl_seat, wl_surface::WlSurface},
            Resource,
        },
    },
    utils::{Rectangle, Serial},
    wayland::{
        compositor::with_states,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
    },
};

use crate::{
    grabs::{MoveSurfaceGrab, ResizeSurfaceGrab},
    ShellState,
};

impl XdgShellHandler for ShellState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        tracing::info!("app window opened");
        // Phone behaviour: every app fills the area between the status bar
        // and the gesture area, and is told it is maximized.
        let area = self
            .space
            .outputs()
            .next()
            .and_then(|o| self.space.output_geometry(o))
            .map(|g| crate::layout::app_area(g.size.w, g.size.h));
        let position = match area {
            Some(a) => {
                surface.with_pending_state(|state| {
                    state.size = Some((a.w, a.h).into());
                    state.states.set(xdg_toplevel::State::Maximized);
                });
                (a.x, a.y)
            }
            None => (0, 0),
        };
        let pid = surface
            .wl_surface()
            .client()
            .and_then(|c| c.get_credentials(&self.display_handle).ok())
            .map(|c| c.pid);
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window.clone(), position, true);
        if pid.is_some_and(|p| self.lock.owns_pid(p)) {
            // The lock screen: on top of everything, not one of the apps.
            tracing::info!("lock screen showing");
            self.lock.set_window(window);
            self.raise_lock();
            return;
        }
        if pid.is_some_and(|p| self.keyboard.owns_pid(p)) {
            // The on-screen keyboard: its size at the bottom, hidden until
            // wanted, never maximized.
            self.space.unmap_elem(&window);
            if let (Some((w, h)), Some(t)) = (self.screen_size(), window.toplevel()) {
                let a = crate::kbd::area(w, h);
                t.with_pending_state(|state| {
                    state.size = Some((a.w, a.h).into());
                    state.states.unset(xdg_toplevel::State::Maximized);
                });
            }
            tracing::info!("keyboard ready");
            self.keyboard.set_window(window);
            self.show_keyboard_for_field();
            return;
        }
        if pid.is_some_and(|p| self.home_app.owns_pid(p))
            && self.home_app.set_window(window.clone())
        {
            // The launcher: in the app area, under apps, shown at home.
            tracing::info!("launcher ready");
            if self.at_home() {
                let focus = self.show_home_app();
                if let (Some(k), Some(f)) = (self.seat.get_keyboard(), focus) {
                    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    k.set_focus(self, Some(f), serial);
                }
                self.raise_lock();
            } else {
                self.space.unmap_elem(&window);
            }
            return;
        }
        if pid.is_some_and(|p| self.panel.owns_pid(p)) {
            self.space.unmap_elem(&window);
            if self.panel.add_window(window.clone()) {
                // A pop-up banner: its own height, under the status bar,
                // not maximized, never given the keyboard.
                if let (Some((w, _)), Some(t)) = (self.screen_size(), window.toplevel()) {
                    let a = crate::layout::popup_area(w);
                    t.with_pending_state(|state| {
                        state.size = Some((a.w, 0).into());
                        state.states.unset(xdg_toplevel::State::Maximized);
                    });
                }
                tracing::info!("notification pop-up opened");
                self.place_popup();
            } else {
                // The notifications panel: hidden until pulled down.
                tracing::info!("notifications panel ready");
            }
            return;
        }
        let sw = self.apps.open(window);
        self.apply_switch(sw);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let lock = self
            .lock
            .window()
            .filter(|w| w.toplevel() == Some(&surface))
            .cloned();
        if let Some(w) = lock {
            self.space.unmap_elem(&w);
            self.lock.window_closed(&w);
            // Unlocked only if the lock screen then exits with success;
            // until then nothing else may show.
            self.raise_lock();
            self.check_lock();
            return;
        }
        let kb = self
            .keyboard
            .window()
            .filter(|w| w.toplevel() == Some(&surface))
            .cloned();
        if let Some(w) = kb {
            let was_shown = self.keyboard.is_shown();
            self.popup_space.unmap_elem(&w);
            self.keyboard.window_closed(&w);
            if was_shown {
                if let Some(app) = self.apps.current().cloned() {
                    self.fit_app(&app);
                }
            }
            return;
        }
        let home = self
            .home_app
            .window()
            .filter(|w| w.toplevel() == Some(&surface))
            .cloned();
        if let Some(w) = home {
            self.space.unmap_elem(&w);
            self.home_app.window_closed(&w);
            tracing::info!("launcher window closed");
            return;
        }
        let popup = self
            .panel
            .popup()
            .filter(|w| w.toplevel() == Some(&surface))
            .cloned();
        if let Some(w) = popup {
            self.popup_space.unmap_elem(&w);
            self.panel.popup_closed(&w);
            tracing::info!("notification pop-up closed");
            return;
        }
        let panel = self
            .panel
            .window()
            .filter(|w| w.toplevel() == Some(&surface))
            .cloned();
        if let Some(w) = panel {
            let was_shown = self.panel.is_shown();
            self.space.unmap_elem(&w);
            self.panel.window_closed(&w);
            if was_shown {
                let sw = crate::apps::Switch {
                    hide: None,
                    show: self.apps.current().cloned(),
                };
                self.apply_switch(sw);
            }
            return;
        }
        let closed = self.apps.find(|w| w.toplevel() == Some(&surface)).cloned();
        if let Some(w) = closed {
            let sw = self.apps.close(&w);
            self.apply_switch(sw);
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            let geometry = positioner.get_geometry();
            state.geometry = geometry;
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let seat = Seat::from_resource(&seat).unwrap();

        let wl_surface = surface.wl_surface();

        if let Some(start_data) = check_grab(&seat, wl_surface, serial) {
            let pointer = seat.get_pointer().unwrap();

            let window = self
                .space
                .elements()
                .find(|w| w.toplevel().unwrap().wl_surface() == wl_surface)
                .unwrap()
                .clone();
            let initial_window_location = self.space.element_location(&window).unwrap();

            let grab = MoveSurfaceGrab {
                start_data,
                window,
                initial_window_location,
            };

            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        let seat = Seat::from_resource(&seat).unwrap();

        let wl_surface = surface.wl_surface();

        if let Some(start_data) = check_grab(&seat, wl_surface, serial) {
            let pointer = seat.get_pointer().unwrap();

            let window = self
                .space
                .elements()
                .find(|w| w.toplevel().unwrap().wl_surface() == wl_surface)
                .unwrap()
                .clone();
            let initial_window_location = self.space.element_location(&window).unwrap();
            let initial_window_size = window.geometry().size;

            surface.with_pending_state(|state| {
                state.states.set(xdg_toplevel::State::Resizing);
            });

            surface.send_pending_configure();

            let grab = ResizeSurfaceGrab::start(
                start_data,
                window,
                edges.into(),
                Rectangle::new(initial_window_location, initial_window_size),
            );

            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        // TODO popup grabs
    }
}

// Xdg Shell
delegate_xdg_shell!(ShellState);

fn check_grab(
    seat: &Seat<ShellState>,
    surface: &WlSurface,
    serial: Serial,
) -> Option<PointerGrabStartData<ShellState>> {
    let pointer = seat.get_pointer()?;

    // Check that this surface has a click grab.
    if !pointer.has_grab(serial) {
        return None;
    }

    let start_data = pointer.grab_start_data()?;

    let (focus, _) = start_data.focus.as_ref()?;
    // If the focus was for a different surface, ignore the request.
    if !focus.id().same_client_as(&surface.id()) {
        return None;
    }

    Some(start_data)
}

/// Should be called on `WlSurface::commit`
/// `windows` must include every toplevel we know, also ones not on screen
/// (the hidden notifications panel and the pop-up), so each gets its first
/// configure and can draw.
pub fn handle_commit<'a>(
    popups: &mut PopupManager,
    mut windows: impl Iterator<Item = &'a Window>,
    surface: &WlSurface,
) {
    // Handle toplevel commits.
    if let Some(window) = windows
        .find(|w| w.toplevel().unwrap().wl_surface() == surface)
        .cloned()
    {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .initial_configure_sent
        });

        if !initial_configure_sent {
            window.toplevel().unwrap().send_configure();
        }
    }

    // Handle popup commits.
    popups.commit(surface);
    if let Some(popup) = popups.find_popup(surface) {
        match popup {
            PopupKind::Xdg(ref xdg) => {
                if !xdg.is_initial_configure_sent() {
                    // NOTE: This should never fail as the initial configure is always
                    // allowed.
                    xdg.send_configure().expect("initial configure failed");
                }
            }
            PopupKind::InputMethod(ref _input_method) => {}
        }
    }
}

impl ShellState {
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel().unwrap().wl_surface() == &root)
        else {
            return;
        };

        let output = self.space.outputs().next().unwrap();
        let output_geo = self.space.output_geometry(output).unwrap();
        let window_geo = self.space.element_geometry(window).unwrap();

        // The target geometry for the positioner should be relative to its parent's geometry, so
        // we will compute that here.
        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;

        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}
