# Design

## Context

See proposal.md for the motivation. The facts that shape the approach:

- The repository is a pure Rust workspace with no Node tooling. Sandcastle is a TypeScript library (`@ai-hero/sandcastle`) driven by a script that calls `run()`. Its Docker image is based on `node:22-bookworm`, and it reads secrets only from `.sandcastle/.env`.
- The project's rules live in `openspec/config.yaml` (its `context`, `rules` and `operations.apply.guidance`), `docs/domains.md` and `GLOSSARY.md`. The commit rules (Conventional Commits, no AI attribution) live in the developer's global Claude settings, which the sandbox cannot see. The repository has no `CLAUDE.md`, and the OpenSpec skills are installed globally on the host, not in the repository.
- Sandcastle facts this design relies on (from its guide):
  - `branchStrategy: { type: "branch", branch }` creates a worktree under `.sandcastle/worktrees/` and leaves the host's current branch alone.
  - A second `run()` naming the same branch checks out that branch.
  - Sandcastle never pushes.
  - Prompts accept `{{KEY}}` arguments and `` !`cmd` `` shell expressions, which run inside the sandbox.
  - `hooks.sandbox.onSandboxReady` runs commands before the agent starts.
  - `docker({ mounts })` bind-mounts host paths.
  - `maxIterations` with a completion signal loops the agent.
- The workspace builds without system development packages for iced (Wayland and X11 are loaded at run time). `keyring` on Linux may need D-Bus headers. The image must prove this with a full `cargo test --workspace` (see the spec).

## Goals / Non-Goals

**Goals:**

- Run the issue → propose → apply → PR path with no interaction, and with the host doing every step that needs write access to GitHub.
- Make the project's own rules reach the agent. The prompts must make it apply `openspec/config.yaml` through `openspec instructions`, exactly as an interactive session would.
- Fail closed: any doubt (validation, unchecked task, failed check, bad commit message) stops the run before the push and keeps the branch for inspection.

**Non-Goals:**

- Reusing the host's global Claude Code skills or settings inside the sandbox.
- Speeding up the first build. Caching is a convenience, not a requirement.

## Decisions

### Domain placement: tooling, outside the product domains

`agent-sandbox` describes how Encore is developed, not what Encore does, so no row of the domain table fits. Rule 8 of `docs/domains.md` ("one capability, one domain") is about product capabilities. This change adds a short "Tooling" paragraph saying that capabilities of the development tooling belong to no domain and must not touch `crates/`. No code lives in `crates/`, so rules 1 to 7 and the architecture test are unaffected.

Alternative: put it under `shell`. Rejected: `shell` is application behaviour, and the name would mislead.

### Orchestration in one host script, two agent phases

`.sandcastle/main.ts` runs on the host and does, in order:

1. **Preflight.** It parses the issue number and reads the issue with the host's `gh` (state, title, labels). It derives the branch and checks the `.env` variables, the image (`docker image inspect`) and that the branch does not exist, locally or with `git ls-remote`.
2. **Propose.** It calls `run()` with `propose-prompt.md`, `promptArgs: { ISSUE_NUMBER }` and `branchStrategy: { type: "branch", branch }`, from a fresh fetch of `origin/main` (`baseBranch: "origin/main"`, fetched first by the script).
3. **Plan gate.** In the branch's worktree, it finds the change the branch added under `openspec/changes/` and runs `openspec validate <name> --strict` on the host. It stops if there is not exactly one new change, or if validation fails.
4. **Apply.** It calls `run()` with `apply-prompt.md` on the same branch, with `maxIterations` set to the number of task groups plus two and the default completion signal. Each iteration does one task group and ends by emitting the signal once `openspec status` reports every task done.
5. **Commit gate.** It reads `git log origin/main..<branch>` and checks every header against the Conventional Commits pattern (types from `@commitlint/config-conventional`, header at most 100 characters). It also checks that no message holds an AI attribution trailer or a "Generated with" line. It then counts unchecked `- [ ]` tasks in the change's `tasks.md`.
6. **Workspace gate.** In a fresh container from the same image, with the branch's worktree mounted, it runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`. These checks run in the sandbox image, not on the host, so they match what the agent saw and do not depend on the host toolchain.
7. **Deliver.** With the developer's own `gh` login, it runs `git push -u origin <branch>` and `gh pr create --base main --head <branch>`. The title is `<type>(<change-name>): <change summary>`, and the body comes from the proposal's "Why" with `Closes #<issue>` and a link to the change. It prints the URL.

Every phase logs to `.sandcastle/logs/<issue>-<phase>.log`, and the script prints that path when it stops.

Alternatives:

- One `run()` with a single prompt that does both phases. Rejected: the plan could not be gated, and the spec requires a validated plan before code.
- `plan.resume()` for the second phase. Rejected: a resumed session carries the whole propose transcript into the apply phase. A fresh run reads the change from disk, which is what the apply workflow expects anyway.
- Sandcastle's `parallel-planner-with-review` template. Rejected as out of scope: one issue, one agent.

### Pure decisions in a small, tested module

The rules that decide something are pure functions in `.sandcastle/lib/`: parsing arguments, branch name from issue (number, title, labels), branch type, commit message check, PR title and body, count of unchecked tasks, and finding the new change in a diff. They are tested with `node --test` (run through `tsx`), red before green, without Docker, GitHub or Anthropic. `main.ts` only wires these functions to processes and Sandcastle calls, and is covered by the end-to-end verification task. This follows the project's TDD rule in the one place it applies to TypeScript. The rule "each scenario becomes a test of `core`" does not apply, since `core` is not touched.

