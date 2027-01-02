# 6. Vault Items

## 6.1 Overview

A vault holds **items**: logins, secure notes, cards, identities and similar records. Each saved version of an item is stored on the server as one **item envelope**:

- The item's entire content, including its title, URLs and field labels, is encrypted as **one** ciphertext. Nothing about the item is visible to the server except its vault, its identifier, its revision number and a padded size.
- Each revision is encrypted under a fresh random **item key**, which is in turn wrapped under the **vault key** (Section 7).
- The vault ID, item ID and revision number are bound into both encryptions, so a malicious server cannot move ciphertext between items or vaults, or relabel an old revision as a new one.

Encrypting the whole item as one unit, rather than each field separately, rules out "field swap" attacks, in which a server moves an encrypted password into a field the client later leaks, such as the URL used to fetch a website icon. It also hides how many fields an item has.

Who may write an item, and which revision is current, is enforced by the signed revision log (Section 8), not by the envelope.

## 6.2 Identifiers

| Value | Encoding | Chosen by |
| --- | --- | --- |
| Vault ID | 16 bytes | The client that creates the vault, `random(16)` |
| Item ID | 16 bytes | The client that creates the item, `random(16)`; 16 zero bytes is reserved for the vault's details (6.3) |
| Revision | `u64`, starting at 1 | Incremented by one for each saved version |

## 6.3 Item content

### Item types

| Code | Type |
| --- | --- |
| 1 | Login |
| 2 | Secure note |
| 3 | Payment card |
| 4 | Identity |
| 5 | API credential |
| 6 | Vault details |

A vault's **details** item holds its name, as the title, and an optional description, as notes. It always has the reserved item ID of 16 zero bytes; clients MUST ignore a details item under any other ID, MUST NOT list it with the vault's items, and SHOULD show a default name for a vault without one. Like every item it is encrypted, so the server never learns vault names, and members who may edit items may rename the vault. Type 6 was added before any client was released; later types and kinds need a new schema version, as below.

### Field kinds

| Code | Kind | Concealed by default |
| --- | --- | --- |
| 1 | Title | No |
| 2 | Username | No |
| 3 | Password | Yes |
| 4 | Website URL | No |
| 5 | Notes | No |
| 6 | TOTP secret | Yes |
| 7 | Cardholder name | No |
| 8 | Card number | Yes |
| 9 | Card expiry | No |
| 10 | Card security code | Yes |
| 11 | Custom text | No |
| 12 | Custom concealed text | Yes |

Schema version 2 adds these kinds. They hold details the app keeps for itself rather than fields the person types into a form: a client MUST keep them when the item is edited, and MUST NOT show them as ordinary fields.

| Code | Kind | Concealed | Value |
| --- | --- | --- | --- |
| 13 | Password history | Yes | A password the login used before; the label is when it was replaced, Unix milliseconds in decimal. Clients keep the newest 10. |
| 14 | Favourite | No | `1` |
| 15 | Tag | No | A tag, used like a folder, at most 64 bytes; one field per tag, no two equal ignoring case |
| 16 | Trashed | No | When the item was moved to the trash, Unix milliseconds in decimal. Clients delete it for good 30 days later. |
| 17 | Archived | No | When it was archived, Unix milliseconds in decimal |
| 18 | Expires | No | When the password should be changed, `YYYY-MM-DD` |
| 19 | Attachment | No | A JSON description of an attached file, `{"id","name","size","key"}` (section 6.11); the file is stored separately |
| 20 | Passkey relying party | No | Such as `github.com` |
| 21 | Passkey credential ID | No | base64url |
| 22 | Passkey user handle | No | base64url |
| 23 | Passkey user name | No | |
| 24 | Passkey display name | No | |
| 25 | Passkey private key | Yes | PKCS#8, base64url |
| 26 | Passkey algorithm | No | The COSE algorithm in decimal: `-7` (ES256) or `-8` (EdDSA) |

Schema version 3 adds one more of these kinds:

| Code | Kind | Concealed | Value |
| --- | --- | --- | --- |
| 27 | Field history | Yes | What a field of kinds 1 to 12 held before it was changed or removed. The label is when, Unix milliseconds in decimal, a space, and the field's kind in decimal; the value is the field's own label (without line breaks), a line feed, and what it held. |

A login's password goes to password history (13) when it is replaced by another. Clients keep the newest 30 earlier values of other fields, taking at most 8 192 bytes together, and drop the oldest first when the item would otherwise be too large to save. A client MUST skip a history field it can't read rather than fail, and MUST let the user clear an item's history, since it can hold secrets they want gone.

