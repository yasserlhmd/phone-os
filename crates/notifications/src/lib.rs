//! Notifications for phone-os: apps send them over the standard freedesktop
//! D-Bus interface (`org.freedesktop.Notifications`); we keep them in a list
//! that the notifications panel (a QML screen, coming next) shows.
//!
//! [`store`] holds the list and its rules; [`server`] is the D-Bus side.

pub mod server;
pub mod store;
