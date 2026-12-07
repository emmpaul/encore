# Proposal

## Why

Every Encore change follows the same path: a GitHub issue, an OpenSpec change proposed from it, then a strict red-green implementation. That path is well defined enough to run unattended, but today it needs an interactive session on the developer's machine. [Sandcastle](https://github.com/mattpocock/sandcastle) runs a coding agent inside a Docker sandbox, so an agent can take an issue from the roadmap through to a pull request without access to the host and without holding a token that can push. The roadmap has fifteen open issues, so now is the right time.

## What Changes

- Add a developer command, `npm run agent -- <issue-number>`, that takes one GitHub issue of this repository through to a pull request:
  1. the agent proposes the OpenSpec change for the issue, following `openspec/config.yaml`;
  2. the orchestrator checks the change with `openspec validate --strict`;
  3. the agent implements the change task by task, red before green;
  4. the orchestrator runs `cargo fmt --check`, `cargo clippy` and `cargo test --workspace`;
  5. the branch is pushed and a pull request is opened that references the issue with `Closes #N`.
- Add a `.sandcastle/` directory: the orchestration script, the prompts for the propose and apply phases, a `.env.example`, and a Dockerfile with the stable Rust toolchain (rustfmt, clippy), the system libraries the workspace needs, the GitHub CLI, the OpenSpec CLI and Claude Code.
- Add a root `package.json` (private, Node only for this tooling) with `@ai-hero/sandcastle` and `tsx` as dev dependencies, and its lock file. `node_modules/` and Sandcastle's runtime files are git-ignored.
- Document the setup and its use in the README (tokens, image build, running an issue, what the agent may and may not do).
- Note in `docs/domains.md` that developer tooling capabilities belong to no product domain.

Out of scope for this change:

- Any change to the Encore crates (`core`, `spotify`, `app`) or their behaviour.
- Running agents in CI or on a schedule. Runs start only from a developer's command.
- Picking issues automatically (by label or milestone). Each run takes exactly one issue, named by the developer.
- Several agents in parallel, or a separate reviewer agent.
- Sandbox providers other than Docker (bwrap, Podman, remote providers) and agents other than Claude Code.
- A human review step between the plan and the code. The pull request is the review point (decision recorded in design.md).
- Merging the pull request, and archiving the change or closing the issue. Those stay manual.
- Verified macOS behaviour: the Docker image targets Linux. macOS hosts with Docker are expected to work but are not verified.

## Capabilities

### New Capabilities

- `agent-sandbox` (no product domain: developer tooling, see design.md): running a coding agent in a sandbox that turns one GitHub issue into a validated OpenSpec change, an implementation that passes the workspace checks, and a pull request.

### Modified Capabilities

None.

## Impact

- **Code**: no Rust code changes. New files: `.sandcastle/` (TypeScript orchestration, prompts, Dockerfile, `.env.example`, `.gitignore`), `package.json`, `package-lock.json`, `tsconfig.json`. Changes to `.gitignore`, `README.md` and `docs/domains.md`.
- **Dependencies**: Node.js 22 or later on the host, for development only. npm dev dependencies `@ai-hero/sandcastle` (MIT) and `tsx` (MIT). Neither is shipped with Encore, and both are compatible with MIT OR Apache-2.0.
- **Local system**: Docker on the host, and an image `sandcastle:encore` of a few GB. A git-ignored `.sandcastle/.env` holds `CLAUDE_CODE_OAUTH_TOKEN` and a read-only `GH_TOKEN`. Sandcastle keeps runtime worktrees and logs under `.sandcastle/`, and a Cargo cache in a git-ignored directory.
- **External systems**: GitHub (the agent reads issues; the host pushes and opens pull requests with the developer's own `gh` login) and the Anthropic API through Claude Code. The agent never contacts the real Spotify service, and neither do its tests.
- **Structure**: `docs/domains.md` gains a short note on tooling capabilities. No rule changes for the crates, and the architecture test is unaffected.
- **Roadmap**: tracked by issue #18, "add-sandcastle-agent-sandbox", closed when the change is archived.
