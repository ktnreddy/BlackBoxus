# 12. Server API

## 12.1 Overview

This section defines the HTTP API between clients and the BlackBoxus server, and the checks the server performs on each request.

The server is untrusted (see `docs/architecture.md`). Its checks protect availability and keep honest clients from making mistakes; clients never rely on them for confidentiality or integrity, which come from the cryptography of Sections 3–11.

The request handling lives in `server-core` and does no I/O: each handler receives the records the hosting adapter loaded and returns what to store or send. The adapter, `server-worker` on Cloudflare Workers and D1 (12.11), is responsible only for storage, atomicity, deleting one-time records, and rate limiting.

## 12.2 Transport and encoding

- The API is served only over HTTPS. Responses carry `Strict-Transport-Security: max-age=63072000`, `Cache-Control: no-store` and `X-Content-Type-Options: nosniff`. The server sets no cookies and sends no CORS headers: there is no web vault, so no browser origin needs access.
- All paths start with `/v1`. Request and response bodies are JSON objects (`Content-Type: application/json`).
- Binary values are base64url without padding (RFC 4648, Section 5), including IDs in paths. Clients and the server MUST reject padded or non-canonical encodings.
- Integers are JSON numbers and never exceed 2^53 − 1. Times are Unix milliseconds.
- Request bodies are limited to 1 MiB. Unknown JSON fields MUST be rejected.

## 12.3 Errors

Errors are returned as `{"error": "<code>"}`:

| Code | HTTP status | Meaning |
|---|---|---|
| `malformed` | 400 | The request could not be parsed or breaks a limit. |
| `unauthenticated` | 401 | Missing, wrong or expired session, or a failed login. |
| `not_allowed` | 403 | Not allowed for this account or in the current state. |
| `too_early` | 403 | A waiting period (Section 11.5) has not passed. |
| `two_step_required` | 403 | The session is waiting for its two-step code (4.9). |
| `wrong_code` | 403 | The two-step code is wrong (4.9). |
| `conflict` | 409 | The write does not extend the current state; re-read and retry. |
| `rate_limited` | 429 | Too many requests; `Retry-After` says when to retry. |
| `not_found` | 404 | No such endpoint, or an ID that does not exist. |
| `not_implemented` | 501 | An endpoint of this section that the running version does not serve yet. |
| `server_error` | 500 | The server is misconfigured or its storage failed. |

Error responses never reveal whether an email address has an account.

## 12.4 Sessions

A session starts with a successful login (Section 4.5). The client sends the session token (Section 4.6) as:

```
Authorization: Bearer <base64url(session_token)>
```

The server stores only `SHA-256(session_token)` and compares it in constant time.

- A session expires after **14 days** without use, and **90 days** after login however it is used.
- The server deletes a session on logout, on a password change or recovery (all sessions), and when the user removes a device.
- A login between `KE1` and `KE3` is kept server-side for at most **60 seconds** and used at most once.

## 12.5 Rate limits

The server MUST apply at least these limits, per window of 15 minutes:

| Requests | Limit |
|---|---|
| `prelogin` and `login/start` | 10 each per email address (each sign-in counts once against each), 100 together per client IP address |
| `login/finish` failures | 5 per email address; then the address is locked for 15 minutes |
| `login/two-step` failures | 5 per sign-in, which then ends; 10 per account in 15 minutes, after which codes are refused until the window ends. Each try MUST be counted before it is checked, and given back to the account if it was right, so that many sent at once cannot all be tried |
| `recovery/start` and `recovery/finish` | 5 together per email address per hour, and the per-IP limit of `login/start`. A successful `recovery/finish` lifts any lock from failed logins. |
| `enrolment` downloads | 240 per client IP address in 15 minutes (a new device asks every few seconds while its code is shown) |
| `links/{id}/open` | 60 per client IP address |
| `feedback` | 5 per client IP address per hour, and 500 a day from everyone together |
| Everything else | 600 per session |

A client IP address is an IPv4 address, or the /64 network of an IPv6 address, since one connection is given a whole /64.

Anyone who knows an email address can use up its limits. So an app that is refused with `rate_limited` while unlocking opens the copy kept on the device instead, as without a connection, and signs in again later.

