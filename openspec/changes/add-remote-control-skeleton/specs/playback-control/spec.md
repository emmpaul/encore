# Spec Delta

## Purpose

Lets a signed-in user steer playback on the Active Device of their account: play, pause, and move to the next or previous track.

## ADDED Requirements

### Requirement: Play and pause
The application SHALL offer a single play/pause control. It SHALL pause playback on the Active Device when playback is playing, and resume it when playback is paused.

#### Scenario: Pause
- **WHEN** a track is playing and the user activates the play/pause control
- **THEN** playback on the Active Device pauses

#### Scenario: Resume
- **WHEN** a track is paused and the user activates the play/pause control
- **THEN** playback on the Active Device resumes from the same position

#### Scenario: Control shows the available action
- **WHEN** playback is playing
- **THEN** the control presents the pause action, and when playback is paused it presents the play action

### Requirement: Next and previous
The application SHALL offer a next control and a previous control that ask the Active Device to skip to the next track and to the previous track.

#### Scenario: Next
- **WHEN** the user activates the next control
- **THEN** the Active Device skips to the next track

#### Scenario: Previous
- **WHEN** the user activates the previous control
- **THEN** the Active Device is asked to skip to the previous track

### Requirement: Commands give immediate feedback
After the user activates a control, the view SHALL reflect the expected result within 200 milliseconds, before Spotify confirms it, and SHALL show the state actually reported by Spotify within 3 seconds.

#### Scenario: Pause is reflected at once
- **WHEN** the user pauses playback
- **THEN** the view shows the paused state and stops advancing the elapsed time within 200 milliseconds

#### Scenario: Skip is confirmed
- **WHEN** the user activates the next control
- **THEN** the view shows the new track reported by Spotify within 3 seconds

#### Scenario: Command did not take effect
- **WHEN** Spotify's reported state contradicts the expected result of a command
- **THEN** the view shows the state reported by Spotify

#### Scenario: Quick presses reach Spotify in order
- **WHEN** the user activates a control while a previous command has not been answered yet
- **THEN** the view reflects the expected result at once, and the new command is sent only after the previous one is answered, so that Spotify receives the commands in the order they were pressed

### Requirement: Controls are disabled without a playable target
The play/pause, next and previous controls SHALL be disabled whenever there is no Active Device, and whenever the Active Device has nothing the application can show as a track.

#### Scenario: No active device
- **WHEN** the view shows "No active device"
- **THEN** the play/pause, next and previous controls are disabled

#### Scenario: Nothing to show
- **WHEN** the view shows "Nothing to show"
- **THEN** the play/pause, next and previous controls are disabled

#### Scenario: Device becomes active
- **WHEN** a Device becomes active with a track loaded
- **THEN** the controls become enabled

### Requirement: Controls follow what Spotify allows
When Spotify reports that an action is currently not allowed on the Active Device, the application SHALL disable the matching control.

#### Scenario: Skipping not allowed
- **WHEN** Spotify reports that skipping to the next track is not allowed
- **THEN** the next control is disabled while the other controls stay available

### Requirement: Command failures are reported
When a command fails, the application SHALL show a message naming the cause, SHALL keep the user signed in and on the same view, and SHALL then show the state reported by Spotify. The message SHALL disappear once a later command succeeds or after 10 seconds.

#### Scenario: Account without Premium
- **WHEN** a command is refused because the account does not have Spotify Premium
- **THEN** a message says that controlling playback requires Spotify Premium

#### Scenario: Active device disappeared
- **WHEN** a command is sent and the Active Device is no longer available
- **THEN** a message says that the device is no longer available, and the view shows "No active device" once Spotify reports it

#### Scenario: Network unreachable
- **WHEN** a command cannot reach Spotify
- **THEN** a message says that Spotify could not be reached, and the view returns to the last state reported by Spotify
