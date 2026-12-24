use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD;

const REDACTED: &str = "[redacted]";

/// Below this length, a token and its encodings appear in ordinary words by chance.
const MIN_SEARCHED_LENGTH: usize = 8;

/// Replaces each word that holds the token: as it is, in another case, URL-encoded, or in Base64,
/// also as a part of a Basic value.
pub(super) fn redact(text: &str, token: &str) -> String {
    let forms = Forms::of(token);

    text.split(' ')
        .map(|word| if forms.are_in(word) { REDACTED } else { word })
        .collect::<Vec<_>>()
        .join(" ")
}

struct Forms<'a> {
    token: &'a str,
    plain: String,
    encoded: Vec<String>,
}

impl<'a> Forms<'a> {
    fn of(token: &'a str) -> Self {
        Self {
            token,
            plain: token.to_lowercase(),
            encoded: (0..3).map(|offset| base64_core(token, offset)).collect(),
        }
    }

    fn are_in(&self, word: &str) -> bool {
        if self.token.len() < MIN_SEARCHED_LENGTH {
            return word.trim_matches(|character: char| character.is_ascii_punctuation())
                == self.token;
        }

        let decoded = urlencoding::decode_binary(word.as_bytes());

        [word.into(), String::from_utf8_lossy(&decoded)]
            .iter()
            .any(|word| {
                let base64 = with_standard_alphabet(word);

                word.to_lowercase().contains(&self.plain)
                    || self.encoded.iter().any(|form| base64.contains(form))
            })
    }
}

/// The Base64 characters that depend on the token alone, when `offset` more bytes than a multiple
/// of three, such as the user of a Basic value, are in front of it.
fn base64_core(token: &str, offset: usize) -> String {
    let mut bytes = vec![0; offset];
    bytes.extend_from_slice(token.as_bytes());

    let start = (offset * 8).div_ceil(6);
    let end = bytes.len() * 8 / 6;

    STANDARD_NO_PAD.encode(&bytes)[start..end].to_string()
}

fn with_standard_alphabet(word: &str) -> String {
    word.replace('-', "+").replace('_', "/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::{STANDARD, URL_SAFE};

    const TOKEN: &str = "a1b2>>??c3d4/e5f6";

    #[test]
    fn a_token_is_found_in_each_of_its_forms() {
        let mut echoes = vec![
            TOKEN.to_string(),
            TOKEN.to_uppercase(),
            urlencoding::encode(TOKEN).into_owned(),
            urlencoding::encode(TOKEN).to_lowercase(),
            TOKEN.bytes().map(|byte| format!("%{byte:02x}")).collect(),
        ];

        for around in [
            TOKEN.to_string(),
            format!("{TOKEN}:"),
            format!("{TOKEN}:x-oauth-basic"),
            format!("u:{TOKEN}"),
            format!("us:{TOKEN}"),
            format!("user:{TOKEN}"),
        ] {
            echoes.push(STANDARD.encode(&around));
            echoes.push(STANDARD_NO_PAD.encode(&around));
            echoes.push(URL_SAFE.encode(&around));
            echoes.push(urlencoding::encode(&STANDARD.encode(&around)).into_owned());
        }

        for echo in echoes {
            assert_eq!(
                redact(&format!("bad Basic {echo} given"), TOKEN),
                "bad Basic [redacted] given"
            );
            assert!(!redact(&format!("header=\"{echo}\""), TOKEN).contains(&echo));
        }
    }

    #[test]
    fn a_short_token_hides_only_itself() {
        assert_eq!(
            redact("a missing scope: a1, (a) or A", "a"),
            "[redacted] missing scope: a1, [redacted] or A"
        );
        assert_eq!(
            redact("the branch is protected", "branc"),
            "the branch is protected"
        );
    }

    #[test]
    fn a_message_without_the_token_stays() {
        let message = "token lacks write:user, see https://git.example.com/a%20b?x=100%";

        assert_eq!(redact(message, TOKEN), message);
    }
}
