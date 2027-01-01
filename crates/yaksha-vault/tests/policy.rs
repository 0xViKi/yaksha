use yaksha_vault::policy::{PasswordProblem, check_new_password};

#[test]
fn password_rules() {
    assert_eq!(check_new_password("elevenchars"), Err(PasswordProblem::TooShort));
    assert_eq!(check_new_password("twelve-chars"), Ok(()));
    assert_eq!(check_new_password(&"xy".repeat(512)), Ok(()));
    assert_eq!(check_new_password(&("xy".repeat(512) + "z")), Err(PasswordProblem::TooLong));
    assert_eq!(check_new_password("password1234"), Err(PasswordProblem::Common));
    assert_eq!(check_new_password("PassWord1234"), Err(PasswordProblem::Common));
}

#[test]
fn length_is_counted_after_nfc() {
    // Twelve code points as typed, but only eleven once the accent is combined.
    assert_eq!(check_new_password("cafe\u{301} tables"), Err(PasswordProblem::TooShort));
    assert_eq!(check_new_password("cafe\u{301} tables!"), Ok(()));
}

#[test]
fn length_in_characters_not_bytes() {
    assert_eq!(check_new_password("ééééé"), Err(PasswordProblem::TooShort));
}