Trashed and archived items MUST NOT be offered for autofill, counted in password health, or listed with the vault's other items; they are listed in the trash and archive.

"Concealed" is a display hint: clients hide these values until the user chooses to reveal or copy them.

### Encoding

```
content = u8(schema)                  schema version: 1, 2 or 3
        ‖ u8(item_type)
        ‖ u64be(created_ms) ‖ u64be(modified_ms)   Unix time in milliseconds
        ‖ u16be(field_count)
        ‖ field × field_count

field   = u8(kind) ‖ u16be(len(label)) ‖ label ‖ u32be(len(value)) ‖ value
```

- `label` and `value` are UTF-8. A label is optional for every kind (for example "Work email" on a username) and is usually empty.
- Limits: at most 256 fields, labels at most 256 bytes, values at most 16 384 bytes.
- The order of fields is preserved and meaningful (it is the display order).

A client MUST write the lowest schema version that has every kind the item uses, so items that use only schema 1's kinds stay readable by older clients. A parser MUST reject: schema version 0; a field kind newer than the item's schema version; an unknown item type or field kind; invalid UTF-8; lengths over the limits; and any bytes left over after the last field.

Rejecting unknown types and kinds, instead of skipping them, prevents a silent loss of data: a client that dropped a field it did not understand would delete it the next time it saved the item. New types and kinds arrive with a new schema version.

An item whose schema version is higher than the client supports was written by a newer client. It is authentic (it decrypted), so it is not an error in the vault: the client MUST keep it unchanged, MUST still show the vault's other items, and SHOULD tell the user that some items need a newer version of the app. Because the client cannot re-encrypt it, the client MUST refuse a vault key change (7.6) while the vault holds such an item, instead of leaving it under the old key.

### Padding

Before encryption, the content is padded to hide its exact length:

```
padded = content ‖ 0x80 ‖ 0x00 …
```

The total length is the smallest bucket that fits `len(content) + 1`, from: 256, 512, 1024, 2048, 4096, 8192, 16 384 and 32 768 bytes. Content that does not fit in 32 768 bytes MUST be rejected.

When removing padding, a client MUST find the last non-zero byte, require it to be `0x80`, and reject the item otherwise. It MUST also reject a padded length that is not one of the buckets.

## 6.4 Envelope

```
item_key     = random(32)

key_aad      = "BlackBoxus v1 item-key" ‖ u16be(1) ‖ vault_id ‖ item_id ‖ u64be(revision)
wrapped_key  = nonce₁ ‖ XChaCha20-Poly1305(vault_key, nonce₁, item_key, key_aad)      (72 bytes)

content_aad  = "BlackBoxus v1 item" ‖ u16be(1) ‖ vault_id ‖ item_id ‖ u64be(revision)
sealed       = nonce₂ ‖ XChaCha20-Poly1305(item_key, nonce₂, padded, content_aad)

envelope     = u16be(1) ‖ vault_id ‖ item_id ‖ u64be(revision) ‖ wrapped_key ‖ sealed
```

`nonce₁` and `nonce₂` are each `random(24)`. A new `item_key` is generated for every revision.

The envelope is between 410 and 32 922 bytes.

## 6.5 Opening an envelope

A client opening an envelope:

1. MUST check the length is valid for one of the padding buckets, and the protocol version is 1.
2. MUST check that the vault ID equals the vault it is reading, and, when it requested a specific item, that the item ID matches.
3. Unwraps the item key, decrypts the content, removes padding and parses it, rejecting the envelope if any step fails.
4. MUST check the revision against the vault's signed revision log (Section 8) before showing or using the item.

Because the header values are bound into both associated-data strings, editing any of them causes decryption to fail.

## 6.6 Security considerations

- **Metadata.** The server learns how many items a vault has, when they change, and each item's size bucket. It does not learn types, titles, URLs or field counts.
- **Vault-key holders can forge items.** Anyone with the vault key can create a valid envelope. Read-only sharing is therefore enforced by the writer's signature in the revision log (Section 8).
- **Memory.** Decrypted content is held in buffers that are erased when dropped. Clients SHOULD keep decrypted items only while they are displayed or being used for autofill.

## 6.7 Test vectors

[`vectors/06-items.json`](vectors/06-items.json) gives encoded content, padded content and a complete envelope made with fixed keys and nonces. They are checked independently with libsodium by [`tools/vectors/verify_items.py`](../../tools/vectors/verify_items.py).

## 6.8 Local copy

