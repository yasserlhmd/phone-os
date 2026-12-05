# Contributing

Thank you for helping. This project is small: Yaser plus AI agents, and anyone
else who wants to join. The process is a light version of the one in the
build plan, sized for a few people.

## How a change gets in

1. **Start with an issue.** Say what is wrong or what you want, in plain words.
2. **Big or shared changes need an RFC.** If the change touches something other
   parts depend on (a role, a manifest field, a system interface, the update
   format), write a short proposal in `docs/rfc/` using the template there.
   Small internal changes skip this step.
3. **Make a branch and a small pull request.** One purpose per PR. Include
   tests and update the docs you affected.
4. **Checks run automatically (CI).** Formatting, lint, unit tests, a build for
   the phone's processor, licence and vulnerability scans, and shell-script
   checks. Red means fix before review. Run `tools/check.sh` to do the same on
   your computer first.
5. **Review.** One approval is needed. Yaser must approve anything that touches
   security, user data, boot or update code, or a public interface. AI-written
   code gets the same review as human code, and the person who submits it is
   responsible for it.
6. **Merge.** We squash-merge to `main`. The weekly image build picks it up.
7. **Test on a real phone** once we have one. Hardware results go in the issue.

## Code rules

- **Rust** for everything we write, unless there is a reason in an RFC.
  `unsafe` is forbidden in our crates. Use `thiserror` for errors; no `unwrap()`
  outside tests.
- **QML** only for screens (later, via CXX-Qt). **C** only for kernel patches,
  sent upstream when possible. **Shell/Python** only for build scripts.
- **Keep each crate to one job.** If a crate starts doing two things, split it.
- **Arabic first-class.** Every screen must work right-to-left and with Arabic
  digits.
- **Private by default.** Nothing leaves the phone unless the user turns it on.

## Commit messages

Short summary line in the present tense ("Add crash fallback to compd"), then a
blank line and a few lines on why. Reference the issue (`Fixes #12`).

## Licence

By contributing you agree that your work is licensed under MIT OR Apache-2.0,
like the rest of the project.
