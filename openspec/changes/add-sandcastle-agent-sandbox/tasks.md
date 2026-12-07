# Tasks

All work is development tooling with no product domain (see design.md, "Domain placement"). No file under `crates/` changes. Pure decisions live in `.sandcastle/lib/` and are tested with `npm run test:tooling`, red before green: run each new test, see it fail for the expected reason, then write the code. No test contacts Spotify, GitHub, Anthropic or Docker.

## 1. Node tooling scaffold

- [ ] 1.1 Add the root `package.json` (`private`, `type: "module"`, `engines.node >= 22`, exact-pinned dev dependencies `@ai-hero/sandcastle`, `tsx`, `@types/node`, scripts `agent` and `test:tooling`), a `tsconfig.json` restricted to `.sandcastle/`, and `node_modules/` in `.gitignore`. Verify: `npm ci` succeeds and `git status` shows no `node_modules/`
- [ ] 1.2 Generate `.sandcastle/` with `npx @ai-hero/sandcastle init --agent claude-code --sandbox docker --issue-tracker github-issues --template blank --create-label false --build-image false --image-name sandcastle:encore`, then add `cache/` to `.sandcastle/.gitignore`. Verify: `.sandcastle/.env.example`, `Dockerfile` and `.gitignore` exist, and `git check-ignore .sandcastle/.env .sandcastle/cache/x .sandcastle/logs/x .sandcastle/worktrees/x` lists all four
- [ ] 1.3 Rewrite `.sandcastle/.env.example` to list `CLAUDE_CODE_OAUTH_TOKEN`, a commented `ANTHROPIC_API_KEY`, and `GH_TOKEN` with the exact fine-grained permissions (this repository only; Issues: read; Metadata: read). Verify by reading the file against design.md, "Credentials"

## 2. Preflight decisions (`.sandcastle/lib/preflight.ts`)

- [ ] 2.1 Red: tests for parsing the command arguments. Accept one positive whole number. Reject no argument, `0`, `-3`, `7a` and two numbers, each with a usage message. Verify: `npm run test:tooling` fails on these tests only
- [ ] 2.2 Green: implement the argument parsing. Verify: `npm run test:tooling` passes
- [ ] 2.3 Red: tests for the branch derived from an issue. `{7, "add-search", [enhancement]}` gives `feat/7-add-search`, `bug` gives `fix/…`, `documentation` gives `docs/…`, `spike` or no label gives `chore/…`, and a title with spaces, capitals and a colon gives a kebab-case slug. Verify: the new tests fail
- [ ] 2.4 Green: implement the branch derivation. Verify: `npm run test:tooling` passes
- [ ] 2.5 Red: tests for the preflight verdict from observed facts (issue state, `.env` variables present, image present, branch present locally or remotely). A closed or unknown issue, a missing `CLAUDE_CODE_OAUTH_TOKEN` or `GH_TOKEN`, a missing image and an existing branch each give a refusal that names the cause, and all facts good give "go". Verify: the new tests fail
- [ ] 2.6 Green: implement the preflight verdict. Verify: `npm run test:tooling` passes

## 3. Gate decisions (`.sandcastle/lib/gates.ts`)

- [ ] 3.1 Red: tests for finding the change a branch added. From a list of paths added since `origin/main`, exactly one new directory under `openspec/changes/` (not `archive/`) gives its name. Zero or two give a refusal. Verify: the new tests fail
- [ ] 3.2 Green: implement it. Verify: `npm run test:tooling` passes
- [ ] 3.3 Red: tests for the commit message check. Valid headers for every `@commitlint/config-conventional` type, with and without a scope and with `!`, are accepted. These are refused, each named in the result: a header over 100 characters, an unknown type, an upper-case description, a trailing period, a `Co-Authored-By:` trailer naming Claude or another AI model, and a "Generated with" line. Verify: the new tests fail
- [ ] 3.4 Green: implement the commit check. Verify: `npm run test:tooling` passes
- [ ] 3.5 Red: tests for counting unchecked tasks in a `tasks.md`. `- [ ]`, `- []`, `- [~]` and `- [-]` count as unchecked. `- [x]`, `- [X]` and `- [ x]` count as done. Lines without a checkbox, including those under "Workflow follow-up", are ignored. The result lists the unchecked task lines. Verify: the new tests fail
- [ ] 3.6 Green: implement the count. Verify: `npm run test:tooling` passes

## 4. Delivery decisions (`.sandcastle/lib/delivery.ts`)

- [ ] 4.1 Red: tests for the pull request title and body built from the issue number, the branch type, the change name and the proposal text. The title is a Conventional Commit header of at most 100 characters. The body holds the proposal's "Why", a link to `openspec/changes/<name>/`, a list of the design's Open Questions when there are any, and `Closes #<issue>`, with no AI mention or "Generated with" line. Verify: the new tests fail
- [ ] 4.2 Green: implement them. Verify: `npm run test:tooling` passes

## 5. Sandbox image

