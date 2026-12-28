//! Données surprotégées : protect, unprotect, et l'accord donné à un programme.
//! nsh ne voit ni le mot de passe ni la clé. Le service de fichiers dit au noyau de quel
//! objet et de quel programme il s'agit, et le service des comptes pose la question.
use super::{accounts, paths};
use alloc::format;
use nova_cli::{command::Program, console, fileapi::Client, options, protocol as w, runtime as rt, tty};

pub const COMMANDS: [&str; 2] = ["protect", "unprotect"];

fn fail(text: &str) -> rt::Result<u64> {
    console::printable(tty::ERROR, &format!("{text}\n"))?;
    Ok(1)
}

/// Mène une demande posée à son terme. Faux si l'utilisateur ne l'accorde pas.
fn settle(fs: &mut Client, ask: bool) -> rt::Result<bool> {
    if ask {
        match accounts::authorize() {
            Ok(None) => (),
            refused => {
                fs.seal(w::SEAL_CANCEL, 0, b"")?;
                fail(refused?.as_deref().unwrap_or("refusé"))?;
                return Ok(false);
            }
        }
    }
    while fs.seal(w::SEAL_COMMIT, 0, b"")? {}
    Ok(true)
}

/// Lance `run`. S'il lui faut une donnée surprotégée, demande l'accord pour le seul
/// programme `p`, puis recommence. L'accord prend fin avec le programme.
pub fn with_consent(
    fs: &mut Client,
    p: Program,
    args: &[&str],
    mut run: impl FnMut(&mut Client) -> rt::Result<u64>,
) -> rt::Result<u64> {
    match run(fs) {
        Err(w::SEALED) => (),
        done => return done,
    }
    let rank = p as u64;
    if tty::PROGRAMS.get(rank as usize).and_then(|name| Program::named(name, false)) != Some(p) {
        return Err(w::SEALED);
    }
    let options = options::parse(p, args)?;
    let files = if options.files.is_empty() { &["."][..] } else { &options.files };
    let result = (|| {
        for name in files {
            let path = paths::resolve(fs, name)?;
            match fs.seal(w::SEAL_OPEN, rank, path.as_bytes()) {
                // Rien à ouvrir ici : un autre opérande, ou une faute que le programme dira.
                Err(w::UNPROTECTED | w::NOT_FOUND | w::NOT_DIR | rt::DENIED) => (),
                ask => {
                    if !settle(fs, ask?)? {
                        return Ok(1);
                    }
                }
            }
        }
        run(fs)
    })();
    let closed = fs.seal(w::SEAL_CANCEL, 0, b"");
    result.and_then(|status| closed.map(|_| status))
}

fn change(fs: &mut Client, action: u8, name: &str) -> rt::Result<u64> {
    let path = paths::resolve(fs, name)?;
    let ask = fs.seal(action, 0, path.as_bytes())?;
    if !settle(fs, ask)? {
        return Ok(1);
    }
    console::printable(tty::OUTPUT, &if action == w::SEAL_PROTECT {
        format!("{name} est surprotégé : NovaOS te demandera ton accord pour chaque programme.\n")
    } else {
        format!("{name} n'est plus surprotégé. L'original le reste.\n")
    })?;
    Ok(0)
}

pub fn command(fs: &mut Client, name: &str, args: &[&str]) -> rt::Result<u64> {
    let (action, path) = match (name, args) {
        ("protect", ["--duration"]) => return accounts::duration(None),
        ("protect", ["--duration", minutes]) => return accounts::duration(Some(minutes)),
        ("protect", [path] | ["--", path]) => (w::SEAL_PROTECT, path),
        ("protect", _) => return fail("usage : protect fichier-ou-dossier, ou protect --duration [minutes|default] pour la durée des accords"),
        (_, [path] | ["--", path]) => (w::SEAL_SHARE, path),
        _ => return fail("usage : unprotect copie    (faite avec cp : l'original reste surprotégé)"),
    };
    match change(fs, action, path) {
        Err(w::UNSUPPORTED) => fail("rien à surprotéger en mémoire : « login nom » ouvre les fichiers de ton compte"),
        Err(rt::DENIED) => fail("refusé : seul le propriétaire peut le faire"),
        Err(w::EXISTS) if action == w::SEAL_PROTECT => fail("déjà surprotégé"),
        Err(w::BUSY) => fail("occupé : sors de ce dossier et ferme ses fichiers, puis recommence"),
        r => r,
    }
}
