# 4. Login (OPAQUE)

## 4.1 Overview

BlackBoxus authenticates users with OPAQUE (RFC 9807), an asymmetric password-authenticated key exchange. The client proves it knows the OPAQUE password `OPW` (Section 3.5), and the two sides agree on a fresh session key, without the server ever receiving `OPW` or anything that allows an offline guessing attack, not even during registration.

`OPW` is derived from the master password *and* the Secret Key, so it has at least 128 bits of entropy. Online guessing through the login endpoint is therefore hopeless, and a stolen OPAQUE record cannot be cracked offline.

## 4.2 Configuration

| Item | Value |
| --- | --- |
| OPRF | ristretto255-SHA512 |
| Key exchange | 3DH over ristretto255 with SHA-512 |
| Key stretching function | Identity. `OPW` is already stretched by Argon2id (Section 3.5) |
| Context | `"BlackBoxus v1 login"` |
| Client identity | Canonical email address (4.3) |
| Server identity | Canonical server origin (4.3) |
| Credential identifier | Canonical email address |

Both identities are bound into the key exchange. A login transcript made with one server or account cannot be replayed to another.

## 4.3 Identities

### Client identity

The client identity is the user's email address, canonicalised by:

1. removing leading and trailing white space;
2. normalising to Unicode NFKC;
3. converting to lower case.

The result MUST be at most 254 bytes of UTF-8 and MUST contain exactly one `@` with at least one character on each side.

Changing the email address therefore requires a new OPAQUE registration (Section 4.6).

### Server identity

The server identity is the server's origin as configured in the client, for example `https://api.example.org`: scheme and host in lower case, an optional port, and no path or trailing slash. It MUST use `https`, except that `http://localhost` and `http://127.0.0.1`, with an optional port, are allowed for local development.

The origin comes from the client's own configuration, never from the server.

## 4.4 Registration

Registration happens when an account is created (Section 3.6), and again whenever `OPW` changes.

```
Client                                            Server
------                                            ------
(state, request) = RegistrationStart(OPW)
                     request, email  ──────────►
                                                  response = RegistrationResponse(
                                                      setup, request, credential_id)
                                     ◄──────────  response
upload = RegistrationFinish(state, OPW, response,
                            client_id, server_id)
                     upload          ──────────►
                                                  record = RegistrationFinish(upload)
                                                  store record for credential_id
```

The client MUST discard the OPAQUE export key. Protocol version 1 does not use it.

The server MUST NOT accept a registration upload that would replace an existing record, except during an authenticated password or email change for that same account.

## 4.5 Login

Login has three round trips. The first only fetches the inputs the client needs to compute `OPW`.

```
Client                                            Server
------                                            ------
                     email           ──────────►
                                     ◄──────────  salt, Argon2id parameters  (Section 3.8)
validate parameters; derive OPW (Section 3.5)
(state, KE1) = LoginStart(OPW)
                     email, KE1      ──────────►
                                                  (state, KE2) = LoginStart(setup, record,
                                                      KE1, credential_id, identities, context)
                                     ◄──────────  KE2
(KE3, session_key) = LoginFinish(state, OPW, KE2,
                                 identities, context)
                     KE3             ──────────►
                                                  session_key = LoginFinish(state, KE3,
                                                      identities, context)
```

If `LoginFinish` fails on the client, the client MUST stop and report that the password, Secret Key or server is wrong, without distinguishing between them. If it fails on the server, the server MUST reject the session.

### Unknown accounts

When no record exists for the credential identifier, the server MUST still answer with a well-formed `KE2`, created from a fake record as described in RFC 9807 Section 10.9, so that responses do not reveal which email addresses have accounts. Login then fails at the client in the same way as a wrong password.

### Server login state

The server's state between `KE2` and `KE3` contains ephemeral secrets. It MUST be kept only on the server, MUST expire within 60 seconds, and MUST be deleted after one use.

## 4.6 Session token

Both sides derive a session token from the OPAQUE session key:

```
session_token = HKDF-SHA-256(salt = empty, IKM = session_key,
                             info = "BlackBoxus v1 session-token", L = 32)
```

The token is never sent during login; each side computes it independently. Afterwards the client presents it as a bearer token on API requests.

The server MUST store only `SHA-256(session_token)`, never the token itself, together with the account, device and expiry. Session lifetimes are defined with the server API (Section 12).

## 4.7 Server setup

