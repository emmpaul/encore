# Encore

A native desktop application for listening to Spotify: it plays audio on the computer it runs on and can also steer playback happening elsewhere.

## Language

**Device**:
Anything a Spotify account can play audio on, as Spotify Connect sees it: a phone, a speaker, the official app, or this application.
_Avoid_: Player, output, speaker

**Local Device**:
The Device that this application itself is; its audio comes out of the computer's configured sound output.
_Avoid_: Player, local player, internal player

**Remote Device**:
Any Device on the account other than the Local Device.
_Avoid_: External player, other client

**Active Device**:
The single Device on the account that is currently the target of playback commands.
_Avoid_: Current device, selected device

**Remote Control**:
Steering playback on a Remote Device without any audio passing through this application.
_Avoid_: Remote, controller mode

**Session**:
The period during which this application is authorised to act on a Spotify account, from sign-in until sign-out or until Spotify stops honouring the stored credentials.
_Avoid_: Login, auth, connection

**Client ID**:
The identifier of a Spotify developer app, supplied by each user for their own app; this application ships without one.
_Avoid_: API key, app key

**Redirect URI**:
The address Spotify sends the browser back to after sign-in, `http://127.0.0.1:8898/callback`; each user registers it in their own Spotify developer app.
_Avoid_: Callback URL, redirect URL, return address

**Credentials**:
What this application keeps in the system keyring so that the Session survives restarts; never the Spotify password, and never written to a plain file.
_Avoid_: Token, refresh token, login

**Playback State**:
What Spotify reports about playback on the account at a given moment: the Active Device, if any, and what it plays, with position, duration, whether it is playing, and which commands it allows.
_Avoid_: Player state, now playing, status

**Command**:
A request to the Active Device to change its playback: play, pause, next or previous.
_Avoid_: Action, control, instruction

**Stale**:
Said of the Playback State shown when the latest attempt to fetch it failed, so it may no longer match what is playing.
_Avoid_: Outdated, cached, offline
