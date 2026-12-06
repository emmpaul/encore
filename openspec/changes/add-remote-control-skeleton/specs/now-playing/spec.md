# Spec Delta

## Purpose

Shows a signed-in user what is playing on the Active Device of their account and keeps that information current without user action.

## ADDED Requirements

### Requirement: Current track is shown
While signed in and a track is loaded on the Active Device, the application SHALL show the track title, the names of all its artists, the album name, the name of the Active Device, and whether playback is playing or paused.

#### Scenario: Track playing
- **WHEN** a track is playing on the Active Device
- **THEN** the view shows its title, artists, album, the Active Device's name, and a playing state

#### Scenario: Track paused
- **WHEN** a track is loaded but paused on the Active Device
- **THEN** the view shows the same track information with a paused state

#### Scenario: Several artists
- **WHEN** the current track has more than one artist
- **THEN** all artist names are shown, in the order Spotify gives them

### Requirement: Playback progress is shown
The application SHALL show the elapsed time and the total duration of the current track. While the track is playing, the displayed elapsed time SHALL advance at least once per second without waiting for new information from Spotify, and SHALL never exceed the track duration.

#### Scenario: Progress advances while playing
- **WHEN** a track is playing and one second passes
- **THEN** the displayed elapsed time has advanced by about one second

#### Scenario: Progress holds while paused
- **WHEN** the track is paused
- **THEN** the displayed elapsed time does not advance

#### Scenario: Progress is corrected
- **WHEN** new information from Spotify gives an elapsed time different from the displayed one
- **THEN** the displayed elapsed time is set to the reported value

#### Scenario: End of track
- **WHEN** the displayed elapsed time reaches the track duration before new information arrives
- **THEN** the displayed elapsed time stays at the track duration

### Requirement: Playback state stays fresh
While the window is visible, a change of track, of playing or paused state, or of Active Device made anywhere on the account SHALL be reflected in the view within 3 seconds. While the window is not visible, the view SHALL be brought up to date within 3 seconds of the window becoming visible again.

#### Scenario: Track changed on another device
- **WHEN** the track changes on the Active Device while the window is visible
- **THEN** the view shows the new track within 3 seconds

#### Scenario: Window shown again
- **WHEN** the window becomes visible after having been hidden
- **THEN** the view shows the current playback state within 3 seconds

### Requirement: No active device is an explicit state
When the account has no Active Device, the application SHALL show a "No active device" state in place of track information. It SHALL NOT present this as an error and SHALL NOT try to activate a Device.

#### Scenario: Nothing is active
- **WHEN** the user is signed in and no Device is active on the account
- **THEN** the view shows "No active device" and no track information

#### Scenario: A device becomes active
- **WHEN** a Device becomes active while "No active device" is shown and the window is visible
- **THEN** the view shows that Device's playback within 3 seconds

### Requirement: Content that is not a track
When the Active Device is playing something that is not a music track, or has nothing loaded, the application SHALL show the Active Device's name with a "Nothing to show" state in place of track information.

#### Scenario: Podcast episode playing
- **WHEN** the Active Device is playing a podcast episode
- **THEN** the view shows the Active Device's name and "Nothing to show"

#### Scenario: Active device with nothing loaded
- **WHEN** a Device is active but has no item loaded
- **THEN** the view shows the Active Device's name and "Nothing to show"

### Requirement: Stale information is marked
When playback state cannot be obtained from Spotify, the application SHALL keep showing the last known state, SHALL mark it as possibly out of date, and SHALL clear the mark as soon as state is obtained again. It SHALL keep trying without user action.

#### Scenario: Connection lost
- **WHEN** Spotify cannot be reached while a track is shown
- **THEN** the last known track stays visible with an indication that the information may be out of date

#### Scenario: Connection restored
- **WHEN** Spotify becomes reachable again
- **THEN** the view shows the current playback state and the indication disappears

#### Scenario: Spotify asks the application to slow down
- **WHEN** Spotify responds that requests are being made too often
- **THEN** the application waits at least as long as Spotify asks before requesting again, and marks the information as possibly out of date meanwhile
