//! Vue du manuel sur le terminal natif du shell.
use super::screen_input::{Input, screen};
use alloc::{string::String, vec::Vec};
use documentation::{BOLD, Line, UNDERLINE};
use nova_cli::{console, documentation, protocol, runtime as rt, tty};
use unicode_width::UnicodeWidthChar;

/// Fin d'un texte qui tient sur une ligne : la saisie d'une recherche garde son curseur.
fn tail(text: &str, width: usize) -> &str {
    let mut cols = 0;
    let start = text.char_indices().rev().take_while(|(_, c)| {
        cols += c.width().unwrap_or(0);
        cols <= width
    });
    &text[start.last().map_or(text.len(), |(i, _)| i)..]
}

fn row(n: usize) -> rt::Result<()> {
    screen(tty::POSITION, ((n as u64 + 1) << 16) | 1)?;
    screen(tty::ERASE_EOL, 0).map(|_| ())
}

fn status(n: usize, text: &str) -> rt::Result<()> {
    row(n)?;
    console::write(tty::OUTPUT, text)
}

fn draw(n: usize, line: Option<&Line>) -> rt::Result<()> {
    row(n)?;
    for (style, text) in line.into_iter().flat_map(Line::runs) {
        match style {
            BOLD => console::styled(tty::STYLE_BOLD, text)?,
            UNDERLINE => console::styled(tty::STYLE_UNDERLINE, text)?,
            _ => console::write(tty::OUTPUT, text)?,
        }
    }
    Ok(())
}

/// Occurrence suivante, à partir d'une ligne et d'un octet, puis depuis le début de la page.
fn search(body: &[Line], query: &str, (line, byte): (usize, usize)) -> Option<(usize, usize)> {
    let first = body[line].text.get(byte..).and_then(|rest| rest.find(query)).map(|i| (line, byte + i));
    first.or_else(|| {
        let (before, after) = body.split_at(line + 1);
        let whole = |(n, line): (usize, &Line)| line.text.find(query).map(|i| (n, i));
        after.iter().enumerate().map(|(n, l)| (line + 1 + n, l)).find_map(whole).or_else(|| before.iter().enumerate().find_map(whole))
    })
}

fn read_search(input: &mut Input, n: usize, width: usize) -> rt::Result<String> {
    let mut bytes = Vec::new();
    loop {
        let display = core::str::from_utf8(&bytes).unwrap_or("");
        let prompt = alloc::format!("/{display}");
        status(n, tail(&prompt, width))?;
        match input.key()? {
            13 | 10 => return String::from_utf8(bytes).map_err(|_| rt::BAD_ARGUMENT),
            3 | 27 => return Ok(String::new()),
            8 | 127 => {
                bytes.pop();
                while core::str::from_utf8(&bytes).is_err() {
                    bytes.pop();
                }
            }
            b if b >= 32 && b != 127 && bytes.len() < 96 => bytes.push(b),
            _ => (),
        }
        if let Ok(value) = core::str::from_utf8(&bytes)
            && !value.chars().all(console::safe)
        {
            bytes.clear();
        }
    }
}

pub fn open(args: &[&str], lang: documentation::Language) -> rt::Result<u64> {
    if args.is_empty() {
        console::write(
            tty::ERROR,
            lang.select(
                "usage: man [section] command [subcommand...]\n",
                "usage : man [section] commande [sous-commande...]\n",
            ),
        )?;
        return Ok(rt::BAD_ARGUMENT);
    }
    let found = documentation::search(args).and_then(|(page, path)| Some((page, path, page.manual(path, lang, 80)?)));
    let Some((page, path, mut body)) = found else {
        console::write(
            tty::ERROR,
            lang.select("man: page not found\n", "man : page absente\n"),
        )?;
        return Ok(protocol::NOT_FOUND);
    };
    let mut input = Input::default();
    let mut top: usize = 0;
    let mut query = String::new();
    let mut message = "";
    let mut occurrence: Option<(usize, usize)> = None;
    let mut laid = 80;
    loop {
        let (rows, cols) = input.geometry(false)?;
        let width = usize::from(cols.saturating_sub(1).max(1));
        let height = usize::from(rows.saturating_sub(1));
        if width != laid {
            // Les lignes changent avec la largeur : l'occurrence trouvée ne vaut plus.
            body = page.manual(path, lang, width).ok_or(rt::BAD_ARGUMENT)?;
            (laid, occurrence) = (width, None);
        }
        let end = body.len().saturating_sub(height.max(1));
        top = top.min(end);
        for n in 0..height {
            draw(n, body.get(top + n))?;
        }
        let bar = alloc::format!(
            "man {} {}/{}  {}  {message}",
            args[0..args.len() - path.len()].join(" "),
            top + 1,
            body.len(),
            lang.select("q quit  / search", "q quitter  / chercher")
        );
        let end_bar = bar.char_indices().nth(width).map_or(bar.len(), |(i, _)| i);
        status(height, &bar[..end_bar])?;
        let Some(mut key) = input.event()? else {
            continue;
        };
        if key == 27 {
            if matches!(input.key()?, b'[' | b'O') {
                key = match input.key()? {
                    b'A' => b'k',
                    b'B' => b'j',
                    b'H' => b'g',
                    b'F' => b'G',
                    _ => continue,
                };
            } else {
                continue;
            }
        }
        message = "";
        match key {
            b'q' | 3 => {
                input.leave()?;
                return Ok(0);
            }
            b'j' | 13 | 10 => top = top.saturating_add(1),
            b'k' => top = top.saturating_sub(1),
            b' ' => top = top.saturating_add(height),
            b'b' => top = top.saturating_sub(height),
            b'g' => top = 0,
            b'G' => top = end,
            b'/' | b'n' => {
                if key == b'/' {
                    query = read_search(&mut input, height, width)?;
                    occurrence = None;
                }
                if !query.is_empty() {
                    // Un caractère après l'occurrence en cours, ou le haut de l'écran.
                    let start = occurrence.map_or((top, 0), |(line, byte)| {
                        let step = body[line].text[byte..].chars().next().map_or(0, char::len_utf8);
                        (line, byte + step)
                    });
                    occurrence = search(&body, &query, start);
                    if let Some((line, _)) = occurrence {
                        top = line;
                        message = lang.select("found", "trouvé");
                    } else {
                        message = lang.select("not found", "introuvable");
                    }
                }
            }
            _ => (),
        }
    }
}
