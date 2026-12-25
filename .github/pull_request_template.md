<!-- From 25 December 2026, 14:00 UTC, until the full Telegram app runs on Linux and Windows, we take only work that brings that closer, refactoring that gives all platforms one implementation, and the removal of code we no longer need. Everything else becomes a draft until after the launch: https://github.com/TelegramMessenger/Loom/issues/3576 -->
<!-- One open pull request per contributor, with one commit. It must apply cleanly to main of zed-industries/gpui as well as to our telegram branch, and matter for Telegram. Put all your fixes into that commit and list each one here, every separate fix earns 3 points: a bug or crash an app can hit, or a measured gain in whole-frame time or memory. Send general improvements to zed-industries/gpui. -->
<!-- Title: see "Pull request titles" in CONTRIBUTING.md, e.g. `gpui_platform_macos: End IME composition on mouse down`. -->

## Summary

What problem does this solve, how, and why does this change matter?
Use "Closes #123" for each issue resolved.
Include artifacts produced when testing: before/after screenshots, GIFs, videos, benchmarks.
For public API changes, link the prior discussion and describe the impact on applications using GPUI.

## Architecture

A new ability of gpui works on the Mac, Linux and Windows from its first request; a fix inside one system's backend stays there. A few lines are enough:

- **Shared part:** which file or type holds the logic, and which existing one does it extend or replace?
- **Platform step:** what is left for each system, and why can't it be shared?
- **Other systems:** how does it work on each of them? If it is for one system only, say what exists only there.
- **Run on:** which systems you ran it on. If you have no machine for one of them, write the code for it anyway and say that it wasn't run; we test it.

## Testing

Manually test your changes and report the results.
How can reviewers test this easily? Include the example or application used, setup, and steps.

- Tested on: platforms and display backends you ran it on.
- Not tested on: affected platforms and backends you didn't run it on, and why.
- Automated tests run:
- Not covered by a test:
- Failures that also occur on an unmodified `main`, if any:

## Self-review

Leave an item unticked and say why rather than ticking it anyway.

- [ ] I've reviewed my diff for quality, security, reliability, and performance.
- [ ] Tests cover the new or changed behavior.
- [ ] I've added a [release note fragment](https://github.com/zed-industries/gpui/blob/main/release_notes/README.md), or none is needed.
- [ ] The fragment includes migration steps for nontrivial upgrades, or none are needed.
