use std::time::{Duration, Instant};

use crate::{AppError, Code};

/// Slows down repeated wrong passwords: three free tries, then 1, 2, 4 and up to 30 seconds.
///
/// It only hinders someone at the keyboard. Against a stolen file, the slow password hashing is
/// the protection.
#[derive(Default)]
pub(crate) struct Throttle {
    wrong: u32,
    until: Option<Instant>,
}

impl Throttle {
    pub(crate) fn check(&self, now: Instant) -> Result<(), AppError> {
        let left = self.until.map_or(Duration::ZERO, |until| until.saturating_duration_since(now));
        if left.is_zero() {
            return Ok(());
        }
        let seconds = left.as_secs_f64().ceil() as u32;
        let unit = if seconds == 1 { "second" } else { "seconds" };
        let message = format!("Too many wrong tries. Wait {seconds} {unit}.");
        Err(AppError { wait: Some(seconds), ..AppError::new(Code::Wait, message) })
    }

    /// Notes the result of a try.
    pub(crate) fn note<T>(&mut self, result: &Result<T, AppError>, now: Instant) {
        match result {
            Ok(_) => *self = Self::default(),
            Err(error) if matches!(error.code, Code::WrongPassword | Code::WrongRecoveryKey) => {
                self.wrong = self.wrong.saturating_add(1);
                if let Some(extra) = self.wrong.checked_sub(3) {
                    let wait = Duration::from_secs(1 << extra.min(5)).min(Duration::from_secs(30));
                    self.until = Some(now + wait);
                }
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_grow_to_thirty_seconds_and_reset() {
        let (mut throttle, mut now) = (Throttle::default(), Instant::now());
        let wrong: Result<(), _> = Err(AppError::new(Code::WrongPassword, ""));
        let mut waits = vec![];
        for _ in 0..9 {
            throttle.note(&wrong, now);
            let wait = throttle.check(now).err().and_then(|e| e.wait).unwrap_or(0);
            waits.push(wait);
            now += Duration::from_secs(wait.into());
            assert!(throttle.check(now).is_ok());
        }
        assert_eq!(waits, [0, 0, 1, 2, 4, 8, 16, 30, 30]);
        throttle.note(&Ok(()), now);
        throttle.note(&wrong, now);
        assert!(throttle.check(now).is_ok());
    }

    #[test]
    fn other_errors_do_not_count() {
        let (mut throttle, now) = (Throttle::default(), Instant::now());
        for _ in 0..9 {
            throttle.note::<()>(&Err(AppError::new(Code::MissingFile, "")), now);
        }
        assert!(throttle.check(now).is_ok());
    }
}