- [ ] 5.1 Extend `.sandcastle/Dockerfile` as in design.md, "Docker image": `build-essential`, `pkg-config` and `libdbus-1-dev`; `rustup` stable with `rustfmt` and `clippy` for the `agent` user; the OpenSpec CLI pinned to the host's version (`openspec --version`). Verify: `npx sandcastle docker build-image --image-name sandcastle:encore` succeeds with `--no-cache` semantics (remove the image first)
- [ ] 5.2 Check the fresh image against the spec scenario "Fresh image runs the tests". On a clean checkout of `main` mounted in a container of the image, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` all succeed, and `openspec --version` and `gh --version` run. Drop `libdbus-1-dev` if the build succeeds without it, and record the outcome in design.md, "Open Questions"

## 6. Prompts

- [ ] 6.1 Write `.sandcastle/propose-prompt.md` following design.md, "Bringing the project's rules into the sandbox": read the issue through `` !`gh issue view {{ISSUE_NUMBER}} …` ``, create and fill the change through `openspec status` and `openspec instructions`, ask no questions, record open questions, run `openspec validate --strict`, make one Conventional Commit with no AI attribution, never push, and end with the completion signal. Verify by review against the spec requirement "A validated plan precedes any code"
- [ ] 6.2 Write `.sandcastle/apply-prompt.md`: take the change named in `{{CHANGE_NAME}}`, follow `openspec instructions apply`, do one task group per iteration with red before green and one commit per task, skip guidance that needs GitHub write access, never push, and emit the completion signal only when `openspec status` reports every task done. Verify by review against the spec requirement "Implementation follows the project's rules"

## 7. Orchestration (`.sandcastle/main.ts`)

- [ ] 7.1 Wire preflight. Read the issue and the branch facts with the host's `gh`, `git` and `docker`, then apply the verdict from group 2. Verify by hand, each within 10 seconds and with no container started (`docker ps` unchanged): `npm run agent` with no argument, `npm run agent -- 0`, `npm run agent -- 9999` (unknown), the number of a closed issue, a run with `.sandcastle/.env` moved away, and a run with the image removed
- [ ] 7.2 Wire the propose phase and the plan gate. Fetch `origin/main`, then `run()` with the `branch` strategy based on `origin/main`, the Docker sandbox with the cache mounts, and logging to `.sandcastle/logs/<issue>-propose.log`. Then find the new change (3.2) and run `openspec validate <name> --strict` on the host. Verify by `npm run test:tooling` still passing and by the end-to-end task 9.1
- [ ] 7.3 Wire the apply phase on the same branch, with `maxIterations` from the number of task groups, logging to `.sandcastle/logs/<issue>-apply.log`, and SIGINT wired to an `AbortSignal`. Verify by the end-to-end task 9.1
- [ ] 7.4 Wire the commit gate (3.4, 3.6) and the workspace gate (fmt, clippy with warnings denied, tests) in a fresh container of the image on the branch's worktree. Every refusal names its cause, prints the log path and exits non-zero without pushing. Verify by hand: on a throwaway local branch with a commit `Fix stuff.` and an unchecked task, the gates refuse and `git ls-remote origin <branch>` is empty
- [ ] 7.5 Wire delivery: `git push -u origin <branch>` and `gh pr create` with the title and body from group 4, using the host's `gh` login, then print the URL. Verify by the end-to-end task 9.1

## 8. Documentation

- [ ] 8.1 Add an "Agent runs (Sandcastle)" section to `README.md` covering: prerequisites (Node 22+, Docker); creating the two tokens with their exact permissions; `npm ci`; building the image; `npm run agent -- <issue>`; what each phase does; where logs and kept branches are; what the agent can never do (push, comment, open PRs); and rebuilding the image after an OpenSpec or Rust upgrade. Verify: following the section on a clean clone reaches a successful preflight
- [ ] 8.2 Add the "Tooling" paragraph to `docs/domains.md`: development tooling capabilities such as `agent-sandbox` belong to no domain and never touch `crates/`. Verify: `cargo test --workspace` (architecture test included) still passes

## 9. End-to-end verification

- [ ] 9.1 With the developer, pick one small open roadmap issue and run `npm run agent -- <issue>` from a branch with an uncommitted change. Verify each spec requirement: the host branch and its uncommitted change are unchanged; the propose log, the apply log and the plan commit exist; every commit passes the gate; the PR is open with `Closes #<issue>`, links the change and carries no AI attribution; and the command printed its URL
- [ ] 9.2 From inside a running sandbox (`docker exec` into the container while a run is active), try `git push` and `gh pr create`. Verify both are refused for lack of permission
- [ ] 9.3 Run `openspec validate add-sandcastle-agent-sandbox --strict`, `npm run test:tooling` and `cargo test --workspace` on this change's branch. Verify all pass. List in the PR what was not verified on macOS (everything on a macOS host)

## Workflow follow-up

- Close issue #18 when the change is archived, with a comment linking the archived change.
- If the end-to-end run in 9.1 used a roadmap issue, review its PR like any other before merging; the agent's PR does not bypass review.
