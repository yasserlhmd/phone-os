# RFC-0001: Component and role model

- Status: Accepted 2026-12-05 by Yaser (code in `crates/roles` and `crates/compd`)
- Author: Claude, for Yaser
- Date: 2026-12-05

## Summary

The system has a fixed list of **roles**: slots that exactly one component
fills at a time, such as the keyboard or the lock screen. Each role has a
versioned interface. A **component** is a package with a manifest that says
which roles it fills. We ship a default for every role; users can swap in
another component safely and roll back with one tap.

## Why

We want the Linux spirit (anyone can replace any part) without losing the
polish and safety of a phone. Clear slots with tests make swapping safe.

## Proposal

### Roles

`phone-shell`, `desktop-shell`, `launcher`, `keyboard`, `lock-screen`,
`notifications`, `dialer`, `messages`, `web-view`, `assistant`, `theme`.
Adding a role needs an RFC.

`keyboard` and `lock-screen` see secrets. They get a stricter sandbox and a
mandatory security review. The lock screen never sees the PIN itself; it hands
input to the system authenticator.

### Interface versions

`major.minor`. A component built for `2.1` works on a system offering `2.1` to
`2.x`. A new major version is a breaking change; the system keeps the old major
for 12 months after deprecating it.

### Manifest (`component.toml`)

```toml
id = "org.example.swipe-keyboard"   # reverse-DNS, unique
name = "Swipe Keyboard"
version = "1.4.0"
provides = ["role:keyboard@2.1"]
permissions = ["input-method"]
stability = "beta"                  # stable | beta | private
```

Unknown fields are rejected, so typos are caught.

### Choosing and safety

- The default for each role is always installed.
- A user may choose any installed component whose role version works on the system.
- After **3 crashes in a row**, the user's choice is set aside and the default
  takes over until the user re-enables it. The default itself is never set aside.
- The previous choice is remembered; "roll back" returns to it.

### Conformance

Each role will get a test suite. A component must pass it, plus Arabic/RTL and
accessibility checks, before the store lists it.

## Privacy, security and Arabic/RTL

Components only get the permissions in their manifest that the user grants.
Secret-seeing roles are reviewed by hand. Theme tokens must include Arabic
fonts and mirrored layouts.

## Alternatives

- Fixed parts, no swapping (like iOS): polished but closed.
- Anything goes (like a desktop Linux distribution): open, but easy to break.

## Open questions

1. D-Bus or Varlink for the component manager's interface? (Decide in phase 4.)
2. Where the store signs and checks components (phase 5).
