# UI (TypeScript)

- The screen UI is a React, TypeScript and Vite app in `ui/` (spec: `docs/specs/jarvis-ui/spec.md`, ADR 0001). It holds no logic: it renders what Jarvis sends and reports taps.
- Run from `ui/`: `npm run build` (typecheck, Vite build to `ui/dist/`, then a check that `dist/index.html` has no root-absolute `src`/`href`), `npm run typecheck`, `npm run lint`, `npm test` (Vitest, tests in `ui/tests/`). `scripts/verify.sh` runs the last three; it runs `npm ci` only if `ui/node_modules` is missing.
- Every npm package needs Darren's approval and an exact version (no `^` or `~`; `ui/.npmrc` sets `save-exact`). Commit `package-lock.json`. `ui/dist/` and `ui/node_modules/` are git-ignored.
- Node runs on the Mac only. The Pi gets only the built `ui/dist/`.
