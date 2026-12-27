//! Droits sur les fichiers d'un compte : chmod, chgrp et chown.
//! nsh ne fait que porter la demande. Le service de fichiers sait qui il sert et décide.
use super::{accounts, paths};
use alloc::{format, string::String};
use nova_cli::{console, fileapi::Client, protocol as w, runtime as rt, tty};

pub const COMMANDS: [&str; 3] = ["chmod", "chgrp", "chown"];

fn fail(text: &str) -> rt::Result<u64> {
    console::write(tty::ERROR, &format!("{text}\n"))?;
    Ok(1)
}

/// Mode demandé, en octal ou en lettres (« u+rw,go-w »), à partir du mode actuel.
fn mode(text: &str, now: u16) -> Option<u16> {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        return u16::from_str_radix(text, 8).ok().filter(|m| (3..=4).contains(&text.len()) && *m <= 0o1777);
    }
    let mut mode = now;
    for part in text.split(',') {
        let at = part.find(['+', '-', '='])?;
        let (who, rest) = part.split_at(at);
        let mut wide = 0;
        for c in who.chars() {
            wide |= match c {
                'u' => 0o700,
                'g' => 0o070,
                'o' => 0o007,
                'a' => 0o777,
                _ => return None,
            };
        }
        if who.is_empty() {
            wide = 0o777;
        }
        let mut bits = 0;
        for c in rest[1..].chars() {
            bits |= match c {
                'r' => 0o444 & wide,
                'w' => 0o222 & wide,
                'x' => 0o111 & wide,
                't' => 0o1000,
                _ => return None,
            };
        }
        mode = match rest.as_bytes()[0] {
            b'+' => mode | bits,
            b'-' => mode & !bits,
            _ => mode & !wide | bits,
        };
    }
    Some(mode)
}

fn change(fs: &mut Client, name: &str, wanted: &str, owner: &[u8], path: &str) -> rt::Result<u64> {
    let path = paths::resolve(fs, path)?;
    let mut shared = false;
    let done = match name {
        "chmod" => {
            let directory = fs.at(w::LOOKUP_AT, 0, path.as_bytes(), 0)?[w::PAYLOAD + 24] == 2;
            let now = fs.at(w::ACCESS, 0, path.as_bytes(), 0)?;
            let now = u16::from_le_bytes([now[w::PAYLOAD + 64], now[w::PAYLOAD + 65]]);
            let Some(mode) = mode(wanted, now) else { return fail("mode refusé : 640, ou u+rw,go-w par exemple") };
            if !directory && mode & !0o666 != 0 {
                return fail("un fichier n'a pas de droit x : seuls les dossiers en ont besoin");
            }
            shared = mode & 0o077 != 0;
            fs.set_access(path.as_bytes(), w::SET_MODE, mode.into(), &[])
        }
        "chgrp" => fs.set_access(path.as_bytes(), w::SET_GROUP, 0, wanted.as_bytes()),
        _ => fs.set_access(path.as_bytes(), w::SET_OWNER, 0, owner),
    };
    match done {
        Err(rt::DENIED) if name == "chgrp" => fail("refusé : il faut être le propriétaire et faire partie du groupe"),
        Err(rt::DENIED) if name == "chown" => fail("refusé : réservé à un administrateur"),
        Err(rt::DENIED) => fail("refusé : seul le propriétaire peut le faire"),
        Err(e) => Err(e),
        Ok(()) => {
            // Un droit de plus ne donne pas la clé : le dire, plutôt que laisser croire.
            if (shared || name == "chgrp") && fs.at(w::ACCESS, 0, path.as_bytes(), 0)?[w::PAYLOAD + 67] != w::PLAIN {
                console::write(tty::OUTPUT, "Chiffré : reste privé, lisible par toi seul. Pour partager, copie-le dans /commun avec cp.\n")?;
            }
            Ok(0)
        }
    }
}

pub fn command(fs: &mut Client, name: &str, args: &[&str]) -> rt::Result<u64> {
    let [wanted, files @ ..] = args else { return usage(name) };
    if files.is_empty() || wanted.is_empty() || wanted.len() > 32 {
        return usage(name);
    }
    let mut owner = alloc::vec::Vec::new();
    if name == "chown" {
        match accounts::reference(wanted)? {
            Ok(id) => owner.extend_from_slice(&id),
            Err(why) => return fail(&why),
        }
        owner.extend_from_slice(wanted.as_bytes());
    }
    let mut status = 0;
    for path in files {
        status = status.max(match change(fs, name, wanted, &owner, path) {
            Err(w::UNSUPPORTED) => {
                return fail("pas de droits sur les fichiers en mémoire : « login nom » ouvre ceux de ton compte");
            }
            r => r?,
        });
    }
    Ok(status)
}

fn usage(name: &str) -> rt::Result<u64> {
    let text: String = match name {
        "chmod" => "chmod mode fichier…    (640, ou u+rw,go-w)".into(),
        "chgrp" => "chgrp groupe fichier…".into(),
        _ => "chown nom fichier…    (administrateur)".into(),
    };
    fail(&format!("usage : {text}"))
}
