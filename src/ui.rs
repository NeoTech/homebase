//! Questions in the terminal: plain lines, numbers and Enter. No full screen, so it works over
//! ssh, in tmux, on a phone and without colours. `b` goes back, `q` stops.

use crate::os::{self, Hidden};
use crate::util::{print, say, Res, Stop};

/// The answer to one question.
pub enum Reply<T> {
    Got(T),
    Back,
}

pub fn is_terminal() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// Columns and rows, in limits that make sense.
fn size() -> (usize, usize) {
    let (w, h) = os::size();
    (if w == 0 { 80 } else { w.clamp(24, 100) }, if h == 0 { 24 } else { h.max(8) })
}

/// For lines that are cut at spaces. Without a terminal they stay whole.
pub fn columns() -> usize {
    use std::io::IsTerminal;
    if std::io::stdout().is_terminal() {
        size().0 - 1
    } else {
        usize::MAX
    }
}

fn colours() -> bool {
    use std::io::IsTerminal;
    std::io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        && std::env::var_os("TERM").is_some_and(|t| t != "dumb" && !t.is_empty())
}

/// Green, yellow, red or bold, where the terminal can do it.
pub fn paint(code: &str, text: &str) -> String {
    if colours() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.into()
    }
}

/// Breaks a text at spaces. The lines after the first one begin with `indent` spaces.
pub fn wrap(text: &str, width: usize, indent: usize) -> String {
    let mut out = String::new();
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        // A command to type stays in one piece.
        if line.starts_with("    ") {
            out += line;
            continue;
        }
        let mut at = 0;
        for (k, word) in line.split(' ').enumerate() {
            let n = word.chars().count();
            if k > 0 && at > indent && at + 1 + n > width {
                out.push('\n');
                out += &" ".repeat(indent);
                at = indent;
            } else if k > 0 {
                out.push(' ');
                at += 1;
            }
            out += word;
            at += n;
        }
    }
    out
}

/// Text of the guide.
pub fn tell(text: &str) {
    say(&wrap(text, size().0 - 1, 0));
}

/// The same with a mark in front, and the lines below it set in.
pub fn tell_item(mark: &str, text: &str) {
    say(&wrap(&format!("{mark}{text}"), size().0 - 1, mark.chars().count()));
}

pub fn title(text: &str) {
    say("");
    say(&paint("1", &wrap(text, size().0 - 1, 0)));
}

/// A long list, one screen after the other.
pub fn pages(lines: &[(String, String)]) -> Res {
    let (width, height) = size();
    let mut used = 0;
    for (i, (mark, text)) in lines.iter().enumerate() {
        let t = wrap(&format!("{mark}{text}"), width - 1, mark.chars().count());
        let n = t.lines().count();
        if used + n > height - 3 && i > 0 {
            if let Reply::Back = ask(&format!("Enter = more ({} left)", lines.len() - i), None)? {}
            used = 0;
        }
        used += n;
        say(&t);
    }
    Ok(())
}

/// Reads one line, without its end. A closed input and Ctrl-C stop the program.
fn line() -> Res<String> {
    os::read_line().map(|l| clean(&l)).ok_or(Stop::Quit)
}

/// Without arrow keys and other control characters, which a plain line has as text.
fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.next().is_some_and(|c| c == '[' || c == 'O') {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() || c == '~' {
                        break;
                    }
                }
            }
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// One question. Enter takes the default; without one, the answer can be empty.
pub fn ask(question: &str, default: Option<&str>) -> Res<Reply<String>> {
    let d = default.filter(|d| !d.is_empty()).map(|d| format!(" [{d}]")).unwrap_or_default();
    print(&format!("{}{d}: ", wrap(question, size().0 - 1, 0)));
    let text = line()?;
    match text.as_str() {
        "b" | "back" => Ok(Reply::Back),
        "q" | "quit" => Err(Stop::Quit),
        "" => Ok(Reply::Got(default.unwrap_or_default().into())),
        _ => Ok(Reply::Got(text)),
    }
}

/// Asks until `good` takes the answer; it gives the reason when not.
pub fn ask_for<T>(question: &str, default: Option<&str>, good: impl Fn(&str) -> Result<T, String>) -> Res<Reply<T>> {
    loop {
        match ask(question, default)? {
            Reply::Back => return Ok(Reply::Back),
            Reply::Got(t) => match good(&t) {
                Ok(v) => return Ok(Reply::Got(v)),
                Err(why) => tell(&why),
            },
        }
    }
}

/// One of a few. `default` is an index and is the recommended one.
pub fn menu(items: &[String], default: usize) -> Res<Reply<usize>> {
    for (i, item) in items.iter().enumerate() {
        let hint = if i == default { "  (recommended)" } else { "" };
        tell_item(&format!("  {}) ", i + 1), &format!("{item}{hint}"));
    }
    pick(items.len(), default)
}

/// The number of a list that is on the screen.
pub fn pick(n: usize, default: usize) -> Res<Reply<usize>> {
    ask_for("Number", Some(&(default + 1).to_string()), |t| match t.parse::<usize>() {
        Ok(i @ 1..) if i <= n => Ok(i - 1),
        _ => Err(format!("Type a number from 1 to {n}, b to go back or q to stop.")),
    })
}

pub fn yes_no(question: &str, default: bool) -> Res<Reply<bool>> {
    ask_for(question, Some(if default { "yes" } else { "no" }), |t| match t.to_lowercase().as_str() {
        "y" | "yes" => Ok(true),
        "n" | "no" => Ok(false),
        _ => Err("Type yes or no.".into()),
    })
}

/// A secret: what is typed does not show. Without that, homebase does not ask.
pub fn hidden(question: &str) -> Res<Reply<crate::ctx::Secret>> {
    let Some(_quiet) = Hidden::begin() else {
        return crate::util::fault("this terminal cannot hide what you type; use a key file");
    };
    // After the echo is off, so that nothing typed at once can show.
    print(&format!("{question} (it does not show): "));
    let text = line()?;
    Ok(if text == "b" { Reply::Back } else { Reply::Got(crate::ctx::Secret::new(text)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_for_a_small_screen() {
        assert_eq!(wrap("one two three", 8, 2), "one two\n  three");
        assert_eq!(wrap("a\n    a long command stays", 8, 0), "a\n    a long command stays");
        assert_eq!(wrap("  1) one two", 9, 5), "  1) one\n     two");
    }

    #[test]
    fn arrow_keys_are_no_answer() {
        assert_eq!(clean("\x1b[A\x1b[3~ab\x07c \x1bOB"), "abc");
    }
}
