//! Attached files (spec section 6.11): uploading a sealed file in pieces,
//! downloading it, and deleting it.
//!
//! ```text
//! vault_core::file::seal_file ─► create_request ─► POST /v1/vaults/{id}/files
//!                              ─► piece_requests ─► PUT  …/files/{file}/{n}, each piece
//! download_requests ─► GET …/files/{file}/{n} (batched) ─► join ─► open_file
//! delete_request ─► DELETE …/files/{file}
//! ```

use vault_core::VaultId;
use vault_core::file::{FILE_ID_LEN, MAX_SEALED_FILE_BYTES};

use crate::http::{Method, Request, Response, Session};
use crate::{ClientError, Result};

fn base(vault: &VaultId, file: &[u8; FILE_ID_LEN]) -> String {
    format!(
        "/v1/vaults/{}/files/{}",
        wire::b64(vault.as_bytes()),
        wire::b64(file)
    )
}

fn json<T: serde::Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|_| ClientError::InvalidResponse)
}

/// `POST /v1/vaults/{id}/files`: room for a sealed file of `size` bytes.
///
/// # Errors
///
/// Returns [`ClientError::InvalidResponse`] if it can't be encoded.
pub fn create_request(
    session: &Session,
    vault: &VaultId,
    file: &[u8; FILE_ID_LEN],
    size: usize,
) -> Result<Request> {
    let body = wire::FilePostRequest {
        file_id: wire::b64(file),
        size: u64::try_from(size).map_err(|_| ClientError::InvalidResponse)?,
    };
    Ok(Request {
        method: Method::Post,
        path: format!("/v1/vaults/{}/files", wire::b64(vault.as_bytes())),
        body: Some(json(&body)?),
        authorization: Some(session.authorization()),
    })
}

/// The `PUT` requests for every piece of `sealed`, in order.
///
/// # Errors
///
/// Returns [`ClientError::InvalidResponse`] if they can't be encoded.
pub fn piece_requests(
    session: &Session,
    vault: &VaultId,
    file: &[u8; FILE_ID_LEN],
    sealed: &[u8],
) -> Result<Vec<Request>> {
    sealed
        .chunks(wire::FILE_PIECE_BYTES)
        .enumerate()
        .map(|(n, piece)| {
            Ok(Request {
                method: Method::Put,
                path: format!("{}/{n}", base(vault, file)),
                body: Some(json(&wire::FilePiece {
                    data: wire::b64(piece),
                })?),
                authorization: Some(session.authorization()),
            })
        })
        .collect()
}

/// The `GET` requests for every piece of a sealed file of `size` bytes.
///
/// # Errors
///
/// Returns [`ClientError::InvalidResponse`] for a size no file can have.
pub fn download_requests(
    session: &Session,
    vault: &VaultId,
    file: &[u8; FILE_ID_LEN],
    size: u64,
) -> Result<Vec<Request>> {
    if size == 0 || size > MAX_SEALED_FILE_BYTES as u64 {
        return Err(ClientError::InvalidResponse);
    }
    Ok((0..wire::file_pieces(size))
        .map(|n| Request::get(format!("{}/{n}", base(vault, file)), Some(session)))
        .collect())
}

/// Puts the downloaded pieces back together, checking each is the size
/// it must be.
///
/// # Errors
///
/// Returns a server error, or [`ClientError::InvalidResponse`] for a piece
/// of the wrong size.
pub fn join(answers: &[Response], size: u64) -> Result<Vec<u8>> {
    let total = usize::try_from(size).map_err(|_| ClientError::InvalidResponse)?;
    let mut sealed = Vec::with_capacity(total);
    for answer in answers {
        let piece: wire::FilePiece = answer.parse()?;
        let left = total.saturating_sub(sealed.len());
        let want = left.min(wire::FILE_PIECE_BYTES);
        let data = wire::unb64(&piece.data, wire::FILE_PIECE_BYTES)
            .filter(|d| d.len() == want)
            .ok_or(ClientError::InvalidResponse)?;
        sealed.extend_from_slice(&data);
    }
    if sealed.len() != total {
        return Err(ClientError::InvalidResponse);
    }
    Ok(sealed)
}

/// `DELETE /v1/vaults/{id}/files/{file}`.
#[must_use]
pub fn delete_request(session: &Session, vault: &VaultId, file: &[u8; FILE_ID_LEN]) -> Request {
    Request {
        method: Method::Delete,
        path: base(vault, file),
        body: None,
        authorization: Some(session.authorization()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(bytes: &[u8]) -> Response {
        Response {
            status: 200,
            retry_after: None,
            body: serde_json::to_vec(&wire::FilePiece {
                data: wire::b64(bytes),
            })
            .unwrap(),
        }
    }

    #[test]
    fn pieces_are_joined_only_at_their_sizes() {
        let full = vec![1_u8; wire::FILE_PIECE_BYTES];
        let size = (wire::FILE_PIECE_BYTES + 10) as u64;
        let joined = join(&[piece(&full), piece(&[2; 10])], size).unwrap();
        assert_eq!(joined.len(), wire::FILE_PIECE_BYTES + 10);
        assert_eq!(joined[wire::FILE_PIECE_BYTES], 2);
        // A short piece, a missing piece, or a long last piece: refused.
        assert!(join(&[piece(&full[1..]), piece(&[2; 11])], size).is_err());
        assert!(join(&[piece(&full)], size).is_err());
        assert!(join(&[piece(&full), piece(&[2; 11])], size).is_err());
    }
}
