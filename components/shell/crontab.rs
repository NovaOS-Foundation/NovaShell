//! `crontab` et `crond`, avec les options, l'ordre des contrôles et les messages de cronie
//! 1.7.1. La table est gardée par le service des comptes, jamais dans un fichier.
use super::{
    accounts, crontab_table as table,
    input::{Input, Key},
    paths,
    script::{Engine, Frame},
};
use alloc::{format, string::String, vec, vec::Vec};
use nova_cli::{console, fileapi::Client, protocol as w, runtime as rt, tty};

pub const COMMANDS: [&str; 3] = ["crontab", "cron", "crond"];

const VERSION: &str = "cronie 1.7.1\n";
/// Lu dans un fichier ou au clavier : bien plus qu'une table installable.
const READ_MAX: usize = 1 << 20;
const USAGE: &str = "Usage:
 crontab [options] file
 crontab [options]
 crontab -n [hostname]

Options:
 -u <user>  define user
 -e         edit user's crontab
 -l         list user's crontab
 -r         delete user's crontab
 -i         prompt before deleting
 -n <host>  set host in cluster to run users' crontabs
 -c         get host in cluster to run users' crontabs
 -T <file>  test a crontab file syntax
 -s         selinux context
 -V         print version and exit

Default operation is replace, per 1003.2
";
const DAEMON_OPTIONS: &str = "
Options:
 -h         print this message 
 -i         daemon runs without inotify support
 -m <comm>  off, or specify preferred client for sending mails
 -n         run in foreground
 -f         run in foreground, the same as -n
 -p         permit any crontab
 -P         inherit PATH from environment instead of using default value            of \"/usr/bin:/bin:/usr/sbin:/sbin\"
 -c         enable clustering support
 -s         log into syslog instead of sending mails
 -V         print version and exit
 -x <flag>  print debug information

Debugging flags are: ext,sch,proc,pars,load,misc,test,bit
";

/// Raison d'arrêter la commande, déjà affichée ou non.
enum Stop {
    /// Texte pour la sortie d'erreur, puis le code 1.
    Say(String),
    Fault(u64),
}
impl From<u64> for Stop {
    fn from(code: u64) -> Self {
        Self::Fault(code)
    }
}
type Outcome<T> = Result<T, Stop>;

fn stop<T>(text: impl Into<String>) -> Outcome<T> {
    Err(Stop::Say(text.into()))
}
fn usage<T>(message: &str) -> Outcome<T> {
    stop(format!("crontab: usage error: {message}\n{USAGE}"))
}
fn say(text: &str) -> rt::Result<()> {
    console::printable(tty::OUTPUT, text)
}
fn warn(text: &str) -> rt::Result<()> {
    console::printable(tty::ERROR, text)
}
/// Phrase de `strerror`, sinon celle de nsh.
fn reason(code: u64) -> &'static str {
    match code {
        w::NOT_FOUND => "No such file or directory",
        w::NOT_DIR => "Not a directory",
        w::IS_DIR => "Is a directory",
        rt::DENIED | w::SEALED => "Permission denied",
        w::FULL => "No space left on device",
        w::IO => "Input/output error",
        other => console::reason(other),
    }
}