Branch name: `<type>/<issue>-<slug>`. The slug is the issue title in kebab-case, because roadmap issues are titled with their change name (for example `add-device-selection`). The type is `feat` for the label `enhancement`, `fix` for `bug`, `docs` for `documentation`, and `chore` otherwise (for example `spike`). This matches the branch convention already used (`feat/1-add-remote-control-skeleton`).

### Credentials: the sandbox reads, the host writes

`.sandcastle/.env` holds `CLAUDE_CODE_OAUTH_TOKEN` (from `claude setup-token`) and a fine-grained `GH_TOKEN` limited to this repository, with Issues: read and Metadata: read. The agent needs `gh issue view` and nothing else on GitHub. Push and PR creation use the host's existing `gh auth`, which never enters the container. The developer still gets the automatic PR they asked for, and an agent misled by a prompt injection in an issue body cannot push or comment. `ANTHROPIC_API_KEY` is listed in `.env.example` as a commented alternative.

Alternative: give the agent a token with Contents and Pull requests write, and let it push and open the PR. Rejected: it widens what a compromised run can do, for no gain.

### Bringing the project's rules into the sandbox

The prompts are the only channel, so they state the rules explicitly:

- **Propose.** Read the issue (`` !`gh issue view {{ISSUE_NUMBER}} --json title,body,labels,milestone` ``). Run `openspec new change "<issue title>"`. Follow `openspec status` and `openspec instructions <artifact> --json` for every artifact, applying `context` and `rules`. Do not ask questions: record assumptions and unresolved questions in the design's Open Questions and in the PR. Run `openspec validate --strict`. Commit as `docs(<change>): propose <change>`.
- **Apply.** Run `openspec instructions apply --change <name> --json` and follow its guidance (red before green, one commit per task). Skip any guidance that needs GitHub write access (issue comments) and leave it for the PR. Never push.
- **Both.** Write everything in English and use `GLOSSARY.md`. Follow Conventional Commits. Never add AI attribution. No test may contact Spotify.

Install the OpenSpec CLI (`@fission-ai/openspec`) in the image at the version used on the host, so its instructions match.

Alternative: add a repository `CLAUDE.md` with these rules. Deferred: it would change interactive sessions too, and needs its own decision.

### Docker image

`.sandcastle/Dockerfile` starts from Sandcastle's generated Dockerfile (`node:22-bookworm`, non-root `agent` user with `AGENT_UID`/`AGENT_GID`, `git`, `curl`, `jq`, `gh`, Claude Code) and adds:

- `build-essential`, `pkg-config`, `libdbus-1-dev`;
- `rustup` installed for the `agent` user with the `stable` toolchain and `rustfmt`, `clippy`, so `rust-toolchain.toml` resolves without a download at run time;
- the OpenSpec CLI.

The image is named `sandcastle:encore` and built with `npx sandcastle docker build-image`. The Cargo registry (`/home/agent/.cargo/registry`) and the target directory (`CARGO_TARGET_DIR=/home/agent/target-cache`) are bind-mounted from `.sandcastle/cache/` on the host (git-ignored) through `docker({ mounts })`, so later runs do not rebuild everything. Cargo locks the target directory, so runs one after another are safe.

### Node tooling at the root

`package.json` is `private: true` and `type: "module"`, with `engines.node >= 22`, the dev dependencies `@ai-hero/sandcastle`, `tsx` and `@types/node`, and the scripts `agent` (`tsx .sandcastle/main.ts`) and `test:tooling` (`tsx --test .sandcastle/lib/*.test.ts`). `package-lock.json` is committed. `node_modules/` goes in the root `.gitignore`. Sandcastle's own `.sandcastle/.gitignore` covers `.env`, `logs/` and `worktrees/`, and this change adds `cache/`.

## Risks / Trade-offs

- [No human review between plan and code] → The plan gate is mechanical (strict validation), so a valid but wrong plan is implemented anyway. The PR is the review point, and it shows the plan commit separately. A later change can add a `--plan-only` stop if it proves needed.
- [Prompt injection through issue bodies] → Issues are written by the repository owner today. The agent holds a read-only GitHub token and no push rights, and the host pushes only after the gates pass.
- [Long or stuck runs] → Sandcastle's idle timeout (600 s without output) ends a stuck iteration, and `maxIterations` bounds the apply loop. The developer can stop a run with Ctrl-C (an `AbortSignal` is wired to SIGINT).
- [First build is slow and the image is large] → This is a one-time cost, reduced afterwards by the bind-mounted Cargo cache.
- [OpenSpec CLI version drift between host and image] → The Dockerfile pins the version. The README says to rebuild the image after upgrading OpenSpec.
- [Sandcastle API churn] → `@ai-hero/sandcastle` is pinned to an exact version in `package.json`, and upgrades are deliberate.
- [Anthropic usage cost] → Each run is started by hand, for one issue. Nothing runs on a schedule.

## Migration Plan

This is additive. To roll back, delete `.sandcastle/`, `package.json`, `package-lock.json` and `tsconfig.json`, revert the `.gitignore`, README and `docs/domains.md` edits, and remove the `sandcastle:encore` image.

## Open Questions

- Whether `libdbus-1-dev` is actually needed. The fresh-image test settles it, and removing it does not change the plan.
- The exact `maxIterations` margin for the apply loop. Tune it after the first real runs.
