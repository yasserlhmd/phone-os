//! Text fields in apps (the text-input-v3 Wayland protocol).
//!
//! Apps tell the compositor when one of their text fields becomes active
//! ("enable") or stops being active ("disable"). The shell uses this to
//! show the on-screen keyboard by itself when a field is tapped and put it
//! away when the field is left (RFC-0004). The shell does
//! not send text back over this protocol: typing still goes through the
//! keymap (see `ShellState::type_from_keyboard`), so every app works the
//! same way.
//!
//! Nothing here reads or logs what is typed or what the field holds.

use smithay::reexports::wayland_protocols::wp::text_input::zv3::server::{
    zwp_text_input_manager_v3::{self, ZwpTextInputManagerV3},
    zwp_text_input_v3::{self, ZwpTextInputV3},
};
use smithay::reexports::wayland_server::{
    backend::{ClientId, ObjectId},
    protocol::wl_surface::WlSurface,
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

use crate::state::ShellState;

/// Version of zwp_text_input_manager_v3 we offer.
const VERSION: u32 = 1;

/// What happened to the active text field after a request or a focus change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A text field in the focused app became active.
    Enabled,
    /// The active text field is gone (disabled, destroyed or lost focus).
    Disabled,
}

/// One text-input object an app made.
#[derive(Debug)]
struct Entry<K, C> {
    id: K,
    client: C,
    /// Enable (true) or disable (false) waiting for the next commit.
    pending: Option<bool>,
}

/// Which text field is active, kept apart from Wayland so it can be tested.
/// `K` names a text-input object and `C` the app (client) that made it.
#[derive(Debug)]
pub struct Fields<K, C> {
    entries: Vec<Entry<K, C>>,
    /// The app whose surface has keyboard focus.
    focus: Option<C>,
    /// The text-input object whose field is active now.
    active: Option<K>,
}

impl<K, C> Default for Fields<K, C> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            focus: None,
            active: None,
        }
    }
}

impl<K: PartialEq + Clone, C: PartialEq + Clone> Fields<K, C> {
    /// An app made a text-input object.
    pub fn add(&mut self, id: K, client: C) {
        self.entries.push(Entry {
            id,
            client,
            pending: None,
        });
    }

    /// Whether this app has keyboard focus now.
    pub fn is_focused(&self, client: &C) -> bool {
        self.focus.as_ref() == Some(client)
    }

    /// The app asked to enable (true) or disable (false) its field; this
    /// takes effect on the next commit.
    pub fn request(&mut self, id: &K, enable: bool) {
        if let Some(e) = self.entries.iter_mut().find(|e| &e.id == id) {
            e.pending = Some(enable);
        }
    }

    /// The app committed its requests.
    pub fn commit(&mut self, id: &K) -> Option<Change> {
        let e = self.entries.iter_mut().find(|e| &e.id == id)?;
        let pending = e.pending.take()?;
        if self.focus.as_ref() != Some(&e.client) {
            return None; // only the focused app may open the keyboard
        }
        match (pending, self.active.as_ref() == Some(id)) {
            (true, false) => {
                let was = self.active.replace(id.clone());
                (was.is_none()).then_some(Change::Enabled)
            }
            (false, true) => {
                self.active = None;
                Some(Change::Disabled)
            }
            _ => None,
        }
    }

    /// The app destroyed a text-input object.
    pub fn remove(&mut self, id: &K) -> Option<Change> {
        self.entries.retain(|e| &e.id != id);
        if self.active.as_ref() == Some(id) {
            self.active = None;
            return Some(Change::Disabled);
        }
        None
    }

    /// Keyboard focus moved to another app (or to none). Returns the
    /// objects to send `leave` to, the ones to send `enter` to, and whether
    /// the active field went away.
    pub fn set_focus(&mut self, client: Option<C>) -> (Vec<K>, Vec<K>, Option<Change>) {
        if self.focus == client {
            return (Vec::new(), Vec::new(), None);
        }
        let of = |c: &Option<C>| -> Vec<K> {
            self.entries
                .iter()
                .filter(|e| c.as_ref() == Some(&e.client))
                .map(|e| e.id.clone())
                .collect()
        };
        let leave = of(&self.focus);
        let enter = of(&client);
        self.focus = client;
        for e in &mut self.entries {
            e.pending = None;
        }
        let change = self.active.take().map(|_| Change::Disabled);
        (leave, enter, change)
    }
}

/// The text-input state the shell keeps.
#[derive(Debug, Default)]
pub struct TextInputs {
    fields: Fields<ObjectId, ClientId>,
    objects: Vec<ZwpTextInputV3>,
    /// The surface with keyboard focus (for `enter`/`leave`).
    focus: Option<WlSurface>,
    /// Changes the shell has not acted on yet.
    changes: Vec<Change>,
    offered: bool,
}

