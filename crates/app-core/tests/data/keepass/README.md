KeePass databases made with pykeepass 4.2.0, an implementation separate
from BlackBoxus, to check the importer against files it didn't write. The
master password of each is `correct horse battery`.

| File | Format | Key derivation | Cipher | Protected values |
| --- | --- | --- | --- | --- |
| `v4-argon2d-aes.kdbx` | KDBX 4.0 | Argon2d | AES-256 | ChaCha20 |
| `v4-argon2id-chacha20.kdbx` | KDBX 4.0 | Argon2id | ChaCha20 | ChaCha20 |
| `v4-aeskdf-aes.kdbx` | KDBX 4.0 | AES-KDF | AES-256 | ChaCha20 |
| `v3.1-aeskdf-aes.kdbx` | KDBX 3.1 | AES-KDF | AES-256 | Salsa20 |

Each holds: a login in "Banking" with tags, a hidden custom field, a plain
custom field, a one-time code, an expiry date and one old password; a login
in "Banking/Cards"; a note with non-ASCII text; and an entry in the recycle
bin, which isn't imported.
