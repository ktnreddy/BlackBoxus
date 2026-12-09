//! Adding a device without typing the Secret Key (spec section 10.3).
//!
//! The new device shows a QR code ([`show_code`]); a signed-in phone scans
//! it and approves ([`approve`]), which sends the account's email address
//! and Secret Key to the server encrypted with a key only the code holds.
//! The new device collects it ([`check`]) and signs in with the master
//! password ([`sign_in`]), which the transfer never contains. The server
//! keeps the transfer for five minutes and hands it out once.
//!
//! The new device shows the code, rather than scanning one, so a computer
//! without a camera can be added. Whoever approves gives away the Secret
//! Key, so the approving screen says to scan only a code on a device of
//! one's own that one is setting up now.

use std::time::{Duration, Instant};

use serde::Serialize;
use vault_core::device::{ENROLMENT_TTL_SECONDS, EnrolmentOffer, EnrolmentPayload};
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::http::Transport;
use crate::state::{AppState, AppStatus};

/// A code being shown on this device, and what came back for it.
pub struct Enrolling {
    offer: EnrolmentOffer,
    shown: Instant,
    received: Option<EnrolmentPayload>,
}

impl core::fmt::Debug for Enrolling {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Enrolling").finish_non_exhaustive()
    }
}

/// The code a new device shows.
#[derive(Debug, Serialize)]
pub struct DeviceCode {
    /// The QR code's text: `blackboxus-enrol:1:` and hex.
    pub code: Zeroizing<String>,
    /// How long it lasts, in seconds.
    pub seconds: u64,
}

/// Where adding this device has got to.
#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Progress {
    /// Not approved yet.
    Waiting,
    /// Approved: sign in with the master password for this account.
    Ready {
        /// The account's email address.
        email: String,
    },
    /// The code ran out, or someone else collected it: show a new one.
    Expired,
}

fn ttl() -> Duration {
    Duration::from_secs(ENROLMENT_TTL_SECONDS)
}

/// Makes a new code for this device to show, replacing any earlier one.
///
/// # Errors
///
/// Returns [`AppError::AccountExists`] on a device already set up, or
/// [`AppError::Internal`] without randomness.
pub fn show_code(state: &AppState) -> Result<DeviceCode, AppError> {
    let slot = &state.enrolling;
    if state.account().is_some() {
        return Err(AppError::AccountExists);
    }
    let offer = EnrolmentOffer::generate().map_err(|_| AppError::Internal)?;
    let code = offer.to_qr_text();
    *slot.lock().map_err(|_| AppError::Internal)? = Some(Enrolling {
        offer,
        shown: Instant::now(),
        received: None,
    });
    Ok(DeviceCode {
        code,
        seconds: ENROLMENT_TTL_SECONDS,
    })
}

/// Asks the server once whether the code has been approved. The window
/// asks every few seconds while the code is shown.
///
/// # Errors
///
/// Returns [`AppError::Offline`], or [`AppError::Tampered`] if what came
/// back was for another server.
pub fn check(state: &AppState) -> Result<Progress, AppError> {
    let slot = &state.enrolling;
    let mut guard = slot.lock().map_err(|_| AppError::Internal)?;
    let Some(enrolling) = guard.as_mut() else {
        return Ok(Progress::Expired);
    };
    if let Some(payload) = &enrolling.received {
        return Ok(Progress::Ready {
            email: payload.email.as_str().to_owned(),
        });
    }
    if enrolling.shown.elapsed() >= ttl() {
        *guard = None;
        return Ok(Progress::Expired);
    }
    let request = client_core::enrolment::fetch_request(&enrolling.offer);
    let response = state.transport.send(&request)?;
    // Not there yet (or, rarely, collected by someone else, which shows as
    // the code running out); too many asks is also only a wait.
    if !(200..300).contains(&response.status) {
        return Ok(Progress::Waiting);
    }
    let payload = client_core::enrolment::receive(&enrolling.offer, &response)
        .map_err(|_| AppError::Tampered)?;
    if payload.server.as_str() != crate::api::server()?.as_str() {
        *guard = None;
        return Err(AppError::Tampered);
    }
    let email = payload.email.as_str().to_owned();
    enrolling.received = Some(payload);
    Ok(Progress::Ready { email })
}

/// Signs in on this device with what an approving device sent and the
/// master password.
///
/// # Errors
///
/// Returns [`AppError::DeviceCodeExpired`] if nothing was received, or as
/// [`crate::api::sign_in`].
pub fn sign_in(
    state: &AppState,
    password: Zeroizing<String>,
    code: Option<Zeroizing<String>>,
) -> Result<AppStatus, AppError> {
    let slot = &state.enrolling;
    let (email, secret_key) = {
        let guard = slot.lock().map_err(|_| AppError::Internal)?;
        let payload = guard
            .as_ref()
            .and_then(|e| e.received.as_ref())
            .ok_or(AppError::DeviceCodeExpired)?;
        (
            payload.email.as_str().to_owned(),
            payload.secret_key.to_display_string(),
        )
    };
    let status = crate::api::sign_in_with_code(state, email, secret_key, password, code)?;
    *slot.lock().map_err(|_| AppError::Internal)? = None;
    Ok(status)
}

/// Forgets the code being shown.
pub fn cancel(state: &AppState) {
    if let Ok(mut guard) = state.enrolling.lock() {
        *guard = None;
    }
}

/// On a signed-in device: approves the new device whose code was scanned,
/// sending it this account's email address and Secret Key, encrypted so
/// only that code can open them.
///
/// # Errors
///
/// Returns [`AppError::InvalidDeviceCode`] for anything that isn't such a
/// code, [`AppError::DeviceCodeExpired`] if it was already used, or a
/// server or network failure.
pub fn approve(state: &AppState, code: &str) -> Result<(), AppError> {
    let offer =
        EnrolmentOffer::from_qr_text(code.trim()).map_err(|_| AppError::InvalidDeviceCode)?;
    state.require_online()?;
    let record = state.account().ok_or(AppError::NoAccount)?;
    let secret_key = state.storage.secret_key(&record)?;
    let email = vault_core::ClientIdentity::new(&record.email)?;
    let server = crate::api::server()?;
    let request = state.read_session(|s| {
        Ok(client_core::enrolment::offer_request(
            &offer,
            &s.unlocked.session,
            &email,
            &server,
            &secret_key,
            None,
        )?)
    })?;
    let response = state.transport.send(&request)?;
    // The server keeps one transfer per code: a second approval of the
    // same code is refused.
    if response.status == 409 {
        return Err(AppError::DeviceCodeExpired);
    }
    Ok(client_core::enrolment::offer_sent(&response)?)
}