Limits per email address apply equally to addresses without an account, so they do not reveal which addresses exist.

## 12.6 Endpoints without a session

| Method and path | Request → response | Server checks |
|---|---|---|
| `POST /v1/prelogin` | `{email}` → `{salt, kdf: {m, t, p}}` | Canonical email (4.3). Unknown addresses get a stable fake salt and the default parameters (3.8). |
| `POST /v1/register/check` | `{email}` → `{available}` | Whether an account can be made with the address (12.15). 10 per IP address per hour, 2,000 from everyone per day. |
| `POST /v1/register/start` | `{email, request}` → `{response}` | OPAQUE registration request parses exactly (4.4). |
| `POST /v1/register/finish` | `{email, salt, kdf, upload, signed_bundle, wrapped_key_set}` → `{account_id}` | KDF parameters within limits (3.4); upload parses exactly; bundle self-signature verifies (5.5) and is for key set version 1; wrapped key set is 175 bytes for version 1 and method 1 (5.4). Email address and account ID must be unused. Appends a key transparency leaf (9.2) atomically with the account. |
| `POST /v1/login/start` | `{email, ke1}` → `{login_id, ke2}` | `KE1` parses exactly. Unknown addresses get a fake `KE2` (4.5). |
| `POST /v1/login/finish` | `{login_id, ke3, device?}` → `{deletion_cancelled?, two_step?}` | Login exists, is unexpired and is deleted before checking. `KE3` verifies. Creates the session. If the account was waiting to be deleted, cancels that and answers `deletion_cancelled: true` (12.13). `device` is the install's random ID (10.3), base64url of 16 bytes; the server keeps its SHA-256 per account (at most 50, the oldest forgotten first). An ID the account hasn't used, when it has used others, marks the session as a new device and sends `{"t":"sign_in"}` to the account (12.12). Sign-ins without one (apps before 1.0) are not marked. With two-step login on (4.9), and unless this device passed it in the last 30 days, answers `two_step: true` and the session waits for its code; the notice and a deletion's cancelling wait for it too. Each sign-in and failed attempt is noted in the history (4.10). |
| `GET /v1/enrolment/{session_id}` | → `{sealed}` | Transfer exists and is under 300 seconds old; deleted before answering (10.3). |
| `POST /v1/recovery/finish` | `{email, auth_token, upload, salt, kdf, wrapped_key_set}` → `{}` | `SHA-256(auth_token)` matches the stored verifier (11.3); then as for `register/finish`, but replaces the login and the method-1 key set for the same key set version, and ends all sessions. The client first calls `recovery/start`. |
| `POST /v1/recovery/start` | `{email, auth_token}` → `{account_id, wrapped_key_set}` | Same token check; returns the method-4 wrapped key set. Unknown addresses fail like a wrong token. |
| `POST /v1/feedback` | `{kind, message}` → `{}` | Feedback from the apps' Settings. `kind` is `problem`, `idea` or `other`; `message` is 1 to 4,000 characters after trimming, with no control characters other than line breaks and tabs. Sent without a session; the server stores only the kind, the message, the time and the app's platform and version from its User-Agent (as for `GET /v1/sessions`, 12.7), never an account, session or IP address. Limited to 5 an hour per IP address and 500 a day in all; kept for 180 days. |
| `GET /v1/version` | → `{latest}` | The newest published version of the apps, such as `"0.3.0"`, or `null` if not known. The server asks GitHub's releases at most once an hour (every 10 minutes after a failure) and keeps the answer, so apps never contact GitHub themselves. Apps ask at most once a day and only say an update is available; they never download or install it. |

`register/start` is answered for any address, so it does not reveal whether one is taken; `register/finish` fails with `conflict`, and `register/check` (12.15) says so up front.

## 12.7 Endpoints with a session

