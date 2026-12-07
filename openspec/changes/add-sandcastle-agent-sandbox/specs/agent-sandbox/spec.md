# Spec Delta

## Purpose

Lets a developer hand one GitHub issue of the roadmap to a coding agent that runs unattended in a sandbox, and get back a validated OpenSpec change, its implementation and a pull request, without giving the agent access to the host or the right to push.

## ADDED Requirements

### Requirement: One command runs one issue
The developer SHALL start a run with a single command naming one open issue of this repository. The run works on that issue only.

#### Scenario: Run started for an open issue
- **WHEN** the developer runs `npm run agent -- 7` and issue #7 is open
- **THEN** a run starts for issue #7 and prints the branch it will work on

#### Scenario: Missing or invalid issue number
- **WHEN** the developer runs the command with no argument, or with an argument that is not a positive whole number
- **THEN** the command exits with a non-zero status and a usage message within 10 seconds, and no sandbox is started

#### Scenario: Closed or unknown issue
- **WHEN** the named issue is closed or does not exist in this repository
- **THEN** the command exits with a non-zero status and says why within 10 seconds, and no sandbox is started

### Requirement: Preconditions are checked before the sandbox starts
The run SHALL refuse to start, with a message naming what is missing, when the agent credentials are absent, the sandbox image is not built, or the target branch already exists locally or on the remote.

#### Scenario: Credentials missing
- **WHEN** `.sandcastle/.env` is absent or has no agent token
- **THEN** the command exits with a non-zero status within 10 seconds, names the missing variable, and no sandbox is started

#### Scenario: Branch already exists
- **WHEN** the branch derived from the issue already exists locally or on `origin`
- **THEN** the command exits with a non-zero status within 10 seconds, names the branch, and changes nothing

### Requirement: The agent works in isolation
The agent SHALL run inside a container. The developer's working tree, current branch and uncommitted changes MUST be left unchanged by a run, and the agent MUST NOT hold any credential that can push to the repository or open a pull request.

#### Scenario: Host working tree untouched
- **GIVEN** the developer has uncommitted changes on their current branch
- **WHEN** a run completes, successfully or not
- **THEN** the current branch, its commits and the uncommitted changes are exactly as before the run

#### Scenario: Agent cannot push
- **WHEN** the agent tries to push or to open a pull request from inside the sandbox
- **THEN** GitHub refuses it for lack of permission

### Requirement: A validated plan precedes any code
The first phase of a run SHALL produce, on the run's branch, an OpenSpec change for the issue whose proposal references the issue. The run MUST stop before implementation when that change does not pass strict OpenSpec validation.

#### Scenario: Plan accepted
- **WHEN** the propose phase ends and the new change passes `openspec validate --strict`
- **THEN** the run continues to implementation on the same branch

#### Scenario: Plan rejected
- **WHEN** the propose phase ends with no new change, or with one that fails strict validation
- **THEN** the run stops with a non-zero status, prints the validation errors, keeps the branch locally, and pushes nothing

### Requirement: Implementation follows the project's rules
The implementation phase SHALL complete every task of the change. Every commit on the branch MUST follow Conventional Commits and MUST NOT carry any AI attribution.

#### Scenario: All tasks done
- **WHEN** the implementation phase ends
- **THEN** every tracked task of the change is checked, or the run stops without pushing and lists the unchecked tasks

#### Scenario: Commit messages checked
- **WHEN** a commit on the branch has a header that is not a Conventional Commit, or contains a `Co-Authored-By` line naming an AI model or a "Generated with" mention
- **THEN** the run stops without pushing and lists the offending commits

### Requirement: The workspace checks pass before delivery
Before anything is pushed, the run SHALL verify the branch with the workspace's formatting check, lint with warnings denied, and full test suite. A failing check MUST stop the run.

#### Scenario: Checks pass
- **WHEN** formatting, lint and tests all succeed on the branch
- **THEN** the run proceeds to delivery

#### Scenario: A check fails
- **WHEN** any of the checks fails
- **THEN** the run stops with a non-zero status, names the failing check, keeps the branch locally, and pushes nothing

### Requirement: Delivery as a pull request
A successful run SHALL push its branch, named `<type>/<issue>-<change-name>`, and open a pull request against the default branch whose body contains `Closes #<issue>` and links the OpenSpec change. The run prints the pull request URL.

#### Scenario: Pull request opened
- **WHEN** all checks pass
- **THEN** the branch is on `origin`, an open pull request references the issue with `Closes #<issue>`, and the command prints its URL and exits with status 0

#### Scenario: Pull request has no AI attribution
- **WHEN** the pull request is opened
- **THEN** its title follows Conventional Commits and neither its title nor its body mentions an AI model or a "Generated with" line

### Requirement: The sandbox can build and test the workspace
The sandbox image SHALL contain everything needed to build Encore and run its full test suite offline from Spotify, with the toolchain selected by `rust-toolchain.toml`.

#### Scenario: Fresh image runs the tests
- **WHEN** the image is built from a clean Docker cache and `cargo test --workspace` runs inside it on the default branch
- **THEN** the build and every test succeed

### Requirement: Every run leaves a record
Each run SHALL keep a log of the agent's output for each phase, and SHALL print where it is when the run ends, successfully or not.

#### Scenario: Log after a failed run
- **WHEN** a run stops at any phase
- **THEN** the command prints the path of the log for that phase, and the file exists