Clients keep an encrypted copy of each vault on the device, so it can be read offline and while the server is unavailable. The copy holds what the server sent: signed log entries, the authors' signed key bundles, item envelopes and this account's copies of the vault keys, still wrapped under its key set (Section 7). It never holds decrypted items or vault keys.

```
key    = HKDF-SHA-256(salt = account_id, IKM = account_key,
                      info = "BlackBoxus v1 local-storage", L = 32)
aad    = "BlackBoxus v1 local-storage" ‖ account_id ‖ "vault " ‖ vault_id
sealed = nonce ‖ XChaCha20-Poly1305(key, nonce, copy, aad)
```

`account_key` is the key set's account key (Section 5.1), so the copy can only be read while the account is unlocked. Binding the vault ID stops one vault's copy being swapped for another's. When a copy is loaded, its log is verified again (Section 8.4) before anything in it is used.

To unlock without the server, a client MAY also keep the account's salt and KDF parameters from `prelogin` and its key set wrapped for the master password (method 1, Section 5.4), exactly as received. Unlocking offline derives the Account Unlock Key as in Section 3.4, checking the KDF parameters against the same bounds as at login, and unwraps the key set. Someone holding this record and the device's Secret Key can test master password guesses offline at the cost of Argon2id per guess; this is the same exposure as any password manager that unlocks offline, and is why the Secret Key lives in the platform's secure storage. While unlocked offline, the client has no session: it MUST treat vaults as read-only and MUST sign in again with the master password before syncing.

### Changes waiting to be sent

A client MAY keep a change on the device before sending it: while it can't reach the server, and, to show changes at once, while it can. The waiting change is the edited item (or a deletion) with the item revision it was based on, sealed like the copies above. It is not a log entry, because a log entry is chained to the vault's latest entry, which may move on meanwhile. When the change is sent, it becomes a normal entry only if nobody changed the item since that revision; otherwise the client MUST NOT overwrite the other change, and asks the user which to keep. An item added and deleted again before being sent is never sent. Version 1 clients keep at most 500 waiting changes, and send a change straight away when that many are waiting.

## 6.9 Export

A user can export the vaults they can read to one encrypted file, to keep as a backup or to import into another account. The file is opened with an *export password* the user chooses when exporting, not with their master password or Secret Key, so it can be opened anywhere, including after losing the account.

The file is named with the extension `.blackboxus`. Clients recognise it by its first bytes, not its name, so files saved by 0.2 with the extension `.bbx` open the same way.

```
file    = "BBXEXP" ‖ 0x00 ‖ 0x01
        ‖ u32be(memory_kib) ‖ u32be(iterations) ‖ u32be(parallelism)
        ‖ salt (16 random bytes)
        ‖ XChaCha20-Poly1305(key, content, aad = every byte before the nonce)
key     = Argon2id(export password, salt, the parameters above), 32 bytes
content = u16be(vault_count)
        ‖ (u16be(len) ‖ vault name ‖ u32be(item_count) ‖ (u32be(len) ‖ item content)*)*
```

- The export password is normalised like a master password (3.2) and MUST meet the same minimum length and strength rules when exporting. Clients MUST use the default Argon2id parameters (3.4) and MUST reject parameters outside the accepted range (3.4) before deriving anything when opening.
- Item content is the encoding of 6.3, without padding. A vault's details item is not exported; its name is.
- Limits: 1 000 vaults, 100 000 items, names of at most 1 024 bytes. Parsers MUST reject anything else, as in 6.3.
- Exporting MUST ask for the master password again, and SHOULD warn that anyone with the file and its password can read everything in it.
- A plain CSV export, if offered, MUST be marked as unencrypted and confirmed separately.

## 6.10 Share links

A share link gives someone without BlackBoxus some fields of one item,
until it expires (1 hour to 30 days) or has been opened as many times as
allowed (1 to 100).

The app writes the chosen fields as JSON,
`{"v":1,"title":…,"fields":[{"label":…,"value":…,"hidden":…}]}`, and
seals it with a fresh random 256-bit key:

```text
id     = 16 random bytes
sealed = nonce (12 random bytes) || AES-256-GCM(key, nonce, payload, aad)
aad    = "BlackBoxus link v1" || id
link   = https://blackboxus.pages.dev/s#{base64url(id)}.{base64url(key)}
```

AES-256-GCM is used here, unlike everywhere else, because browsers can
decrypt it with WebCrypto. The ID is bound to the ciphertext, so a server
can't serve one link's contents under another's ID.