| Method and path | Request → response | Server checks |
|---|---|---|
| `POST /v1/logout` | → `{}` | Deletes this session. |
| `POST /v1/login/two-step` | `{code}` or `{key: {id, client_data, auth_data, signature}}` → `{deletion_cancelled?, backup_codes_left?}` | With logout and `login/two-step/key`, the only call a session waiting for its code may make, within 10 minutes of signing in. Six digits are checked as an authenticator code, anything else as a backup code, which is then used up (`backup_codes_left` says how many remain). `wrong_code` for a wrong one; see 4.9 and 12.5 for the limits. Already passed: `{}`. |
| `POST /v1/email` | `{email, upload, salt, kdf, wrapped_key_set}` → `{}` | Session less than 5 minutes old. Moves the account to a new email address (4.8): as for `POST /v1/password`, for the registration started with the new address, and the address must be unused (`conflict`). Deletes the recovery key and ends all other sessions and pending logins. |
| `GET /v1/two-step` | → `{enabled, backup_codes_left, keys?}` | Whether two-step login is on (4.9). |
| `POST /v1/two-step` | `{secret, code}` → `{backup_codes}` | Session less than 5 minutes old. `secret` is base64url of 20 bytes and `code` a current code from it (`wrong_code` otherwise). Turns two-step login on, replacing any earlier secret, and answers with 10 new backup codes. |
| `DELETE /v1/two-step` | → `{}` | Session less than 5 minutes old. Turns it off and deletes the backup codes. |
| `POST /v1/two-step/backup` | → `{backup_codes}` | Session less than 5 minutes old, and two-step login on (`not_allowed` otherwise). 10 new backup codes, replacing any left. |
| `POST /v1/login/two-step/key` | → `{challenge, keys}` | The third call a session waiting for its second step may make. A challenge for a security key and the account's credential IDs; `challenge` is empty when it has none (4.9). |
| `POST /v1/two-step/keys/start` | → `{challenge, keys}` | A challenge for adding a security key. Two-step login must be on and fewer than 5 keys added (`not_allowed` otherwise). |
| `POST /v1/two-step/keys` | `{client_data, auth_data}` → `{}` | Session less than 5 minutes old. Adds the key that answered (`wrong_code` if the answer doesn't check out). |
| `DELETE /v1/two-step/keys/{hash}` | → `{}` | Session less than 5 minutes old. Removes a key, by the base64url SHA-256 of its credential ID. |
| `GET /v1/sign-ins/history` | → `{sign_ins: [{at_ms, device, outcome}, ...]}` | The account's last 100 sign-ins and failed attempts of the last 90 days, newest first (4.10). `outcome` is `signed_in`, `new_device`, `wrong_password` or `wrong_code`. |
| `GET /v1/keyset` | → `{account_id, key_set_version, wrapped: [{method, credential_id?, data}]}` | Only this account's wrapped copies, including the recovery copy (method 4) if there is one, so clients can show whether a recovery key is set. Device-key copies are never stored (10.4). |
| `PUT /v1/keyset/wrapped` | `{method, credential_id?, data}` → `{}` | Method is 2 (passkey, with a credential ID of at most 1023 bytes); header matches the current key set version and the method. Methods 4 and 5 are stored by `PUT /v1/recovery` and `PUT /v1/emergency`. |
| `DELETE /v1/keyset/wrapped` | `{method, credential_id?}` → `{}` | Deletes that copy. Method 1 cannot be deleted. |
| `POST /v1/password` | `{upload, salt, kdf, wrapped_key_set}` → `{}` | Session less than 5 minutes old. As for `register/finish`; the wrapped key set uses method 1 and the current key set version. Ends all other sessions and pending logins (3.9). |
| `GET /v1/accounts/{account_id}/keys?seen={tree_size}` | → `{signed_bundle, leaf, leaf_index, inclusion_proof, signed_tree_head, consistency_proof, deleted?}` | `seen` is not larger than the log. Proofs are against the latest signed tree head, which the server signs on the first lookup after the log grows (9.4). `deleted: true` if the account is waiting to be deleted or was (12.13); clients then refuse to share with it. |
| `GET /v1/accounts/self/leaves?seen={tree_size}` | → `{leaves: [{leaf, leaf_index, inclusion_proof}], signed_tree_head, consistency_proof}` | All leaves for this account, in log order, with proofs against the latest signed tree head, for self-monitoring (9.5). `seen` as for key lookups. |
| `PUT /v1/enrolment/{session_id}` | `{sealed}` → `{}` | 96 to 8192 bytes; no transfer already stored under this ID (10.3). |
| `GET /v1/vaults` | → `{vaults: [{vault_id, head_seq}]}` | Vaults this account may read (12.8). |
| `POST /v1/vaults/{vault_id}/log` | `{entry, envelope?}` → `{seq}` | Entry is at most 4096 bytes, parses, is for this vault, is authored by this account, extends the current head, is signed with this account's key and follows the log's rules (8.6). The first entry must create the vault. Adding a member lets them read the vault; removing one stops them reading it and drops their wrapped keys and pending shares for it. A `PutItem` entry carries its envelope, which must be within the size limits (6.4), name this vault, item and revision, and match the entry's envelope hash; other entries carry none. Entry and item change are stored atomically. |
| `GET /v1/vaults/{vault_id}/log?from={seq}` | → `{entries: [...], more}` | Account may read this vault. At most 200 entries per response. |
| `GET /v1/vaults/{vault_id}/items?after={seq}` | → `{items: [{item_id, revision, envelope?, seq}], more}` | Account may read this vault. The current envelope of each item changed by an entry after `seq` (all items without `after`), ordered by `seq`; deleted items have no envelope. At most 200 per response. |
| `PUT /v1/vaults/{vault_id}/keys` | `{wrapped}` → `{}` | Account is a member of this vault; the key is 94 bytes and wrapped for this vault (7.3). Stored per account and key version. |
| `GET /v1/vaults/{vault_id}/keys` | → `{keys: [...]}` | This account's wrapped copies of the vault key. |
| `POST /v1/shares` | `{share}` → `{}` | Share is 4627 bytes, its sender is this account and an owner of the vault, and the recipient is another member (7.4) that is not waiting to be deleted (12.13). Members are added to the log before their share is sent. |
| `POST /v1/account/delete` | → `{delete_after_ms}` | Session less than 5 minutes old. This account has no vault that another account also has access to, or the answer is `conflict`. Deletes every session and enrolment of the account, this one too, and deletes the account 7 days later unless it signs in first (12.13). |
| `GET /v1/shares` | → `{shares: [...]}` | Shares addressed to this account. |
| `PUT /v1/recovery` | `{verifier, wrapped_key_set}` → `{}` | Session less than 5 minutes old. Verifier is 32 bytes; the wrapped key set uses method 4 and the current key set version. Replaces any earlier recovery key (11.2). |
| `DELETE /v1/recovery` | → `{}` | Session less than 5 minutes old. Deletes the recovery key. |
| `PUT /v1/emergency` | `{grant, wrapped_key_set}` → `{}` | Session less than 5 minutes old. Grant is 4609 bytes, its owner is this account, it is for the current key set version and names another account; the copy is method 5 for the current version (11.4). Replaces any earlier grant (one contact per account) and ends any emergency session it gave. |
| `DELETE /v1/emergency` | → `{}` | Deletes this account's grant and ends any emergency session it gave. |
| `GET /v1/emergency` | → `{granted, received: [...]}`, each `{owner_id, contact_id, wait_days, state, requested_ms, release_at_ms}` | The grant this account made, and grants naming it as the contact. Clients read it on every sync (11.6). |
| `POST /v1/emergency/{owner_id}/request` | → `{release_at_ms}` | This account is the grant's contact and it is idle. |
| `POST /v1/emergency/{contact_id}/deny` | → `{}` | This account is the grant's owner, `contact_id` is its contact, and a request is pending. |
| `GET /v1/emergency/{owner_id}` | → `{grant, wrapped_key_set, session_token}` | This account is the contact, and the waiting period has passed (`too_early` before). Marks the grant released and issues a read-only session for the owner's account, valid for at most a day (11.5). That session reads vaults and keys only: not the owner's `sessions`, `sign-ins`, `two-step` or `links` (`not_allowed`). Asking and releasing MUST apply only to the grant that was checked, in the same statement, so a denial or a new grant sent at the same moment wins. |
| `POST /v1/links` | `{id, sealed, expires_ms, max_views}` → `{}` | Stores a share link (section 6.10). `sealed` is at most 32 KiB plus 28 bytes; `expires_ms` within 30 days; `max_views` 1 to 100; at most 100 live links per account. `conflict` for an ID already used or too many links. |
| `GET /v1/links` | → `{links: [{id, created_ms, expires_ms, views, max_views}, ...]}` | The account's live links, newest first, without their contents. |
| `DELETE /v1/links/{id}` | → `{}` | Stops one of the account's links. `not_found` if it isn't one. |
| `POST /v1/links/{id}/open` | → `{sealed, expires_ms, views_left}` | No session. Counts a view, deleting the link after its last one. Expired, used-up and unknown links all answer `not_found`. Limited to 60 per IP address per 15 minutes. The answer allows the website (`https://blackboxus.pages.dev`) to read it from a browser. |
| `POST /v1/vaults/{id}/files` | `{file_id, size}` → `{}` | Room for an attached file (section 6.11) of `size` sealed bytes, at most 5 MiB plus 40. Owners and editors only. `conflict` if the ID is used, or the uploader's files would pass 50 MiB. |
| `PUT /v1/vaults/{id}/files/{file_id}/{n}` | `{data}` → `{}` | Piece `n`, base64url: exactly 256 KiB, or what's left for the last. Only the file's uploader, while an owner or editor. Sending a piece again changes nothing. |
| `GET /v1/vaults/{id}/files/{file_id}/{n}` | → `{data}` | Piece `n`, for any member, once every piece is stored; `not_found` before. May be batched. |
| `DELETE /v1/vaults/{id}/files/{file_id}` | → `{}` | Deletes the file. Owners and editors only. |
| `DELETE /v1/vaults/{id}` | → `{}` | Session less than 5 minutes old. Deletes the vault for good (12.14). Its owner only, once no other account has access to it, or the answer is `conflict`. |
| `GET /v1/sessions` | → `{sessions: [{id, device, created_ms, last_used_ms, current, read_only}, ...]}` | The account's sessions, most recently used first, at most 200. `id` is base64url of the hash the server keeps of the session token. `device` is set at sign-in from a BlackBoxus app's User-Agent (`BlackBoxus/{version} ({platform})`), keeping only the platform and version, such as `Android · BlackBoxus 0.3.0`; anything else is stored as empty. |
| `GET /v1/sign-ins` | → `{sign_ins: [{id, device, created_ms}, ...]}` | The account's sessions marked as a new device, created in the last 30 days, still signed in and not this one; newest first, at most 20. `id` and `device` as for `GET /v1/sessions`. May be batched. |
| `DELETE /v1/sessions/{id}` | → `{}` | Ends one of the account's sessions and closes its live connection. `not_found` if no session of this account has that id. |
| `DELETE /v1/sessions` | → `{ended}` | Ends every session of the account except this one, including a trusted contact's read-only session. |
| `POST /v1/lock` | → `{}` | Locks the account's other devices (12.12). Not with a trusted contact's read-only session (`not_allowed`). |
| `POST /v1/batch` | `{requests: [path, ...]}` → `{responses: [{status, body, retry_after?}, ...]}` | 1 to 64 paths, each starting with `/v1/`, of these reads only: `GET` of `sessions`, `sign-ins`, `vaults/{id}/files/{file_id}/{n}`, `keyset`, `accounts/{id}/keys`, `accounts/self/leaves`, `vaults`, `vaults/{id}/log`, `vaults/{id}/items`, `vaults/{id}/keys`, `shares` and `emergency`. Each runs exactly as if sent on its own with this session, including its checks and rate limit, and its answer is its status and JSON body as text, in the order asked. Once the bodies reach 2 MiB the rest are not run and get status `0`; the client sends those on their own. Read-only emergency sessions may batch. |

A sync sends its first reads together in one `POST /v1/batch`: new shares, the vault list, the trusted contact's status, and each known vault's log, keys and items. Further pages, key lookups and vaults it didn't know of follow as needed. Clients fall back to sending reads one by one when the server answers the batch with `not_found` or `not_implemented`, as one from before batches does.

## 12.8 Vault access

Vault roles are defined by the signed revision log (Section 8), which clients verify. The server applies the same rules to every append (8.6), and lets only the vault's current members read it, plus a trusted contact whose emergency grant for a member has been released (11.5). Only members may append, and only as their role allows.

Vaults stored before the server kept this state have it rebuilt from their log on their next append, when read access is also brought in line with the members.

## 12.9 Security considerations

- **Account enumeration.** `prelogin`, `login/start` and `recovery/start` answer unknown addresses exactly like real ones, and rate limits are per address whether or not it exists. `register/finish` necessarily reveals a taken address, and `register/check` says it up front, under tight limits (12.15).
- **Email ownership.** Version 1 does not verify email addresses, so anyone can register an address first. This blocks the owner from using that address, but gives no access to anything. A later version can add verification once the service has a way to send email.
- **Stolen session token.** A session token lets its holder download encrypted data and append to logs, but not decrypt anything or forge signed entries. Short idle expiry limits the window.
- **Denial of service.** A malicious server can always refuse service; clients SHOULD keep a local copy of the encrypted vault so users can still read it while the server is unavailable.
- **Timing.** The server performs the same OPAQUE work for unknown addresses as for real ones, and compares tokens in constant time.

## 12.10 Tests

`server-core` tests the handlers directly, and `crates/server-core/tests/api_flow.rs` runs a complete account lifecycle against an in-memory adapter: account creation, real and fake prelogin, login with right and wrong credentials, key lookups verified through key transparency, adding a device by QR code, session expiry and logout. `crates/server-worker` tests routing, encodings, errors and rate limit keys natively, and the same lifecycle has been run against the Worker locally with a D1 database.

## 12.11 Deployment

The server runs on Cloudflare Workers (Free plan) with one D1 database, and is served at `https://api.blackboxus.workers.dev`. Every check in this section is made by `server-core`; `crates/server-worker` only connects it to HTTP and storage.

- **Secrets.** The OPAQUE server setup, the fake-salt key (3.8) and the key transparency log key (9.3) are generated once, by the deploy workflow, and sent straight to Cloudflare's secret store. They never appear in the repository or in logs. The workflow refuses to replace them, because new secrets would invalidate every login and every client's trust in the log.
- **Atomicity.** Creating an account and appending its key transparency leaf happen in one D1 transaction. Leaf indexes are primary keys, so two concurrent appends cannot both succeed; the loser receives `conflict`.
- **Rate limits.** The limits of 12.5 are fixed 15-minute windows counted in D1, which makes them exact across Cloudflare locations. Counters store only a hash of the email address, IP address or session they limit.
- **CPU budget.** Each request must use under 10 ms of CPU. Measured in WebAssembly with SIMD enabled, the most expensive operations take about 1.5 ms (signing a tree head) and 1.8 ms (a full OPAQUE login, client and server together).
- **Key log size.** The log's subtree hashes are kept in one D1 row of about 85 bytes per account, which D1's 2 MB row limit caps at roughly 23,000 accounts. Before then, the tree must move to one row per level.
- **Clean-up.** A daily scheduled job deletes expired logins, enrolment transfers, sessions and rate limit windows.
- **Notifications.** One SQLite-backed Durable Object per account (named by the account ID) holds its devices' WebSocket connections, using the hibernation API so idle connections cost nothing (12.12).

This version serves the endpoints for accounts, account deletion, login, sessions, key lookups and self-monitoring, device enrolment, vaults and sharing, recovery keys, password changes and trusted contacts. The extra unlock methods endpoints answer `not_implemented` until the clients that use them exist.

## 12.12 Notifications

`GET /v1/notifications` with a session, as a WebSocket upgrade, opens a connection on which the server sends short JSON hints when something the account can read changes:

| Hint | Sent to | When |
|---|---|---|
| `{"t":"vault","id":<vault_id>}` | Every account with access to the vault | After a log entry is appended to it |
| `{"t":"shares"}` | The recipient | After a vault key is shared with them |
| `{"t":"emergency"}` | The other side of the grant | After a trusted contact asks for access, or the owner denies it |
| `{"t":"sign_in"}` | The account | After it signs in on a device it hadn't used before (12.7); clients ask `GET /v1/sign-ins` and show a notice |

| `{"t":"locked","ago_ms":<n>}` | The account's other devices, not emergency sessions | After `POST /v1/lock`, at once, and as a connection opens if one was ever asked for by another session |

`locked` asks a device to erase its keys. `ago_ms` is how long ago it was asked, by the server's clock, so a device that was asleep or offline still hears of it. A device compares it with when its vaults were opened: opened before, it locks; opened since, it stays open. The server keeps the time and the asking session's tag, and is never told which devices are open, so apps can't show that.

Hints carry no secrets and nothing the account could not already read, and they are not authenticated: a client only syncs sooner when one arrives (or locks, for `locked`), then checks everything as usual (Sections 8 and 9). A lost hint delays a sync; a forged one costs a sync, or an unlock. Clients MUST NOT treat a hint, or the absence of one, as evidence of anything. Clients ignore any hint they do not recognise, and messages over 4 KiB.

The connection is tagged with a hash of its session token. The server closes it (code 4001) when that session signs out, when the account's password changes (every connection but the one making the change), when a trusted contact's grant is replaced or removed (emergency sessions' connections), and in any case an hour after it opened, so a connection never outlives its session by more than an hour. Clients reconnect, with backoff, and send a WebSocket ping at least every few minutes to keep idle connections open. Emergency sessions may connect; they only receive what their read access allows.

## 12.13 Deleting an account

An account is deleted 7 days after it asks, so that a mistake, or someone else asking with a stolen device that was unlocked, can be undone:

1. The client syncs, then checks the vaults it is in. If it is the only owner of a vault someone else is also in, it stops: the user makes another member an owner, or removes the others, first. A shared vault is never deleted with the account, and never left without an owner.
2. It signs in again for a fresh session (12.4), leaves every other shared vault with a log entry it signs (Section 8), and sends `POST /v1/account/delete`. The server refuses if any vault is still shared.
3. The server ends every session and enrolment of the account, and its devices forget it. Until the date, the account is otherwise kept as it was, with its backup codes and security keys: signing in to keep it may need one.
4. While it waits, its key lookups answer `deleted: true`, so no one can share a vault with it; its trusted contact cannot ask for or get access to it (11.4); and it cannot be registered again.
5. Signing in with its password before the date cancels the deletion, and the client says so. Recovering it with its recovery key (11.3) and then signing in does too.
6. On the date, the server's daily job deletes its vaults, items, files, logs, shares, recovery and emergency records, links, sessions and pending logins. The email address, salt, KDF parameters, OPAQUE record and wrapped key set are erased, so nothing can sign in to it or unlock it, and the address can be registered again as a new account.

What stays is public and tied only to the account's random ID: its key transparency leaves, as the log is append-only (Section 9), and its signed public key bundle, which members of vaults it was once in still need to verify the entries it signed there. Its lookups keep answering, with `deleted: true`.

A vault someone else shares with it between the check in step 2 and the request is kept; only the account's own access to it goes.

## 12.14 Deleting a vault

An owner can delete a vault they are the only member of:

1. The client syncs and checks that the account owns the vault, that no one else is in it, and that the account owns another vault, which logins saved from other apps go to. Others must be removed first (Section 7), so nobody loses what was shared with them without being told.
2. The user enters the master password, and the client signs in again for a fresh session (12.4).
3. It sends `DELETE /v1/vaults/{id}` with that session, then ends it. The server checks the role from the vault's rules and that `vault_access` lists no other account, and deletes the vault's items, files, log, rules, keys, shares and access in one batch.
4. The client deletes its own copy of the vault and any changes still waiting to be sent to it.

Nothing is kept for undoing: the person is told so before confirming. Share links made from its items are separate copies and expire as usual (Section 6.10).

## 12.15 Checking an address before signing up

At the first step of signing up, before a password is chosen, the client sends the address to `POST /v1/register/check`, and the server answers whether an account can be made with it. A taken address is then known at once, with a way to sign in instead.

This tells whoever asks whether an address has an account, which helps someone who wants to aim fake BlackBoxus emails at its users. It is limited so that it can't be used to go through a list of addresses: 10 checks per IP address per hour and 2,000 from everyone together per day. When a limit is reached, or the client is offline, sign-up carries on without the answer, and `register/finish` still refuses a taken address. Once addresses are verified by email, sign-up will instead always say "check your email", and this request will be removed.