The OPAQUE server setup (the OPRF seed and the server's long-term key pair) is the server's most sensitive secret:

- It MUST be generated with a CSPRNG and kept in the hosting platform's secret store, never in source control.
- Losing it does not expose any user data, but it invalidates every registration: users must then re-register from a signed-in device.
- If it is stolen, an attacker could impersonate the server to clients. They still learn nothing about `OPW`, the Secret Key or vault contents, which stay protected by Sections 3 and 5.

## 4.8 Changing the email address

The email address is part of the OPAQUE identities (Section 4.3) and of the inputs to `OPW` (Section 3.5), so moving an account to a new address is a new registration for the same account. The client, with the master password and Secret Key already in hand and a session less than 5 minutes old:

1. derives `OPW` for the new address with a new salt, and runs OPAQUE registration for it (Section 4.4) against `POST /v1/register/start` with the new address;
2. wraps the current key set again with the new `AUK` (method 1, Section 5.4), since `AUK` also depends on the email;
3. sends `POST /v1/email` with the new address, the registration upload, the salt, the KDF parameters and the wrapped key set (Section 12.7).

The server MUST refuse an address already used by another account (`conflict`), and MUST make the change atomically: the new email, login record and method-1 wrapped key set replace the old ones together. It MUST end every other session and pending login, as for a password change (Section 3.9). It MUST delete the recovery key (method 4): its token is bound to the old address (Section 11.2), and only the user holds the key needed to make a new one, so the client offers to create a new recovery key straight away. The Secret Key, the key set and the vaults do not change. The key transparency log is unchanged, as it names the account ID and not the email address.

## 4.9 Two-step login

An account can also ask for a second factor when a device signs in: a six-digit code from an authenticator app (TOTP, RFC 6238 with HMAC-SHA-1, 30-second steps, 160-bit secret), or a one-time backup code. It is an extra check at the server only. It adds nothing to encryption: without the master password and Secret Key, a session reaches only ciphertext (Section 4.10).

**Turning it on.** The client makes the secret with a CSPRNG and shows it as an `otpauth://` link and a QR code. The server stores it only after a code from it checks out (`POST /v1/two-step`, with a session less than 5 minutes old), then answers with 10 backup codes. A backup code is 10 characters from a 31-character alphabet without look-alikes (`0`, `O`, `1`, `I`, `L`), about 49 bits; the server keeps only the SHA-256 of each, of the code's letters and digits in upper case, and deletes each one when it is used. New codes replace any left (`POST /v1/two-step/backup`). The device that turned it on counts as having passed.

**Signing in.** When the account has two-step login on, `POST /v1/login/finish` creates the session as pending, unless this install's device ID (Section 10.3) passed two-step login in the last 30 days, and answers `two_step: true`. A pending session MAY only call `POST /v1/login/two-step`, `POST /v1/login/two-step/key` and `POST /v1/logout`; anything else is `not_allowed` with the error code `two_step_required`, and the server deletes it after 10 minutes. The client asks the user for the code and sends it to `POST /v1/login/two-step`.

The server accepts the code for the current step or the one before or after it, and never a step at or before the last one accepted for the account, so a code cannot be used twice. A code that is not six digits is checked as a backup code. A wrong code is `wrong_code`: after 5 for one sign-in the session is deleted, and after 10 for the account in 15 minutes every code is refused until the window ends, so codes cannot be guessed across many sign-ins. A right code clears the pending mark and records the device as passed. Only then does the server note the sign-in, send the new-device notice and cancel a pending account deletion (Section 12.13).

**Security keys.** An account with two-step login on can add up to 5 FIDO2 security keys, each able to answer in place of a code. They come on top of the authenticator app and the backup codes, which keep working: an iPhone or iPad can't use a key with BlackBoxus, since Apple allows that only in apps signed with a paid developer account. So a key adds a quicker and stronger way to sign in, but does not remove the weaker one.

Keys follow W3C Web Authentication with ES256 only, no attestation, no discoverable credential and user verification `discouraged`, as the key is a second factor. The relying party ID is `blackboxus.pages.dev` and the origin `https://blackboxus.pages.dev`, on every platform. They MUST NOT change if the website moves, or keys added before would stop working. The name given to the key is "BlackBoxus" with a random user ID, so nothing on it names the account.

- *Adding:* `POST /v1/two-step/keys/start` gives a challenge, and `POST /v1/two-step/keys`, with a session less than 5 minutes old, takes the client data and authenticator data. The server stores the credential ID, the public key, the use count and when it was added. It MUST NOT store the key's model (AAGUID).
- *Signing in:* the pending session asks for a challenge with `POST /v1/login/two-step/key` and sends the answer to `POST /v1/login/two-step`. A wrong answer counts as a wrong code.
- *Checks:* the server MUST check the client data's type, origin and challenge, the hash of the relying party ID, the user-present flag, the signature, and that the use count went up unless the key always reports 0. A challenge is 32 random bytes, bound to the account and, for a sign-in, to that session; it works once and for 5 minutes.
- *Removing:* `DELETE /v1/two-step/keys/{hash}`, with a session less than 5 minutes old.

**Turning it off.** `DELETE /v1/two-step`, with a session less than 5 minutes old, deletes the secret, the backup codes and the security keys. Recovery with the recovery key (Section 11.3) also turns it off, since the user may have lost the authenticator with the device.

## 4.10 Sign-in history and notices

The server keeps for each account the last 100 sign-ins and failed attempts of the last 90 days: when, the app's platform and version from its User-Agent (as for `GET /v1/sessions`), and the outcome (signed in, signed in on a new device, wrong password, wrong code). It keeps no IP address or location. The account reads it with `GET /v1/sign-ins/history`.

A sign-in with a device ID the account hasn't used before, when it has used others, is a new device: the server sends `{"t":"sign_in"}` to the account's live connections (Section 12.12), and its other devices show a notice from `GET /v1/sign-ins` with a way to end that session.

## 4.11 Security considerations

- **No password at the server.** The server sees only blinded values and an OPAQUE record. Neither allows offline guessing without the server's OPRF key, and even then `OPW` includes the 128-bit Secret Key.
- **Independence from encryption.** Logging in grants access to *ciphertext* only. Decryption needs `AUK`, which is derived separately (Section 3.5) and never involved in OPAQUE.
- **Rate limiting.** Login attempts SHOULD still be rate-limited per account and per network address to limit abuse and resource use.
- **Two-step login is not encryption.** The authenticator secret is stored at the server as it must be to check codes; someone who reads the server's database learns it, but still needs the master password and Secret Key to decrypt anything. It protects against a stolen password and Secret Key being used to sign in from a new device, and to change account settings.
- **Implementation.** BlackBoxus uses the `opaque-ke` crate, which implements RFC 9807 and is validated against its test vectors. An earlier version of the crate was audited by NCC Group in 2021; the version used here has not been separately audited.

## 4.12 Test vectors

OPAQUE itself is covered by the RFC 9807 test vectors. The BlackBoxus-specific parts (identity canonicalisation and session-token derivation) are covered by [`vectors/04-login.json`](vectors/04-login.json).