impl TextInputs {
    /// Offer text-input-v3 to apps (only when the shell runs a keyboard).
    pub fn offer(&mut self, dh: &DisplayHandle) {
        if !self.offered {
            dh.create_global::<ShellState, ZwpTextInputManagerV3, ()>(VERSION, ());
            self.offered = true;
        }
    }

    /// Keyboard focus moved to this surface (or to none).
    pub fn set_focus(&mut self, dh: &DisplayHandle, surface: Option<&WlSurface>) {
        if !self.offered {
            return;
        }
        let client = surface
            .and_then(|s| dh.get_client(s.id()).ok())
            .map(|c| c.id());
        let (leave, enter, change) = self.fields.set_focus(client);
        if let Some(old) = self.focus.take() {
            for o in self.objects.iter().filter(|o| leave.contains(&o.id())) {
                o.leave(&old);
            }
        }
        if let Some(new) = surface {
            for o in self.objects.iter().filter(|o| enter.contains(&o.id())) {
                o.enter(new);
            }
            self.focus = Some(new.clone());
        }
        self.changes.extend(change);
    }

    /// Take the changes the shell has not acted on yet.
    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }
}

impl GlobalDispatch<ZwpTextInputManagerV3, ()> for ShellState {
    fn bind(
        _state: &mut Self,
        _dh: &DisplayHandle,
        _client: &Client,
        resource: New<ZwpTextInputManagerV3>,
        _data: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(resource, ());
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for ShellState {
    fn request(
        state: &mut Self,
        client: &Client,
        _resource: &ZwpTextInputManagerV3,
        request: zwp_text_input_manager_v3::Request,
        _data: &(),
        _dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let zwp_text_input_manager_v3::Request::GetTextInput { id, .. } = request {
            let ti = init.init(id, ());
            let t = &mut state.text_inputs;
            t.fields.add(ti.id(), client.id());
            if t.fields.is_focused(&client.id()) {
                if let Some(f) = &t.focus {
                    ti.enter(f);
                }
            }
            t.objects.push(ti);
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for ShellState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwpTextInputV3,
        request: zwp_text_input_v3::Request,
        _data: &(),
        _dh: &DisplayHandle,
        _init: &mut DataInit<'_, Self>,
    ) {
        let t = &mut state.text_inputs;
        match request {
            zwp_text_input_v3::Request::Enable => t.fields.request(&resource.id(), true),
            zwp_text_input_v3::Request::Disable => t.fields.request(&resource.id(), false),
            zwp_text_input_v3::Request::Commit => {
                let change = t.fields.commit(&resource.id());
                t.changes.extend(change);
            }
            // Surrounding text, content type and cursor place are not used.
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _client: ClientId, resource: &ZwpTextInputV3, _data: &()) {
        let t = &mut state.text_inputs;
        let id = resource.id();
        t.objects.retain(|o| o.id() != id);
        let change = t.fields.remove(&id);
        t.changes.extend(change);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn focused() -> Fields<u32, &'static str> {
        let mut f = Fields::default();
        f.add(1, "app");
        f.add(2, "other");
        let (leave, enter, change) = f.set_focus(Some("app"));
        assert!(leave.is_empty());
        assert_eq!(enter, vec![1]);
        assert_eq!(change, None);
        f
    }

    #[test]
    fn enable_takes_effect_on_commit() {
        let mut f = focused();
        f.request(&1, true);
        assert_eq!(f.commit(&1), Some(Change::Enabled));
        // Committing again without a new request changes nothing.
        assert_eq!(f.commit(&1), None);
        f.request(&1, false);
        assert_eq!(f.commit(&1), Some(Change::Disabled));
    }

    #[test]
    fn apps_without_focus_cannot_open_the_keyboard() {
        let mut f = focused();
        f.request(&2, true);
        assert_eq!(f.commit(&2), None);
    }

    #[test]
    fn losing_focus_or_destroying_the_field_disables_it() {
        let mut f = focused();
        f.request(&1, true);
        f.commit(&1);
        let (leave, enter, change) = f.set_focus(Some("other"));
        assert_eq!(
            (leave, enter, change),
            (vec![1], vec![2], Some(Change::Disabled))
        );

        f.request(&2, true);
        assert_eq!(f.commit(&2), Some(Change::Enabled));
        assert_eq!(f.remove(&2), Some(Change::Disabled));
        assert_eq!(f.remove(&1), None);
    }
}
