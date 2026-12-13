## Summary

<!-- Describe the increment concisely and cite the relevant identifiers (e.g. FR-xx, QR-xx, C-xx, ADR-xxxx). -->

## Evidence

- **Before:** <!-- failing test, reproduction, or prior state -->
  **After:** <!-- passing test output, command results, or screenshot -->

## Merge Danger

**Door:** <!-- one-way or two-way -->

**Blast Radius:** <!-- e.g., low / module-local / cross-surface -->

## Design & Living Documentation Checklist

- [ ] No unagreed guesses: any new behavior, timeout, or edge case was clarified in `design/v1/01-open-questions-and-answers.md` or `design/v1/adr/`.
- [ ] Affected `design/v1/` documents (`REQ`, `ADR`, `ARCH`, `DM`, `CTR`, `SWD`, `PLAN`) updated in this PR.
- [ ] Backward-only document references (`00` -> `08`) and ID-free Mermaid diagrams preserved.
- [ ] `npm run docs:check` and relevant test suites (`cargo test --workspace`, `npm run mcp:test`, `web` lint/build/tests) pass.
- [ ] No secrets, API keys, or user media paths included in code, logs, or commits.
