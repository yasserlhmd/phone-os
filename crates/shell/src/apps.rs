//! Which app is on screen, kept free of Smithay so it can be unit tested.
//!
//! Like any phone: one app at a time, in the order they were opened. Going
//! home hides the current app; previous and next walk the list.

/// What the shell should do after a change: hide one app, show another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switch<T> {
    /// App to take off the screen.
    pub hide: Option<T>,
    /// App to put on the screen (and give the keyboard to).
    pub show: Option<T>,
}

/// Open apps, oldest first, and which one is on screen.
#[derive(Debug)]
pub struct Apps<T> {
    list: Vec<T>,
    current: Option<usize>,
}

impl<T> Default for Apps<T> {
    fn default() -> Self {
        Apps {
            list: Vec::new(),
            current: None,
        }
    }
}

impl<T: Clone + PartialEq> Apps<T> {
    /// The app on screen, if any.
    pub fn current(&self) -> Option<&T> {
        self.current.and_then(|i| self.list.get(i))
    }

    /// The first open app matching `f`.
    pub fn find(&self, f: impl Fn(&T) -> bool) -> Option<&T> {
        self.list.iter().find(|a| f(a))
    }

    /// A new app opened: it goes on screen.
    pub fn open(&mut self, app: T) -> Switch<T> {
        let hide = self.current().cloned();
        self.list.push(app.clone());
        self.current = Some(self.list.len() - 1);
        Switch {
            hide,
            show: Some(app),
        }
    }

    /// An app closed. If it was on screen, the one before it (or after, if
    /// it was the first) takes its place.
    pub fn close(&mut self, app: &T) -> Switch<T> {
        let Some(i) = self.list.iter().position(|a| a == app) else {
            return Switch {
                hide: None,
                show: None,
            };
        };
        self.list.remove(i);
        match self.current {
            Some(c) if c == i => {
                self.current = if self.list.is_empty() {
                    None
                } else {
                    Some(i.saturating_sub(1).min(self.list.len() - 1))
                };
                Switch {
                    hide: None,
                    show: self.current().cloned(),
                }
            }
            Some(c) if c > i => {
                self.current = Some(c - 1);
                Switch {
                    hide: None,
                    show: None,
                }
            }
            _ => Switch {
                hide: None,
                show: None,
            },
        }
    }

    /// Go home: hide the app on screen.
    pub fn home(&mut self) -> Switch<T> {
        let hide = self.current().cloned();
        self.current = None;
        Switch { hide, show: None }
    }

    /// Show the app opened before the current one. From home, the most
    /// recent app comes back.
    pub fn previous(&mut self) -> Switch<T> {
        let target = match self.current {
            None => self.list.len().checked_sub(1),
            Some(0) => None,
            Some(c) => Some(c - 1),
        };
        self.go(target)
    }

    /// Show the app opened after the current one.
    pub fn next(&mut self) -> Switch<T> {
        let target = match self.current {
            Some(c) if c + 1 < self.list.len() => Some(c + 1),
            _ => None,
        };
        self.go(target)
    }

    fn go(&mut self, target: Option<usize>) -> Switch<T> {
        let Some(t) = target else {
            return Switch {
                hide: None,
                show: None,
            };
        };
        let hide = self.current().cloned();
        self.current = Some(t);
        Switch {
            hide,
            show: self.current().cloned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sw(hide: Option<char>, show: Option<char>) -> Switch<char> {
        Switch { hide, show }
    }

    #[test]
    fn open_home_and_back() {
        let mut a = Apps::default();
        assert_eq!(a.open('a'), sw(None, Some('a')));
        assert_eq!(a.open('b'), sw(Some('a'), Some('b')));
        assert_eq!(a.home(), sw(Some('b'), None));
        assert_eq!(a.current(), None);
        assert_eq!(
            a.previous(),
            sw(None, Some('b')),
            "from home, the latest app returns"
        );
    }

    #[test]
    fn previous_and_next_stop_at_the_ends() {
        let mut a = Apps::default();
        a.open('a');
        a.open('b');
        a.open('c');
        assert_eq!(a.next(), sw(None, None));
        assert_eq!(a.previous(), sw(Some('c'), Some('b')));
        assert_eq!(a.previous(), sw(Some('b'), Some('a')));
        assert_eq!(a.previous(), sw(None, None));
        assert_eq!(a.next(), sw(Some('a'), Some('b')));
    }

    #[test]
    fn closing_the_current_app_shows_the_one_before() {
        let mut a = Apps::default();
        a.open('a');
        a.open('b');
        a.open('c');
        assert_eq!(a.close(&'c'), sw(None, Some('b')));
        assert_eq!(
            a.close(&'a'),
            sw(None, None),
            "a hidden app closing changes nothing on screen"
        );
        assert_eq!(a.current(), Some(&'b'));
        assert_eq!(a.close(&'b'), sw(None, None));
        assert_eq!(a.current(), None);
    }
}
