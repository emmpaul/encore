# Spec Delta

## Purpose

Lets a user connect Encore to their own Spotify account using their own Client ID, stay signed in across restarts, and sign out.

## ADDED Requirements

### Requirement: Client ID is supplied by the user
The application SHALL ship without a Client ID. When no Client ID is stored, it SHALL show a first-run screen that asks for one, displays the exact redirect URI to register in the Spotify Developer Dashboard (`http://127.0.0.1:8898/callback`), and offers sign-in only once a Client ID has been entered.

#### Scenario: First launch
- **WHEN** the application starts with no stored Client ID
- **THEN** the first-run screen is shown with an empty Client ID field, the redirect URI to register, and a disabled sign-in action

#### Scenario: Client ID entered
- **WHEN** the user enters a non-empty Client ID on the first-run screen
- **THEN** the sign-in action becomes available

#### Scenario: Surrounding whitespace is ignored
- **WHEN** the user pastes a Client ID with leading or trailing whitespace
- **THEN** the Client ID is used and stored without that whitespace

#### Scenario: Blank Client ID
- **WHEN** the Client ID field contains only whitespace
- **THEN** the sign-in action stays disabled

### Requirement: Client ID is remembered
The application SHALL store the Client ID once sign-in has been started with it and SHALL reuse it on later launches without asking again.

#### Scenario: Relaunch after a Client ID was stored
- **WHEN** the application starts and a Client ID is stored but the user is signed out
- **THEN** the sign-in screen is shown with the stored Client ID pre-filled and the sign-in action available

### Requirement: Sign-in through the system browser
The application SHALL sign the user in by opening the Spotify authorization page in the system's default browser and receiving the result on the loopback redirect URI. It SHALL NOT ask for the Spotify password itself and SHALL NOT require a client secret.

#### Scenario: Successful sign-in
- **WHEN** the user starts sign-in and approves access in the browser
- **THEN** the application leaves the sign-in screen and shows the now-playing view

#### Scenario: Waiting for the browser
- **WHEN** sign-in has been started and the browser result has not arrived yet
- **THEN** the application shows that it is waiting for the browser and offers a way to cancel

#### Scenario: User cancels while waiting
- **WHEN** the user cancels a sign-in that is waiting for the browser
- **THEN** the application returns to the sign-in screen, signed out, and stops listening on the redirect URI

### Requirement: Sign-in failures are reported
When sign-in does not complete, the application SHALL stay signed out, SHALL return to the sign-in screen with the Client ID still filled in, and SHALL show a message naming the cause.

#### Scenario: Access denied in the browser
- **WHEN** the user refuses access on the Spotify authorization page
- **THEN** the sign-in screen is shown with a message that access was denied

#### Scenario: Client ID rejected
- **WHEN** Spotify rejects the Client ID or the redirect URI
- **THEN** the sign-in screen is shown with a message telling the user to check the Client ID and the registered redirect URI

#### Scenario: Redirect address unavailable
- **WHEN** sign-in is started while another program is using the loopback address of the redirect URI
- **THEN** the browser is not opened and the sign-in screen shows a message that the address is in use

#### Scenario: Network unreachable
- **WHEN** sign-in is started or completed while Spotify cannot be reached
- **THEN** the sign-in screen is shown with a message that Spotify could not be reached

### Requirement: Session survives restarts
After a successful sign-in, the application SHALL keep the user signed in across restarts without opening the browser again, for as long as Spotify still honours the stored credentials.

#### Scenario: Relaunch while signed in
- **WHEN** the application starts and valid stored credentials exist
- **THEN** the now-playing view is shown without any sign-in step

#### Scenario: Access expires during use
- **WHEN** the short-lived access granted by Spotify expires while the application is running
- **THEN** access is renewed without user action and the user stays on the current view

#### Scenario: Stored credentials no longer accepted
- **WHEN** Spotify refuses the stored credentials at launch or during renewal
- **THEN** the stored credentials are discarded and the sign-in screen is shown with a message that the session has ended

### Requirement: Credentials are stored in the system keyring
The application SHALL store the credentials that keep the user signed in only in the operating system's keyring. It SHALL NOT write them to its configuration file, to logs, or to any other plain file.

#### Scenario: Credentials after sign-in
- **WHEN** sign-in succeeds
- **THEN** the credentials are present in the system keyring and absent from the application's configuration file

#### Scenario: Keyring unavailable
- **WHEN** sign-in succeeds but the system keyring cannot be written
- **THEN** the user is signed in for the current run and is told that they will have to sign in again at the next launch

### Requirement: Sign-out
The application SHALL let a signed-in user sign out. Signing out SHALL remove the stored credentials and keep the stored Client ID.

#### Scenario: Sign out
- **WHEN** a signed-in user signs out
- **THEN** the sign-in screen is shown with the Client ID pre-filled, and the system keyring no longer holds the credentials

#### Scenario: Relaunch after sign-out
- **WHEN** the application starts after the user signed out
- **THEN** the sign-in screen is shown and no playback information is displayed
