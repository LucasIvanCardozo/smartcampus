use crate::error::CoreError;

/// Extracts the DNI number (7–8 digits) from either manual input or the raw
/// PDF417 string of an Argentine DNI read by a keyboard-wedge scanner.
///
/// - Plain: `40111222`
/// - New format: `tramite@APELLIDO@NOMBRE@SEXO@DNI@EJEMPLAR@NACIMIENTO@EMISION...` (DNI at index 4)
/// - Old format: starts with '@', DNI at index 1 (may carry a letter suffix)
pub fn parse_dni(raw: &str) -> Result<String, CoreError> {
    let raw = raw.trim();
    let digits = if let Some(rest) = raw.strip_prefix('@') {
        // Old format: the field may carry a letter suffix, keep only the digits.
        let field = rest.split('@').next().unwrap_or_default();
        field
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    } else if raw.contains('@') {
        raw.split('@').nth(4).unwrap_or_default().trim().to_string()
    } else {
        raw.to_string()
    };
    if (7..=8).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_digit()) {
        Ok(digits)
    } else {
        Err(CoreError::InvalidFormat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_dni() {
        assert_eq!(parse_dni("40111222").unwrap(), "40111222");
        assert_eq!(parse_dni("  4111222 \n").unwrap(), "4111222");
    }

    #[test]
    fn new_format() {
        let raw = "00123456789@GOMEZ@ANA@F@40111222@A@01/02/2000@15/03/2020@231";
        assert_eq!(parse_dni(raw).unwrap(), "40111222");
    }

    #[test]
    fn old_format() {
        assert_eq!(
            parse_dni("@41222333@A@PEREZ@BRUNO@M@01/01/1999@").unwrap(),
            "41222333"
        );
        assert_eq!(parse_dni("@41222333 A@x@y").unwrap(), "41222333");
    }

    #[test]
    fn invalid_inputs() {
        for raw in [
            "",
            "   ",
            "abc",
            "123456",
            "123456789",
            "4011122x",
            "a@b@c",
            "@@x",
            "00123@GOMEZ@ANA@F@12@A",
            "x@y@z@w@abcdefgh@e",
        ] {
            assert_eq!(
                parse_dni(raw),
                Err(CoreError::InvalidFormat),
                "input {raw:?}"
            );
        }
    }
}