- The server stores the ID, the sealed payload (at most 32 KiB of payload),
  the expiry and the view limit (`POST /v1/links`), never the key. Everything
  after `#` stays in the browser.
- The website's `/s` page reads the ID and key, removes them from the
  address bar, and fetches the payload only when the person presses a
  button (`POST /v1/links/{id}/open`), so link previews in chat apps don't
  use up views. It decrypts with WebCrypto and shows every value as text.
- Each opening counts one view; the link is deleted after its last one, and
  by the daily cleanup once it expires. Expired, used-up and removed links
  all answer `not_found`.
- One-time code secrets can't be shared this way: they would make codes
  for good.
- The owner can list their live links (dates and view counts only) and stop
  any of them (`GET /v1/links`, `DELETE /v1/links/{id}`).

## 6.11 Attached files

An item can hold files of up to 5 MiB each. Each is encrypted on the
device with its own random 256-bit key:

```text
file_id = 16 random bytes
sealed  = nonce (24 bytes) || XChaCha20-Poly1305(key, nonce, file, aad)
aad     = "BlackBoxus file v1" || vault_id || file_id
```

- The item gets an attachment field (kind 19) whose value is
  `{"id": base64url(file_id), "name": …, "size": bytes before encryption,
  "key": base64url(key)}`. Only someone who can open the item can open
  the file, and sharing the vault shares its files. Apps never show the
  key, and never send it to their window.
- The sealed file is stored on the server in pieces of 256 KiB
  (`POST /v1/vaults/{id}/files`, then `PUT …/files/{file_id}/{n}` for each
  piece), and read back piece by piece, in one batch
  (`GET …/files/{file_id}/{n}`). Each piece must be exactly the size its
  place in the file requires.
- Owners and editors may add and delete files; any member may read them,
  once every piece is stored. Each account's files count against it, up to
  50 MiB in all; uploads left unfinished for a day are deleted.
- Removing an attachment, or deleting its item for good, deletes the file.
  Moving an item to the trash keeps it, so it can be restored. A deletion
  kept on the device first (6.8) deletes the files once it is sent. A file
  left behind (a deletion sent while the file couldn't be reached) can't be
  opened without the deleted item's key.
- Apps may show an attached picture (PNG, JPEG, GIF, WebP and, on phones,
  HEIC, told by its first bytes, never SVG) without saving it: it is only
  ever in memory.
- Attachments aren't imported, exported or shared by link.

## 6.12 Drop in

An app may take something in while it is locked: a note, a password, what a
QR code says or a file. Locked, it holds no key that opens anything, so it
seals to the account's own public key:

```text
header  = version (2, = 1) || account_id (16)
enc, ss = X-Wing.Encapsulate(pk)
key     = HKDF-SHA256(salt = SHA-256(pk), ikm = ss,
                      info = "BlackBoxus v1 drop-in" || header || enc)
plain   = length (4) || contents || zeros, to a multiple of 1024 bytes
sealed  = header || enc (1120) || nonce (24) || XChaCha20-Poly1305(key, nonce, plain, aad = header)
```

- `pk` is the X-Wing key of the account's key set. The app writes it beside
  the account at every unlock, from the key set itself, never from the
  server.
- `contents` is JSON: `{"kind", "at_ms", "text", "name"?, "file"?}`, with
  `kind` one of `note`, `password`, `code` and `file`, and `name` what the
  person called it, if anything.
- Sealed things stay on the device, at most 50 of them, and are never
  uploaded as they are. Once sealed, the app asks whether to unlock and add
  it to a vault now, which the person chooses, or to leave it. What is left
  the app opens at the next unlock: it saves each as an ordinary item (6.3)
  tagged "Dropped in" in the usual vault (6.13), and deletes the sealed one.
  A file waits until there is a connection. One that doesn't open is deleted.
- Signing out deletes them and the key.

While locked, an app shows only how many wait. Whoever holds the unlocked
phone can add something, but can't read it back, nor anything else.

## 6.13 The usual vault

Something saved from outside a vault (a login typed into an app or a web
page, a passkey, what was dropped in) needs one. Apps MUST show which vault
it goes to where there is more than one, let another be chosen, and say so
when that vault is shared. They start with the first of these that the
account can change:

1. for a login or a passkey, the vault that has a login for that site and
   username; a login there gets the new password instead;
2. the vault set in Settings, kept on the device for that account;
3. the first vault the account created that nobody else is in;
4. the first vault the account created.

Another person's vault is never used unless it was chosen or set, even by an
account made an owner of it: whatever is saved there, others can read.
