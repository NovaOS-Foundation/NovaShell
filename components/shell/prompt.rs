//! Invite de nsh, écrite dans la variable PROMPT avec une partie des codes de zsh.
//! Rien n'est exécuté : « $(…) » et tout code inconnu s'affichent tels quels.
use alloc::{format, string::String, vec, vec::Vec};
use nova_cli::{console, directory, fileapi::Client, runtime as rt, tty};

/// Sans PROMPT. Les sessions du port série gardent cette invite.
pub const PLAIN: &str = "nsh> ";
/// Invite de départ sur l'écran d'un PC.
pub const SCREEN: &str = "%B%F{green}%n@%m%b %B%F{blue}[%*]%b %F{white}[%~]%f\n%F{blue}->%B %#%b%f ";
/// Au-delà, la saisie commence sur la ligne suivante : l'éditeur réécrit une seule ligne.
const WIDEST: usize = 60;

/// Nom affiché tant que personne n'est connecté, et nom de la machine.
const NOBODY: &str = "anonyme";
const MACHINE: &str = "novaos";

/// Octets affichés au plus, pour qu'un chemin long répété n'épuise pas la mémoire.
const LIMIT: usize = 16 * 1024;

const COLORS: [&str; 8] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];

/// Une ligne est une suite de textes, chacun avec sa forme (0 : texte ordinaire).
type Line = Vec<(u64, String)>;

pub struct Prompt {
    above: Vec<Line>,
    last: Line,
}

impl Prompt {
    pub fn plain(text: &str) -> Self {
        Self { above: Vec::new(), last: vec![(0, String::from(text))] }
    }

    /// Relit l'heure et le répertoire à chaque appel. Une valeur illisible n'empêche pas de saisir.
    pub fn evaluate(source: Option<&str>, fs: &mut Client) -> Self {
        let Some(source) = source else { return Self::plain(PLAIN) };
        let clock = if source.contains("%*") || source.contains("%D{") {
            rt::value(rt::call(rt::CLOCK_UTC, 0, 0, 0)).ok()
        } else {
            None
        };
        let path = if source.contains("%~") && fs.has_ports() { directory::cwd(fs).ok() } else { None };
        let user = if source.contains("%n") || source.contains("%#") { super::accounts::who() } else { None };
        let user = user.as_ref().map_or((NOBODY, false), |(name, admin)| (name.as_str(), *admin));
        let mut above = expand(source, clock, path.as_deref().unwrap_or("?"), user);
        let mut last = above.pop().unwrap_or_default();
        if last.iter().map(|(_, s)| s.len()).sum::<usize>() > WIDEST {
            above.push(core::mem::take(&mut last));
        }
        Self { above, last }
    }

    /// Octets de la dernière ligne, jamais moins que ses colonnes.
    pub fn width(&self) -> usize {
        self.last.iter().map(|(_, s)| s.len()).sum()
    }

    pub fn draw(&self) -> rt::Result<()> {
        for line in &self.above {
            draw(line)?;
            console::write(tty::OUTPUT, "\n")?;
        }
        self.draw_last()
    }

    /// Retire l'invite de l'écran, comme si elle n'avait pas été affichée.
    pub fn erase(&self) -> rt::Result<()> {
        rt::value(rt::call(tty::CONSOLE, tty::SCREEN.into(), tty::ERASE_LINES, self.above.len() as u64)).map(|_| ())
    }

    pub fn draw_last(&self) -> rt::Result<()> {
        draw(&self.last)
    }
}

fn draw(line: &Line) -> rt::Result<()> {
    for (style, text) in line {
        // Une session sans droit sur les couleurs garde le texte.
        if *style == 0 || matches!(console::styled(*style, text), Err(rt::DENIED | rt::BAD_ARGUMENT)) {
            console::write(tty::OUTPUT, text)?;
        }
    }
    Ok(())
}

fn color(name: &str) -> Option<u64> {
    if name == "default" {
        return Some(0);
    }
    let rank = COLORS.iter().position(|c| *c == name)
        .or_else(|| name.parse().ok().filter(|n| *n < COLORS.len() && name.len() == 1))?;
    Some(tty::STYLE_COLOR | rank as u64)
}

