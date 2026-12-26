//! Asks a model server one time which models it has: `GET /v1/models` of the Claude and OpenAI
//! APIs, as roost does before each start. Some servers list a model under another name than the
//! one that they accept; roost would then wait for ever.

use std::io::Write;
use std::process::Stdio;

use crate::ctx::{Ctx, Secret};
use crate::roost::good_model;

#[derive(Debug, PartialEq)]
pub enum Answer {
    /// Not there now, or not ready yet.
    None,
    RefusesKey,
    /// The names in its list; empty when it has no such list.
    Models(Vec<String>),
}

pub fn ask(c: &Ctx, url: &str, key: Option<&Secret>) -> Answer {
    // The key goes to curl over its stdin: a command line can be seen by others.
    let mut curl = c.command("curl");
    curl.args(["-q", "-s", "-g", "--noproxy", "*", "--max-time", "8", "--max-filesize", "8388608"]);
    curl.args(["-w", "\n%{http_code}", "-H", "@-"]).arg(format!("{url}/v1/models"));
    let child = curl.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return Answer::None };
    if let (Some(mut to), Some(key)) = (child.stdin.take(), key) {
        let _ = to.write_all(format!("Authorization: Bearer {}\n", key.for_file()).as_bytes());
    }
    let Ok(done) = child.wait_with_output() else { return Answer::None };
    let text = String::from_utf8_lossy(&done.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", ""));
    match code.parse::<u16>() {
        Ok(200) if done.status.success() => Answer::Models(names(body)),
        Ok(401 | 403) => Answer::RefusesKey,
        Ok(300..=499) => Answer::Models(Vec::new()),
        _ => Answer::None,
    }
}

/// The `id` of each entry in `data`. An `id` deeper inside an entry is something else.
fn names(json: &str) -> Vec<String> {
    let (mut all, mut depth, mut in_data) = (Vec::new(), 0, false);
    // The last text, and the name before a ':'.
    let (mut text, mut name) = (String::new(), String::new());
    let mut chars = json.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                text.clear();
                while let Some(c) = chars.next().filter(|c| *c != '"') {
                    // No name of a model needs more than `\/`.
                    text.push(if c == '\\' { chars.next().unwrap_or(' ') } else { c });
                }
                if in_data && depth == 3 && name == "id" && good_model(&text).is_ok() {
                    all.push(text.clone());
                }
            }
            ':' => name = std::mem::take(&mut text),
            ',' => name.clear(),
            '{' | '[' => {
                in_data |= depth == 1 && c == '[' && name == "data";
                depth += 1;
                name.clear();
            }
            '}' | ']' => {
                depth -= 1;
                in_data &= depth > 1;
                name.clear();
            }
            _ => {}
        }
    }
    all
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_names_of_models() {
        let list = r#"{"id":"no","object":"list","more":[{"id":"no"}],"data":[{"id":"org\/a-1","root":"no","permission":[{"id":"no"}]}, {"owner":{"id":"no"},"id" : "b"},{"id":"bad name"}],"last":{"x":{"id":"no"}}}"#;
        assert_eq!(super::names(list), ["org/a-1", "b"]);
        for bad in ["", "null", "]]}", "{\"data\":[{\"id\":", "<html>"] {
            assert!(super::names(bad).is_empty(), "{bad}");
        }
    }
}
