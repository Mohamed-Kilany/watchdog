# Pull request

<!--
One branch + one PR per TASK.md item. Keep the diff single-purpose.
CI is the only build/test gate: do not paste local build output as evidence.
Never include tokens, ADB keys, `.env` files, private keys or unblurred camera frames.
-->

## Summary

- Task ID(s):
- Change type: `feature` / `fix` / `refactor` / `docs` / `chore`
- What changed and why:

## Risk and rollback

- Risk: `low` / `medium` / `high`
- Affected surfaces (host / UI / Android / protocol / docs):
- Rollback plan:

## CI gate

- [ ] Branch is based on `origin/master`
- [ ] No duplicate run for the same commit
- [ ] `all checks` is green (CI release artifacts only)
- [ ] New workflows are exercised by this PR when they change

## Milestone evidence

- [ ] `docs/PROGRESS.md` updated in this PR
- [ ] `docs/verification/README.md` row added for `[DEVICE]` work
- [ ] Verification record follows `docs/verification/TEMPLATE.md`
- [ ] Screenshots come from the real running UI; camera feeds blurred

## UI review (user-visible changes)

- [ ] Keyboard-only path works; focus is visible and managed
- [ ] Accessible name/role/state is correct
- [ ] WCAG 2.2 AA contrast; loading/empty/error states checked
- [ ] 1280 px, 768 px and 375 px layouts checked
- [ ] Playwright/axe coverage extended (demo and host suites when relevant)

## Security and privacy

- [ ] No secret, token, ADB key or private network detail added to docs/assets
- [ ] Bearer-token checks remain server-side for every new route
- [ ] Dependency changes pass cargo-deny and dependency review
- [ ] No new system `adb`, `ffmpeg` or Android SDK runtime dependency

## Reviewer notes

<!-- Focus areas, known limitations, follow-ups. -->