struct Lines {
    lines: Vec<Line>,
    style: u64,
    bytes: usize,
}
impl Lines {
    fn text(&mut self, text: &str) {
        for c in text.chars() {
            self.bytes += c.len_utf8();
            if self.bytes > LIMIT {
                return;
            }
            if c == '\n' {
                self.lines.push(Line::new());
                continue;
            }
            // Un nom de fichier ou une variable ne doit pas faire échouer l'affichage.
            let c = if console::safe(c) { c } else { '?' };
            let line = self.lines.last_mut().unwrap();
            match line.last_mut() {
                Some((style, s)) if *style == self.style => s.push(c),
                _ => line.push((self.style, String::from(c))),
            }
        }
    }
}

/// Une seule lecture : une valeur insérée n'est jamais relue comme un code.
pub fn expand(source: &str, clock: Option<u64>, path: &str, user: (&str, bool)) -> Vec<Line> {
    let mut out = Lines { lines: vec![Line::new()], style: 0, bytes: 0 };
    let mut rest = source;
    while let Some(at) = rest.find('%') {
        out.text(&rest[..at]);
        rest = &rest[at..];
        let braces = |head: &str| {
            let inner = rest.strip_prefix(head)?;
            inner.split_once('}').map(|(value, _)| (value, head.len() + value.len() + 1))
        };
        let mut used = 2;
        match rest.as_bytes().get(1) {
            Some(b'%') => out.text("%"),
            Some(b'n') => out.text(user.0),
            Some(b'm') => out.text(MACHINE),
            Some(b'*') => out.text(&date("%T", clock)),
            Some(b'~') => out.text(path),
            // Comme zsh : « # » pour un administrateur.
            Some(b'#') => out.text(if user.1 { "#" } else { "%" }),
            Some(b'B') => out.style |= tty::STYLE_BOLD,
            Some(b'b') => out.style &= !tty::STYLE_BOLD,
            Some(b'f') => out.style &= tty::STYLE_BOLD,
            _ => {
                if let Some((format, n)) = braces("%D{") {
                    out.text(&date(format, clock));
                    used = n;
                } else if let Some((c, n)) = braces("%F{").and_then(|(name, n)| Some((color(name)?, n))) {
                    out.style = out.style & tty::STYLE_BOLD | c;
                    used = n;
                } else {
                    out.text("%");
                    used = 1;
                }
            }
        }
        rest = &rest[used..];
    }
    out.text(rest);
    out.lines
}

/// Année, mois et jour du calendrier grégorien.
fn civil(days: u64) -> (u64, u64, u64) {
    // Années comptées depuis mars, par ères de 400 ans : le jour bissextile vient en dernier.
    let z = days + 719_468;
    let (era, day) = (z / 146_097, z % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (era * 400 + year + u64::from(month <= 2), month, day - (153 * shifted + 2) / 5 + 1)
}

/// Codes numériques de strftime. L'heure est celle de l'horloge de la machine, sans fuseau.
pub fn date(format: &str, clock: Option<u64>) -> String {
    let mut out = String::new();
    let (year, month, day) = civil(clock.unwrap_or(0) / 86_400);
    let time = clock.unwrap_or(0) % 86_400;
    let two = |n: u64| if clock.is_some() { format!("{n:02}") } else { String::from("--") };
    let (h, m, s) = (two(time / 3600), two(time / 60 % 60), two(time % 60));
    let full = if clock.is_some() { format!("{year}") } else { String::from("----") };
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('H') => out.push_str(&h),
            Some('M') => out.push_str(&m),
            Some('S') => out.push_str(&s),
            Some('T' | 'X') => out.push_str(&format!("{h}:{m}:{s}")),
            Some('R') => out.push_str(&format!("{h}:{m}")),
            Some('Y') => out.push_str(&full),
            Some('y') => out.push_str(&two(year % 100)),
            Some('m') => out.push_str(&two(month)),
            Some('d') => out.push_str(&two(day)),
            Some('F') => out.push_str(&format!("{full}-{}-{}", two(month), two(day))),
            Some('%') | None => out.push('%'),
            Some(other) => out.extend(['%', other]),
        }
    }
    out
}