/// `getopt` de la glibc : les arguments ordinaires peuvent précéder les options.
struct Getopt<'a> {
    program: &'a str,
    letters: &'a str,
    args: &'a [&'a str],
    cluster: &'a str,
    operands: Vec<&'a str>,
}
impl<'a> Getopt<'a> {
    fn new(program: &'a str, letters: &'a str, args: &'a [&'a str]) -> Self {
        Self { program, letters, args, cluster: "", operands: Vec::new() }
    }
    /// Lettre suivante et sa valeur, « ? » après une option refusée et annoncée.
    fn next(&mut self) -> rt::Result<Option<(char, &'a str)>> {
        while self.cluster.is_empty() {
            let Some((first, rest)) = self.args.split_first() else { return Ok(None) };
            self.args = rest;
            match first.strip_prefix('-') {
                Some("-") => {
                    self.operands.extend(rest);
                    self.args = &[];
                    return Ok(None);
                }
                None | Some("") => self.operands.push(first),
                Some(cluster) => self.cluster = cluster,
            }
        }
        let letter = self.cluster.chars().next().unwrap();
        self.cluster = &self.cluster[letter.len_utf8()..];
        let known = if letter == ':' { None } else { self.letters.find(letter) };
        let Some(at) = known else {
            warn(&format!("{}: invalid option -- '{letter}'\n", self.program))?;
            return Ok(Some(('?', "")));
        };
        if !self.letters[at + 1..].starts_with(':') {
            return Ok(Some((letter, "")));
        }
        let attached = core::mem::take(&mut self.cluster);
        if !attached.is_empty() {
            return Ok(Some((letter, attached)));
        }
        let Some((value, rest)) = self.args.split_first() else {
            warn(&format!("{}: option requires an argument -- '{letter}'\n", self.program))?;
            return Ok(Some(('?', "")));
        };
        self.args = rest;
        Ok(Some((letter, value)))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Operation {
    List,
    Delete,
    Edit,
    Replace,
    Test,
    SetHost,
    GetHost,
}

/// Le compte dont la table est lue ou changée, et celui qui le demande.
struct Request {
    real: String,
    user: String,
    administrator: bool,
    confirm: bool,
}
impl Request {
    /// Nom envoyé au service des comptes : vide pour sa propre table.
    fn target(&self) -> &str {
        if self.user == self.real { "" } else { &self.user }
    }
    fn table(&self) -> Outcome<Option<Vec<u8>>> {
        accounts::table(self.target())?.map_err(|text| Stop::Say(format!("crontab: {text}\n")))
    }
}

pub fn command(engine: &mut Engine, frame: &Frame, name: &str, args: &[&str], depth: usize) -> rt::Result<u64> {
    let result = if name == "crontab" { crontab(engine, frame, args, depth) } else { daemon(name, args) };
    match result {
        Ok(status) => Ok(status),
        Err(Stop::Say(text)) => {
            warn(&text)?;
            Ok(1)
        }
        Err(Stop::Fault(code)) => Err(code),
    }
}

fn crontab(engine: &mut Engine, frame: &Frame, args: &[&str], depth: usize) -> Outcome<u64> {
    let account = accounts::account()?;
    let administrator = matches!(account, Ok((_, true)));
    let mut user: Option<&str> = None;
    let mut operation = None;
    let mut confirm = false;
    let mut options = Getopt::new("crontab", "u:lerTisncV", args);
    let privileged = "must be privileged to use -u\n";
    while let Some((letter, value)) = options.next()? {
        let other = user.is_some_and(|u| !matches!(&account, Ok((name, _)) if name == u));
        let mut choose = |wanted| {
            if operation.replace(wanted).is_some() { usage("only one operation permitted") } else { Ok(()) }
        };
        match letter {
            'u' => {
                if !administrator {
                    // Refusé par le service des comptes, qui garde la trace de l'essai.
                    if account.is_ok() {
                        let _ = accounts::table(value)?;
                    }
                    return stop(privileged);
                }
                if matches!(operation, Some(Operation::SetHost | Operation::GetHost | Operation::Test)) {
                    return stop("cannot use -u with -n, -c or -T\n");
                }
                match accounts::exists(value)? {
                    Ok(true) => user = Some(value),
                    Ok(false) => return stop(format!("crontab:  user `{value}' unknown\n")),
                    Err(text) => return stop(format!("crontab: {text}\n")),
                }
            }
            'l' => choose(Operation::List)?,
            'r' => choose(Operation::Delete)?,
            'e' => choose(Operation::Edit)?,
            'T' => choose(Operation::Test)?,
            'i' => confirm = true,
            's' => return stop("Cannot obtain SELinux process context: NovaOS does not use SELinux\n"),
            'n' if !administrator => return stop("must be privileged to set host with -n\n"),
            'n' | 'c' => {
                choose(if letter == 'n' { Operation::SetHost } else { Operation::GetHost })?;
                if other {
                    return stop("cannot use -u with -n or -c\n");
                }
            }
            'V' => {
                say(VERSION)?;
                return Ok(0);
            }
            _ => return usage("unrecognized option"),
        }
    }
    let mut operands = options.operands.into_iter();
    let operation = operation.unwrap_or(Operation::Replace);
    if operation == Operation::SetHost {
        operands.next();
    }
    let mut file = "";
    if matches!(operation, Operation::Replace | Operation::Test) {
        // nsh n'a pas de redirection : l'entrée standard est toujours le clavier.
        file = match operands.next() {
            Some(name) => name,
            None => return usage("file name or - (for stdin) must be specified"),
        };
    }
    if operands.next().is_some() {
        return usage("no arguments permitted after this option");
    }
    if matches!(operation, Operation::SetHost | Operation::GetHost) {
        return stop("crontab: NovaOS runs on one machine, without a cluster: -n and -c do nothing\n");
    }
    let bytes = match operation {
        Operation::Replace | Operation::Test => Some(source(engine.files(), file)?),
        _ => None,
    };
    if operation == Operation::Test {
        return Ok(if check(bytes.as_deref().unwrap(), file, administrator)? {
            warn("No syntax issues were found in the crontab file.\n")?;
            0
        } else {
            warn("Invalid crontab file. Syntax issues were found.\n")?;
            1
        });
    }
    let real = account.map_err(|text| Stop::Say(format!("crontab: {text}\n")))?.0;
    let r = Request { user: user.map_or_else(|| real.clone(), String::from), real, administrator, confirm };
    match operation {
        Operation::List => list(&r, frame),
        Operation::Delete => delete(&r, engine.files(), frame),
        Operation::Edit => edit(&r, engine, frame, depth),
        _ => Ok(u64::from(replace(&r, engine.files(), frame, &bytes.unwrap(), file)? != Installed::Yes)),
    }
}

// --- Fichiers -------------------------------------------------------------------------

fn source(fs: &mut Client, name: &str) -> Outcome<Vec<u8>> {
    if name == "-" {
        return Ok(typed()?);
    }
    let fault = |code| Stop::Say(format!("{name}: {}\n", reason(code)));
    let path = if name.is_empty() { Err(w::NOT_FOUND) } else { paths::resolve(fs, name) }.map_err(fault)?;
    let stat = fs.at(w::LOOKUP_AT, 0, path.as_bytes(), 0).map_err(fault)?;
    if stat[w::PAYLOAD + 24] == 2 {
        return stop(format!("invalid crontab file: '{name}' is a directory\n"));
    }
    read(fs, &path).map_err(fault)
}
fn read(fs: &mut Client, path: &str) -> rt::Result<Vec<u8>> {
    let handle = fs.open_at(0, path.as_bytes(), w::READABLE)?;
    let result = (|| {
        let len = w::word(&fs.simple(w::STAT, handle)?, w::PAYLOAD + 16);
        if len > READ_MAX as u64 {
            return Err(rt::LIMIT);
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len as usize).map_err(|_| rt::NO_MEMORY)?;
        bytes.resize(len as usize, 0);
        let n = fs.read(handle, 0, &mut bytes)?;
        bytes.truncate(n);
        Ok(bytes)
    })();
    let closed = fs.close(handle);
    result.and_then(|bytes| closed.map(|()| bytes))
}
/// Écrit un fichier neuf, à la place de l'ancien.
fn write(fs: &mut Client, path: &str, bytes: &[u8]) -> rt::Result<()> {
    match fs.at(w::UNLINK_AT, 0, path.as_bytes(), 0) {
        Ok(_) | Err(w::NOT_FOUND) => (),
        Err(e) => return Err(e),
    }
    let handle = fs.open_at(0, path.as_bytes(), w::WRITABLE | w::CREATE)?;
    let result = bytes.chunks(w::MAX_WRITE).enumerate().try_for_each(|(i, part)| {
        fs.write(handle, (i * w::MAX_WRITE) as u64, part)?;
        fs.sync(handle).map(|_| ())
    });
    let closed = fs.close(handle);
    result.and(closed)
}

/// Texte tapé jusqu'à Ctrl+D. Ctrl+C abandonne la commande.
fn typed() -> rt::Result<Vec<u8>> {
    let mut input = Input::text();
    let mut text = String::new();
    while let Some(line) = line(&mut input)? {
        text.push_str(&line);
        if text.len() > READ_MAX {
            return Err(rt::LIMIT);
        }
    }
    Ok(text.into_bytes())
}
/// Une ligne tapée, avec son saut de ligne. Rien après Ctrl+D sur une ligne vide.
fn line(input: &mut Input) -> rt::Result<Option<String>> {
    let mut line = String::new();
    loop {
        let shown = match input.next()? {
            Key::Enter => {
                console::write(tty::OUTPUT, "\n")?;
                line.push('\n');
                return Ok(Some(line));
            }
            Key::Cancel => {
                console::write(tty::OUTPUT, "^C\n")?;
                return Err(rt::CANCELLED);
            }
            // Ctrl+D rend ce qui est tapé, sans saut de ligne, puis la fin du texte.
            Key::Eof => return Ok((!line.is_empty()).then_some(line)),
            Key::Erase => {
                if line.pop().is_some() {
                    console::edit(1)?;
                    console::write(tty::OUTPUT, " ")?;
                    console::edit(1)?;
                }
                continue;
            }
            Key::Char(c) => c,
            Key::Tab => '\t',
            _ => continue,
        };
        line.push(shown);
        if line.len() > READ_MAX {
            return Err(rt::LIMIT);
        }
        let shown = if shown == '\t' { ' ' } else { shown };
        console::write(tty::OUTPUT, shown.encode_utf8(&mut [0; 4]))?;
    }
}
fn answer(question: &str) -> rt::Result<Option<String>> {
    say(question)?;
    line(&mut Input::text())
}

/// Garde l'ancienne table à côté des fichiers de celui qui la change.
fn backup(r: &Request, fs: &mut Client, frame: &Frame, table: &[u8]) -> rt::Result<()> {
    let folder = match (frame.exported("XDG_CACHE_HOME"), frame.exported("HOME")) {
        (Some(cache), _) => format!("{cache}/crontab"),
        (None, Some(home)) => format!("{home}/.cache/crontab"),
        _ => return warn("Could not find environment variable XDG_CACHE_HOME or HOME to save the backup\n"),
    };
    let mut created = Ok(());
    // Un dossier neuf n'a pas encore de « .cache » : tous ceux qui manquent sont créés.
    for (at, _) in folder.match_indices('/').skip(1).chain([(folder.len(), "")]) {
        created = match fs.at(w::MKDIR_AT, 0, &folder.as_bytes()[..at], 0) {
            Ok(_) | Err(w::EXISTS) => Ok(()),
            Err(code) => Err(code),
        };
    }
    if let Err(code) = created
        && fs.at(w::LOOKUP_AT, 0, folder.as_bytes(), 0).is_err()
    {
        return warn(&format!("{folder}: mkdir: {}\n", reason(code)));
    }
    let path = if r.target().is_empty() { format!("{folder}/crontab.bak") } else { format!("{folder}/crontab.{}.bak", r.user) };
    match write(fs, &path, table) {
        Ok(()) => say(&format!("Backup of {}'s previous crontab saved to {path}\n", r.user)),
        Err(code) => warn(&format!("Failed to write to the backup file: {path}: {}\n", reason(code))),
    }
}

// --- Opérations -----------------------------------------------------------------------

/// Trente et un bits, pour une plage « 6~15 » essayée comme cron la tirera.
fn random() -> u32 {
    let mut b = [0u8; 4];
    rt::call(rt::RANDOM_FILL, b.as_mut_ptr() as u64, 4, 0);
    u32::from_le_bytes(b) >> 1
}
/// Vrai si la table peut être installée. Sinon, sa première faute est affichée.
fn check(bytes: &[u8], file: &str, administrator: bool) -> rt::Result<bool> {
    let verdict = table::verifier(bytes, administrator, &mut random);
    for text in &verdict.avertissements {
        warn(&format!("{}\n", text.trim_end()))?;
    }
    let text = match verdict.erreur {
        None => return Ok(true),
        Some(table::Faute::Ligne(e)) => format!("\"{file}\":{}: {}\n", e.ligne, e.message),
        Some(table::Faute::TropEnvironnements) => {
            format!("There are too many environment variables in the crontab file. Limit: {}\n", table::ENVIRONNEMENTS_MAX)
        }
        Some(table::Faute::TropEntrees) => format!("There are too many entries in the crontab file. Limit: {}\n", table::ENTREES_MAX),
    };
    warn(&text)?;
    Ok(false)
}

fn list(r: &Request, frame: &Frame) -> Outcome<u64> {
    let Some(table) = r.table()? else { return stop(format!("no crontab for {}\n", r.user)) };
    let text = String::from_utf8_lossy(&table);
    let colors = frame.exported("NO_COLOR").is_none();
    for whole in text.split_inclusive('\n') {
        let line = expand(whole.strip_suffix('\n').unwrap_or(whole));
        if colors && line.starts_with('#') {
            styled(4, &line)?;
        } else {
            say(&line)?;
        }
        say("\n")?;
    }
    if colors && !text.is_empty() && !text.ends_with('\n') {
        styled(1, "No end-of-line character at the end of file")?;
        say("\n")?;
    }
    Ok(0)
}
fn styled(color: u64, text: &str) -> rt::Result<()> {
    let safe: String = text.chars().map(|c| if console::safe(c) { c } else { '?' }).collect();
    console::styled(tty::STYLE_COLOR | tty::STYLE_BOLD | color, &safe).or_else(|_| say(&safe))
}
/// Les tabulations d'une table vont à la colonne suivante, tous les huit caractères.
fn expand(line: &str) -> String {
    let mut out = String::new();
    let mut column = 0;
    for c in line.chars() {
        let n = if c == '\t' { 8 - column % 8 } else { 1 };
        (0..n).for_each(|_| out.push(if c == '\t' { ' ' } else { c }));
        column += n;
    }
    out
}

fn delete(r: &Request, fs: &mut Client, frame: &Frame) -> Outcome<u64> {
    if r.confirm && !answer(&format!("crontab: really delete {}'s crontab? ", r.user))?.is_some_and(|a| a.starts_with(['y', 'Y'])) {
        return Ok(0);
    }
    let Some(table) = r.table()? else { return stop(format!("no crontab for {}\n", r.user)) };
    backup(r, fs, frame, &table)?;
    match accounts::delete_table(r.target())? {
        None => Ok(0),
        Some(text) => stop(format!("crontab: {text}\n")),
    }
}

#[derive(PartialEq)]
enum Installed {
    Yes,
    /// Faute dans la table : elle peut être corrigée.
    Syntax,
    No,
}
fn replace(r: &Request, fs: &mut Client, frame: &Frame, bytes: &[u8], file: &str) -> Outcome<Installed> {
    if !check(bytes, file, r.administrator)? {
        warn("Invalid crontab file, can't install.\n")?;
        return Ok(Installed::Syntax);
    }
    if bytes.len() > tty::accounts::TABLE_BYTES {
        warn(&format!("crontab: {file}: larger than {} bytes, the limit of NovaOS\n", tty::accounts::TABLE_BYTES))?;
        return Ok(Installed::No);
    }
    if bytes.contains(&0) {
        warn(&format!("crontab: {file}: contains a NUL byte, refused by NovaOS\n"))?;
        return Ok(Installed::No);
    }
    if let Some(old) = r.table()? {
        backup(r, fs, frame, &old)?;
    }
    if let Some(text) = accounts::install_table(r.target(), bytes)? {
        warn(&format!("crontab: {text}\n"))?;
        return Ok(Installed::No);
    }
    Ok(Installed::Yes)
}

/// Fichier où l'éditeur travaille. Le dossier personnel remplace `/tmp`, qui n'existe pas
/// sur la clé : une table chiffrée le reste pendant sa modification.
fn temporary(fs: &mut Client, frame: &Frame) -> rt::Result<String> {
    let folder = match frame.exported("TMPDIR") {
        Some(folder) => folder,
        None if fs.at(w::LOOKUP_AT, 0, b"/tmp", 0).is_ok() => "/tmp",
        None => frame.exported("HOME").unwrap_or("/"),
    };
    let mut random = [0u8; 6];
    rt::value(rt::call(rt::RANDOM_FILL, random.as_mut_ptr() as u64, 6, 0))?;
    let letters = b"abcdefghijklmnopqrstuvwxyzABCDEF";
    let suffix: String = random.iter().map(|b| char::from(letters[usize::from(b % 32)])).collect();
    Ok(format!("{}/crontab.{suffix}", folder.trim_end_matches('/')))
}
/// Objet, taille et date : change à tout enregistrement, même sans rien modifier.
fn seen(fs: &mut Client, path: &str) -> rt::Result<Vec<u8>> {
    let stat = fs.at(w::LOOKUP_AT, 0, path.as_bytes(), 0)?;
    let p = &stat[w::PAYLOAD..];
    Ok([&p[..8], &p[16..25], &p[37..49]].concat())
}

fn edit(r: &Request, engine: &mut Engine, frame: &Frame, depth: usize) -> Outcome<u64> {
    let table = match r.table()? {
        Some(table) => table,
        None => {
            warn(&format!("no crontab for {} - using an empty one\n", r.user))?;
            Vec::new()
        }
    };
    let path = temporary(engine.files(), frame)?;
    let fault = |code| Stop::Say(format!("{path}: {}\n", reason(code)));
    write(engine.files(), &path, &table).map_err(fault)?;
    let before = seen(engine.files(), &path).map_err(fault)?;
    let editor = ["VISUAL", "EDITOR"].iter().find_map(|name| frame.exported(name).filter(|v| !v.is_empty())).unwrap_or("vi");
    let result = (|| loop {
        let status = engine.script(frame, &format!("{editor} {path}"), depth)?;
        if status != 0 {
            return stop(format!("crontab: \"{editor}\" exited with status {status}\n"));
        }
        let now = seen(engine.files(), &path).map_err(fault)?;
        if now == before {
            warn("crontab: no changes made to crontab\n")?;
            return Ok(true);
        }
        warn("crontab: installing new crontab\n")?;
        let bytes = read(engine.files(), &path).map_err(fault)?;
        match replace(r, engine.files(), frame, &bytes, &path)? {
            Installed::Yes => return Ok(true),
            Installed::No => return Ok(false),
            Installed::Syntax => loop {
                match answer("Do you want to retry the same edit? (Y/N) ")?.unwrap_or_default().chars().next() {
                    Some('y' | 'Y') => break,
                    Some('n' | 'N') => return Ok(false),
                    _ => warn("Enter Y or N\n")?,
                }
            },
        }
    })();
    match result {
        // Comme cronie : le travail refusé reste où il est, et le code est zéro.
        Ok(false) | Err(Stop::Fault(rt::CANCELLED)) => warn(&format!("crontab: edits left in {path}\n"))?,
        _ => {
            engine.files().at(w::UNLINK_AT, 0, path.as_bytes(), 0).map_err(fault)?;
        }
    }
    result.map(|_| 0)
}

/// Le service cron démarre avec le PC. Un second ne peut pas tourner, comme avec cronie.
fn daemon(name: &str, args: &[&str]) -> Outcome<u64> {
    let mut options = Getopt::new(name, "hnfpsiPx:m:cV", args);
    while let Some((letter, _)) = options.next()? {
        match letter {
            'V' => {
                say(VERSION)?;
                return Ok(0);
            }
            'h' | '?' => return stop(format!("Usage:\n {name} [options]\n{DAEMON_OPTIONS}")),
            'x' => {
                return stop(format!("this program was compiled without debugging enabled\nUsage:\n {name} [options]\n{DAEMON_OPTIONS}"));
            }
            _ => (),
        }
    }
    if !matches!(accounts::account()?, Ok((_, true))) {
        return stop(format!("{name}: can't open or create /run/crond.pid: Permission denied\n"));
    }
    stop(format!("{name}: can't lock /run/crond.pid: NovaOS already runs cron, started with the PC\n"))
}
