use std::env::VarError;

pub const GIVEN: &str = "BACH_COMMIT";
const SHORTEST: usize = 7;
const LONGEST: usize = 64;

pub fn is_commit(word: &str) -> bool {
    (SHORTEST..=LONGEST).contains(&word.len())
        && word.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn given(variable: Result<String, VarError>) -> Result<Option<String>, String> {
    let said = match variable {
        Err(VarError::NotPresent) => return Ok(None),
        Ok(word) if is_commit(&word) => return Ok(Some(word)),
        Ok(word) => format!("{word:?}"),
        Err(VarError::NotUnicode(word)) => format!("{word:?}"),
    };
    Err(format!(
        "{GIVEN} is {said}, which is no commit: {SHORTEST} to {LONGEST} digits from 0 to 9 and a to f"
    ))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    use super::*;

    #[test]
    fn a_commit_that_is_given_is_taken_and_none_is_no_mistake() {
        let commit = "1882da3ad639".to_string();
        assert_eq!(given(Ok(commit.clone())), Ok(Some(commit)));
        assert_eq!(given(Err(VarError::NotPresent)), Ok(None));
    }

    #[test]
    fn whatever_else_is_given_fails_also_when_it_is_empty_or_no_text() {
        for word in ["", "main", "1882DA3", "1882da", &"a".repeat(65)] {
            let outcome = given(Ok(word.to_string()));
            assert!(
                outcome.is_err_and(|why| why.contains("no commit")),
                "{word}"
            );
        }
        let no_text = OsString::from_vec(vec![0xff; 7]);
        assert!(given(Err(VarError::NotUnicode(no_text))).is_err());
    }
}
