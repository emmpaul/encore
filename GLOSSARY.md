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
