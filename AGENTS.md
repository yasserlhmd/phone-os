# Rules for AI agents working in this repository

These apply to every AI agent (Claude or others). People follow CONTRIBUTING.md,
which says the same things in more words.

1. **Read first.** Read `docs/ARCHITECTURE.md` and the RFCs that touch your change.
2. **Small pull requests.** One purpose per PR. Under about 400 changed lines unless it is generated or moved code.
3. **Tests with every change.** New logic needs unit tests. Bugs get a test that failed before the fix.
4. **Run `tools/check.sh`** before you push. CI runs the same checks and must be green.
5. **Rust by default.** `unsafe` is forbidden in our crates. QML only for screens. C only for kernel patches. Shell and Python only for build scripts.
6. **Interfaces need an RFC.** Changing a role, a manifest field, a D-Bus/Varlink interface, or anything another component depends on needs an RFC in `docs/rfc/` first.
7. **Privacy by default.** No network calls, telemetry, or data collection without an explicit user opt-in. Never add code that spoofs Play Integrity or other attestation.
8. **Arabic is first-class.** Any user-facing text must work right-to-left. Use `phoneos-locale` for direction and digits.
9. **Never simulate hardware results.** Hardware and carrier results come from real phones. Mark anything untested on hardware as such.
10. **Yaser approves** merges that touch security, user data, update or boot code, or public interfaces. An agent may review and approve other changes made by a different agent.
11. **Plain language** in docs and PR descriptions. Yaser is learning the terms; explain new ones or add them to `docs/glossary.md`.
