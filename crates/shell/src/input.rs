use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, TouchEvent,
    },
    input::{
        keyboard::FilterResult,
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
        touch::{DownEvent, MotionEvent as TouchMotion, UpEvent},
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::SERIAL_COUNTER,
};

use crate::state::ShellState;

impl ShellState {
    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event, .. } => {
                self.restore_keymap();
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);

                self.seat.get_keyboard().unwrap().input::<(), _>(
                    self,
                    event.key_code(),
                    event.state(),
                    serial,
                    time,
                    |_, _, _| FilterResult::Forward,
                );
            }
            InputEvent::TouchDown { event } => {
                let Some((w, h)) = self.screen_size() else {
                    return;
                };
                let pos = event.position_transformed((w, h).into());
                // While locked, every touch goes to the lock screen.
                if !self.lock.is_locked() && self.gestures.down(event.slot(), (pos.x, pos.y), h) {
                    return; // the shell keeps this finger
                }
                // A tap on a notification pop-up opens the panel.
                if !self.lock.is_locked() && self.on_popup(pos.x, pos.y) {
                    self.popup_press = Some(event.slot());
                    return;
                }
                // The on-screen keyboard is above home and apps.
                let on_keyboard = !self.lock.is_locked() && self.keyboard_under(pos).is_some();
                if self.own_home() && !on_keyboard {
                    if self.home_press.is_none() {
                        self.home_press = Some(crate::state::HomePress {
                            slot: event.slot(),
                            start: (pos.x, pos.y),
                            last: (pos.x, pos.y),
                            app: self.home.hit(pos.x, pos.y, w, h).cloned(),
                        });
                    }
                    return;
                }
                let Some(touch) = self.seat.get_touch() else {
                    return;
                };
                let serial = SERIAL_COUNTER.next_serial();
                let under = self.surface_under(pos);
                touch.down(
                    self,
                    under,
                    &DownEvent {
                        slot: event.slot(),
                        location: pos,
                        serial,
                        time: event.time_msec(),
                    },
                );
            }
            InputEvent::TouchMotion { event } => {
                let Some((w, h)) = self.screen_size() else {
                    return;
                };
                let pos = event.position_transformed((w, h).into());
                if self.gestures.motion(event.slot(), (pos.x, pos.y)) {
                    return;
                }
                if self.popup_press == Some(event.slot()) {
                    return;
                }
                if let Some(p) = &mut self.home_press {
                    if p.slot == event.slot() {
                        p.last = (pos.x, pos.y);
                        return;
                    }
                }
                let Some(touch) = self.seat.get_touch() else {
                    return;
                };
                let under = self.surface_under(pos);
                touch.motion(
                    self,
                    under,
                    &TouchMotion {
                        slot: event.slot(),
                        location: pos,
                        time: event.time_msec(),
                    },
                );
            }
            InputEvent::TouchUp { event } => {
                let Some((w, h)) = self.screen_size() else {
                    return;
                };
                let dir = self.bars.lang().dir;
                if let Some(result) = self.gestures.up(event.slot(), w, h, dir) {
                    if let Some(g) = result {
                        self.run_gesture(g);
                    }
                    return;
                }
                if self.popup_press == Some(event.slot()) {
                    self.popup_press = None;
                    tracing::info!("notification pop-up tapped");
                    self.open_panel();
                    return;
                }
                if let Some(p) = self.home_press.take() {
                    if p.slot == event.slot() {
                        let moved = (p.last.0 - p.start.0).hypot(p.last.1 - p.start.1);
                        // The screen is redrawn every frame, so a page turn
                        // shows at once.
                        let turned = self.home.swipe(p.start, p.last, w, h);
                        if !turned && moved < crate::gestures::TAP_SLOP {
                            if let Some(app) = &p.app {
                                self.launch(app);
                            }
                        }
                        return;
                    }
                    self.home_press = Some(p);
                }
                let Some(touch) = self.seat.get_touch() else {
                    return;
                };
                let serial = SERIAL_COUNTER.next_serial();
                touch.up(
                    self,
                    &UpEvent {
                        slot: event.slot(),
                        serial,
                        time: event.time_msec(),
                    },
                );
            }
            InputEvent::TouchFrame { .. } => {
                if let Some(touch) = self.seat.get_touch() {
                    touch.frame(self);
                }
            }
            InputEvent::TouchCancel { .. } => {
                self.gestures.cancel();
                self.popup_press = None;
                self.home_press = None;
                if let Some(touch) = self.seat.get_touch() {
                    touch.cancel(self);
                }
            }
            InputEvent::PointerMotion { .. } => {}
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let output = self.space.outputs().next().unwrap();

                let output_geo = self.space.output_geometry(output).unwrap();

                let pos = event.position_transformed(output_geo.size) + output_geo.loc.to_f64();

                let serial = SERIAL_COUNTER.next_serial();

                let pointer = self.seat.get_pointer().unwrap();

                let under = self.surface_under(pos);

                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location: pos,
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerButton { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();
                let keyboard = self.seat.get_keyboard().unwrap();

                let serial = SERIAL_COUNTER.next_serial();

                let button = event.button_code();

                let button_state = event.state();

                // On home, a click opens the app under it and a drag
                // sideways turns the page, like a finger.
                if self.own_home() && self.keyboard_under(pointer.current_location()).is_none() {
                    let p = pointer.current_location();
                    if let Some((w, h)) = self.screen_size() {
                        if ButtonState::Pressed == button_state {
                            self.home_drag = Some((p.x, p.y));
                        } else if let Some(start) = self.home_drag.take() {
                            let end = (p.x, p.y);
                            let moved = (end.0 - start.0).hypot(end.1 - start.1);
                            let turned = self.home.swipe(start, end, w, h);
                            if !turned && moved < crate::gestures::TAP_SLOP {
                                if let Some(app) = self.home.hit(p.x, p.y, w, h).cloned() {
                                    self.launch(&app);
                                }
                            }
                        }
                    }
                }
                if ButtonState::Pressed == button_state && !pointer.is_grabbed() {
                    if let Some((window, _loc)) = self
                        .space
                        .element_under(pointer.current_location())
                        .map(|(w, l)| (w.clone(), l))
                    {
                        self.space.raise_element(&window, true);
                        keyboard.set_focus(
                            self,
                            Some(window.toplevel().unwrap().wl_surface().clone()),
                            serial,
                        );
                        self.space.elements().for_each(|window| {
                            window.toplevel().unwrap().send_pending_configure();
                        });
                    } else {
                        self.space.elements().for_each(|window| {
                            window.set_activated(false);
                            window.toplevel().unwrap().send_pending_configure();
                        });
                        keyboard.set_focus(self, Option::<WlSurface>::None, serial);
                    }
                };

                pointer.button(
                    self,
                    &ButtonEvent {
                        button,
                        state: button_state,
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerAxis { event, .. } => {
                let source = event.source();

                let horizontal_amount = event.amount(Axis::Horizontal).unwrap_or_else(|| {
                    event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.
                });
                let vertical_amount = event.amount(Axis::Vertical).unwrap_or_else(|| {
                    event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.
                });
                let horizontal_amount_discrete = event.amount_v120(Axis::Horizontal);
                let vertical_amount_discrete = event.amount_v120(Axis::Vertical);

                let mut frame = AxisFrame::new(event.time_msec()).source(source);
                if horizontal_amount != 0.0 {
                    frame = frame.value(Axis::Horizontal, horizontal_amount);
                    if let Some(discrete) = horizontal_amount_discrete {
                        frame = frame.v120(Axis::Horizontal, discrete as i32);
                    }
                }
                if vertical_amount != 0.0 {
                    frame = frame.value(Axis::Vertical, vertical_amount);
                    if let Some(discrete) = vertical_amount_discrete {
                        frame = frame.v120(Axis::Vertical, discrete as i32);
                    }
                }

                if source == AxisSource::Finger {
                    if event.amount(Axis::Horizontal) == Some(0.0) {
                        frame = frame.stop(Axis::Horizontal);
                    }
                    if event.amount(Axis::Vertical) == Some(0.0) {
                        frame = frame.stop(Axis::Vertical);
                    }
                }

                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }
}
