//! Tâches planifiées d'un PC, côté nsh : exécuter une ligne de crontab, garder la clé
//! ouverte pendant que les tâches passent, ou les laisser finir avant de fermer la session.
//! Le noyau choisit la tâche et son compte. nsh ne fait que lire ce qu'il doit exécuter.
use super::{accounts, builtins, error_text, history::History, parser, script};
use alloc::{string::String, vec, vec::Vec};
use nova_cli::{console, documentation::Language, fileapi::Client, protocol as w, runtime as rt, tty};

fn ask(address: u64, bytes: usize) -> rt::Result<u64> {
    rt::value(rt::call(tty::CONSOLE, tty::TASK.into(), address, bytes as u64))
}

/// Garde la clé ouverte jusqu'à la dernière tâche, ou jusqu'à ce que quelqu'un tape.
pub fn watch() -> rt::Result<()> {
    ask(tty::TASK_WATCH, 0).map(|_| ())
}

/// Avant de fermer une session : la tâche en cours finit, dans une limite, et aucune autre
/// ne commence. Une session dont les fichiers sont en mémoire n'en a pas.
pub fn finish() -> rt::Result<()> {
    match ask(tty::TASK_FINISH, 0) {
        Err(rt::DENIED) => Ok(()),
        result => result.map(|_| ()),
    }
}

struct Task {
    who: String,
    environment: Vec<u8>,
    command: Vec<u8>,
}

fn read() -> rt::Result<Task> {
    let mut b = vec![0u8; tty::TASK_BYTES];
    let n = ask(b.as_mut_ptr() as u64, b.len())? as usize;
    let mut rest = b.get(..n).ok_or(rt::BAD_ARGUMENT)?;
    let mut take = |n: usize| {
        let (head, tail) = rest.split_at_checked(n).ok_or(rt::BAD_ARGUMENT)?;
        rest = tail;
        Ok::<_, u64>(head)
    };
    let mut sizes = [0; 3];
    for size in &mut sizes {
        *size = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
    }
    let who = core::str::from_utf8(take(sizes[0])?).map_err(|_| rt::BAD_ARGUMENT)?.into();
    Ok(Task { who, environment: take(sizes[1])?.into(), command: take(sizes[2])?.into() })
}

/// Exécute la tâche du moment et rend son code. Rien n'est lu au clavier.
pub fn run(fs: &mut Client) -> rt::Result<u64> {
    let task = read()?;
    match fs.mount() {
        Err(w::NOT_FOUND) => return Ok(tty::TASK_NO_HOME),
        r => r?,
    }
    let mut frame = script::Frame::default();
    for value in task.environment.split(|b| *b == 0) {
        // Un nom que nsh ne sait pas lire, ou un texte illisible, ne sert à aucune commande.
        if let Some((name, value)) = core::str::from_utf8(value).ok().and_then(|v| v.split_once('=')) {
            match frame.set(name, value, true) {
                Err(rt::BAD_ARGUMENT) => (),
                r => r?,
            }
        }
    }
    let user = task.who.split('\t').next().unwrap_or("");
    // Le service de fichiers a déjà placé la tâche dans le dossier de son compte.
    let own = alloc::format!("/home/{user}");
    let home = String::from(frame.value("HOME").unwrap_or("/"));
    if home != own && (!home.starts_with('/') || builtins::cd(fs, core::slice::from_ref(&home)).is_err()) {
        return Ok(tty::TASK_NO_HOME);
    }
    accounts::attested(task.who);
    let history = History::configured()?;
    let result = (|| {
        let source = core::str::from_utf8(&task.command).map_err(|_| rt::BAD_ARGUMENT)?;
        let program = parser::parse(source).map_err(|e| e.status())?;
        script::Engine::new(fs, false, &history)?.list(&mut frame, &program, 0, 0)
    })();
    let status = match result {
        Ok(script::Flow::Status(n) | script::Flow::Exit(n) | script::Flow::Return(n)) => n,
        Ok(_) => 0,
        Err(code) => {
            console::write(tty::ERROR, &error_text(Language::French, code, true))?;
            code
        }
    };
    fs.close(0)?;
    Ok(status)
}
