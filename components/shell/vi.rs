//! Le terminal conserve l'entrée série. L'enfant ne reçoit que le dialogue de sa session.
#[path = "vi_source.rs"]
mod backing;
use super::{capabilities::Grant, paths};
use alloc::{string::String, vec::Vec};
use backing::{Seen, Source};
use super::screen_input::{Input, screen};
use nova_cli::{
    command::Program, console, fileapi::Client, process, protocol as w, runtime as rt, tty,
    vi_wire as wire,
};

#[derive(PartialEq, Eq)]
pub enum Trial {
    Normal,
    Revoke,
    Concurrent,
}

fn publish(
    fs: &mut Client,
    path: &str,
    data: &[u8],
    confirm: Option<&mut Input>,
    revoke: bool,
    mut source: Option<(&str, &mut backing::Pages, usize)>,
    replaced: Option<Seen>,
) -> rt::Result<Option<Seen>> {
    let edit = if replaced.is_none()
        && fs.compose_limit > 0
        && !revoke
        && let Some((_, pages, off)) = source.as_mut()
        && pages.can_compose(*off, data.len(), fs.compose_limit)
    {
        pages.edit(fs, *off, data)?
    } else {
        None
    };
    fs.simple(w::STAGE, 0)?;
    // La destination est sélectionnée en premier : un répertoire ne peut pas devenir une destination implicite de cp.
    let scope = if replaced.is_some() {
        w::SELECT_REPLACE
    } else {
        w::SELECT_NEW
    };
    fs.at(w::STAGE, 0, path.as_bytes(), scope)?;
    if let Some((path, _, _)) = &source {
        fs.at(w::STAGE, 0, path.as_bytes(), w::SELECT_FILE)?;
    }
    let mut grant = Grant::new();
    let result = (|| {
        grant.delegate(fs, w::GROUP, 0, &[])?;
        let mut ports = grant.channels;
        if revoke {
            ports.0 = rt::value(rt::call(rt::IPC_DUP, ports.0, rt::SEND.into(), 0))?;
            if rt::value(rt::call(rt::IPC_REVOKE, grant.channels.0, 0, 0))? != 2 {
                return Err(rt::REFUSED);
            }
        }
        let mut view = Client::scoped_ports(ports);
        if let Some(input) = confirm {
            if !input.consent(path, replaced.is_some())? {
                return Err(rt::DENIED);
            }
        }
        if let Some(q) = edit {
            view.request(q)
                .map_err(|e| if e == rt::REVOKED { wire::CONFLICT } else { e })?;
            return Ok(seen(&mut view));
        }
        let opened = view.simple(w::CREATE_NEW, 1);
        if revoke {
            // Le noyau rend DENIED pour une nouvelle utilisation d'un handle déjà retiré.
            return match opened {
                Err(rt::DENIED | rt::REVOKED) => Err(rt::REVOKED),
                _ => Err(rt::REFUSED),
            };
        }
        let conflict = |e| {
            if replaced.is_some() && matches!(e, rt::REVOKED | w::NOT_FOUND) {
                wire::CONFLICT
            } else {
                e
            }
        };
        let h = w::word(&opened.map_err(conflict)?, 16);
        if data.is_empty() {
            view.sync(h)?;
        }
        for (index, chunk) in data.chunks(w::MAX_WRITE).enumerate() {
            view.write(h, (index * w::MAX_WRITE) as u64, chunk)?;
            view.sync(h)?;
        }
        let mut old = replaced;
        if let Some((_, pages, off)) = source {
            pages.copy_tail(&mut view, h, off, data.len() as u64)?;
            // La copie peut dater la lecture de l'ancien fichier, donc sa révision.
            if old.is_some_and(|o| o.id == pages.seen().id) {
                old = Some(pages.seen());
            }
        }
        view.close(h)?;
        let mut q = w::frame(w::PUBLISH_COPY, view.session, 1);
        if let Some(old) = old {
            w::set(&mut q, 24, old.id);
            w::set(&mut q, 32, old.rev);
        }
        view.request(q).map_err(conflict)?;
        Ok(seen(&mut view))
    })();
    let closed = grant.release(fs);
    result.and_then(|seen| closed.map(|()| seen))
}

/// Identité du fichier publié, avant de rendre la main aux autres clients. Sans
/// réponse, le fichier est enregistré mais l'éditeur ne le connaît plus.
fn seen(view: &mut Client) -> Option<Seen> {
    view.simple(w::STAT, 1).ok().map(|s| Seen::from(&s))
}

impl Input {
    // Le shell est le seul lecteur de l'UART et ne reçoit jamais la réponse par IPC.
    fn consent(&mut self, path: &str, replace: bool) -> rt::Result<bool> {
        self.leave()?;
        console::write(
            tty::OUTPUT,
            if replace {
                "\nnsh : remplacer le fichier existant « "
            } else {
                "\nnsh : créer « "
            },
        )?;
        console::printable(tty::OUTPUT, path)?;
        console::write(tty::OUTPUT, " » ? Saisir OUI puis Entrée : ")?;
        let mut n = 0usize;
        let mut valid = true;
        loop {
            let b = self.key()?;
            if matches!(b, b'\r' | b'\n') {
                break;
            }
            valid &= b"OUI".get(n) == Some(&b);
            n = n.saturating_add(1);
            if n <= 3 && b.is_ascii_graphic() {
                console::write(tty::OUTPUT, core::str::from_utf8(&[b]).unwrap())?;
            }
        }
        console::write(tty::OUTPUT, "\n")?;
        Ok(valid && n == 3)
    }
}

struct Upload {
    name: Vec<u8>,
    text: Vec<u8>,
    name_len: usize,
    text_len: usize,
    suffix: Option<usize>,
}
fn append(to: &mut Vec<u8>, part: &[u8], max: usize) -> rt::Result<()> {
    if part.is_empty() || part.len() > max - to.len() {
        return Err(rt::LIMIT);
    }
    if to.capacity() - to.len() < part.len() {
        let increment = to.len().clamp(128, 65536).min(max - to.len());
        to.try_reserve_exact(part.len().max(increment))
            .or_else(|_| to.try_reserve_exact(part.len()))
            .map_err(|_| rt::NO_MEMORY)?;
    }
    to.extend_from_slice(part);
    Ok(())
}

struct Session<'a> {
    fs: &'a mut Client,
    original: &'a str,
    input: Input,
    measure: bool,
    first_key: bool,
    source: Option<Source>,
    /// Fichier ouvert ou enregistré par cette session, seul remplaçable sans demande.
    known: Option<(String, Seen)>,
    path: &'a str,
    upload: Option<Upload>,
    trial: Trial,
}
impl Session<'_> {
    /// Rend vrai si la suite non lue de l'éditeur vient maintenant du nouveau fichier.
    fn save(&mut self, force: bool) -> rt::Result<bool> {
        let mut upload = self.upload.take().ok_or(rt::BAD_ARGUMENT)?;
        if upload.name.len() != upload.name_len || upload.text.len() != upload.text_len {
            return Err(rt::BAD_ARGUMENT);
        }
        let name = core::str::from_utf8(&upload.name).map_err(|_| rt::BAD_ARGUMENT)?;
        if name.is_empty()
            || !name.chars().all(console::safe)
            || matches!(name.rsplit('/').next(), Some("" | "." | ".."))
        {
            return Err(rt::BAD_ARGUMENT);
        }
        core::str::from_utf8(&upload.text).map_err(|_| rt::BAD_ARGUMENT)?;
        // Comme tout vi, la dernière ligne finit par un saut de ligne : crontab, entre autres,
        // refuse un fichier qui n'en a pas. Une fin non lue par l'éditeur reste comme elle était.
        if upload.suffix.is_none() && upload.text.last().is_some_and(|b| *b != b'\n') {
            upload.text.try_reserve_exact(1).map_err(|_| rt::NO_MEMORY)?;
            upload.text.push(b'\n');
        }
        if let Some(Source::Pages(ref mut p)) = self.source {
            p.check(self.fs, self.path)?;
            // Lire une page peut dater l'accès, donc changer la révision.
            if let Some((_, k)) = &mut self.known
                && k.id == p.seen().id
            {
                *k = p.seen();
            }
        }
        let path = paths::resolve(self.fs, name)?;
        let found = match self.fs.at(w::LOOKUP_AT, 0, path.as_bytes(), 0) {
            Ok(s) if s[w::PAYLOAD + 24] != 1 => return Err(w::IS_DIR),
            Ok(s) => Some(Seen::from(&s)),
            Err(w::NOT_FOUND) => None,
            Err(e) => return Err(e),
        };
        let own = self
            .known
            .as_ref()
            .filter(|(p, k)| *p == path || found.is_some_and(|f| f.id == k.id))
            .map(|(_, k)| *k);
        // Un fichier de la session changé ou retiré par un autre acteur n'est
        // jamais écrasé, même avec `!`.
        if own.is_some() && own != found {
            return Err(wire::CONFLICT);
        }
        if own.is_none() && found.is_some() && !force {
            return Err(w::EXISTS);
        }
        let ask = own.is_none() && (found.is_some() || name != self.original);

        // Injection d'un autre acquittement entre le dernier contrôle et CREATE_NEW.
        if self.trial == Trial::Concurrent {
            self.trial = Trial::Normal;
            publish(self.fs, &path, b"tiers\n", None, false, None, found)?;
        }
        let revoke = self.trial == Trial::Revoke;
        self.trial = Trial::Normal;
        let new = publish(
            self.fs,
            &path,
            &upload.text,
            ask.then_some(&mut self.input),
            revoke,
            match (&mut self.source, upload.suffix) {
                (Some(Source::Pages(p)), Some(off)) => {
                    let off = p.offset(off)?;
                    Some((self.path, p, off))
                }
                (_, None) => None,
                _ => return Err(rt::BAD_ARGUMENT),
            },
            found,
        )?;
        let mut followed = false;
        if let Some(Source::Pages(p)) = &mut self.source
            && found.is_some_and(|f| f.id == p.seen().id)
        {
            match upload.suffix {
                Some(off) => {
                    p.follow(self.fs, self.path, new, off, upload.text.len());
                    followed = true;
                }
                // Tout le texte est déjà dans l'éditeur, qui ne relira rien.
                None => {
                    let _ = self.fs.close(p.handle());
                    self.source = None;
                }
            }
        }
        self.known = new.map(|new| (path, new));
        Ok(followed)
    }
    fn reply(&mut self, op: u8, data: &[u8], out: &mut [u8]) -> rt::Result<usize> {
        match (op, data) {
            (wire::INFO, []) => {
                out[0] = u8::from(self.source.is_some());
                let len = self.source.as_ref().map_or(0, Source::len);
                out[1..9].copy_from_slice(&(len as u64).to_le_bytes());
                Ok(9)
            }
            (wire::VERIFY, []) => {
                if let Some(Source::Pages(p)) = &mut self.source {
                    p.check(self.fs, self.path)?;
                }
                Ok(0)
            }
            (wire::READ, offset) => {
                let at = wire::length(offset)?;
                match self.source.as_mut() {
                    Some(s) => s.read(self.fs, at, out),
                    None if at == 0 => Ok(0),
                    None => Err(rt::BAD_ARGUMENT),
                }
            }
            (wire::VIEW, [refresh @ 0..=1]) => {
                if self.measure && core::mem::take(&mut self.first_key) {
                    console::edit(2)?;
                }
                let fresh = !self.input.active;
                let (rows, cols) = self.input.geometry(*refresh == 1)?;
                out[..2].copy_from_slice(&rows.to_le_bytes());
                out[2..4].copy_from_slice(&cols.to_le_bytes());
                out[4] = u8::from(fresh);
                Ok(5)
            }
            (wire::LOCATE, [r0, r1, c0, c1]) if self.input.active => {
                let r = u16::from_le_bytes([*r0, *r1]);
                let c = u16::from_le_bytes([*c0, *c1]);
                let (rows, cols) = self.input.size.ok_or(rt::BAD_ARGUMENT)?;
                if r == 0 || r > rows || c == 0 || c > cols {
                    return Err(rt::BAD_ARGUMENT);
                }
                screen(tty::POSITION, (u64::from(r) << 16) | u64::from(c))?;
                Ok(0)
            }
            (wire::CLEAR_TAIL, []) if self.input.active => {
                screen(tty::ERASE_EOL, 0)?;
                Ok(0)
            }
            (wire::KEY, [1]) => {
                if let Some(b) = self.input.event()? {
                    out[0] = b;
                    Ok(1)
                } else {
                    Ok(0)
                }
            }
            (wire::KEY, []) => {
                out[0] = self.input.key()?;
                Ok(1)
            }
            (wire::FEATURES, []) => {
                out[0] = 1;
                Ok(1)
            }
            (wire::PATCH_PREFIX, data) if data.len() >= 4 => {
                let u = self.upload.as_mut().ok_or(rt::BAD_ARGUMENT)?;
                let offset = u
                    .suffix
                    .filter(|n| *n > 0 && *n <= wire::PAGE)
                    .ok_or(rt::BAD_ARGUMENT)?;
                let start = usize::from(u16::from_le_bytes([data[0], data[1]]));
                let end = usize::from(u16::from_le_bytes([data[2], data[3]]));
                if !u.text.is_empty()
                    || start > end
                    || end > offset
                    || u.text_len != offset - (end - start) + data.len() - 4
                {
                    return Err(rt::BAD_ARGUMENT);
                }
                let src = self.source.as_mut().ok_or(rt::BAD_ARGUMENT)?;
                let mut old = Vec::new();
                old.try_reserve_exact(offset).map_err(|_| rt::NO_MEMORY)?;
                old.resize(offset, 0);
                if src.read(self.fs, 0, &mut old)? != offset {
                    return Err(rt::REVOKED);
                }
                u.text
                    .try_reserve_exact(u.text_len)
                    .map_err(|_| rt::NO_MEMORY)?;
                u.text.extend_from_slice(&old[..start]);
                u.text.extend_from_slice(&data[4..]);
                u.text.extend_from_slice(&old[end..]);
                Ok(0)
            }
            (wire::BEGIN, sizes) if matches!(sizes.len(), 10 | 18) => {
                self.upload = None;
                let name_len = usize::from(u16::from_le_bytes([sizes[0], sizes[1]]));
                let text_len = wire::length(&sizes[2..10])?;
                let suffix = if sizes.len() == 18 {
                    let off = wire::length(&sizes[10..])?;
                    match &self.source {
                        Some(src @ Source::Pages(_)) if off < src.len() => Some(off),
                        _ => return Err(rt::BAD_ARGUMENT),
                    }
                } else {
                    None
                };
                if name_len == 0 || name_len > w::PATH_MAX {
                    return Err(rt::BAD_ARGUMENT);
                }
                let name = Vec::new();
                let text = Vec::new();
                self.upload = Some(Upload {
                    name,
                    text,
                    name_len,
                    text_len,
                    suffix,
                });
                Ok(0)
            }
            (wire::NAME | wire::TEXT, part) => {
                let state = self.upload.as_mut().ok_or(rt::BAD_ARGUMENT)?;
                if op == wire::NAME && state.text.is_empty() {
                    append(&mut state.name, part, state.name_len)?
                } else if op == wire::TEXT && state.name.len() == state.name_len {
                    append(&mut state.text, part, state.text_len)?
                } else {
                    return Err(rt::BAD_ARGUMENT);
                }
                Ok(0)
            }
            (wire::SAVE, flag @ ([] | [1])) => {
                if self.measure {
                    self.input.leave()?;
                    console::edit(2)?;
                }
                let followed = self.save(!flag.is_empty())?;
                out[0] = 1;
                Ok(usize::from(followed))
            }
            (wire::FIN, []) => self.input.leave().map(|_| 0),
            _ => Err(rt::BAD_ARGUMENT),
        }
    }
    fn serve(&mut self, channels: (u64, u64)) -> rt::Result<()> {
        let mut last = 0;
        loop {
            let request = rt::receive_for(channels.0, 15000)?;
            if request.kind != 1 || !(1..=128).contains(&request.len) || request.tag != last + 1 {
                return Err(rt::BAD_ARGUMENT);
            }
            last = request.tag;
            let op = request.payload[0];
            let data = &request.payload[1..request.len as usize];
            let mut frame = [0; 128];
            let n = match self.reply(op, data, &mut frame[1..]) {
                Ok(n) => n,
                Err(e) => {
                    self.upload = None;
                    frame[0] = e as u8;
                    0
                }
            };
            rt::send_for(channels.1, last, &frame[..1 + n], 15000)?;
            if op == wire::FIN && data.is_empty() {
                return Ok(());
            }
        }
    }
}
pub fn run(
    fs: &mut Client,
    name: &str,
    args: &[String],
    test: bool,
    trial: Trial,
) -> rt::Result<u64> {
    if !name.chars().all(console::safe) {
        return Err(rt::BAD_ARGUMENT);
    }
    let path = paths::resolve(fs, name)?;
    let (source, known) = match Source::open(fs, &path) {
        Ok((s, seen)) => (Some(s), Some((path.clone(), seen))),
        Err(w::NOT_FOUND) => {
            let (parent, leaf) = path.rsplit_once('/').unwrap_or((".", &path));
            if leaf.is_empty() || matches!(leaf, "." | "..") {
                return Err(rt::BAD_ARGUMENT);
            }
            let parent = if parent.is_empty() { "/" } else { parent };
            let h = fs.directory(0, parent.as_bytes(), w::TRAVERSE)?;
            fs.simple(w::DIR_CLOSE, h)?;
            (None, None)
        }
        Err(e) => return Err(e),
    };
    let mut ports = Grant::new();
    let mut child = None;
    let mut session = Session {
        fs,
        original: name,
        path: &path,
        input: Input::default(),
        first_key: true,
        measure: test,
        source,
        known,
        upload: None,
        trial,
    };
    let result = (|| {
        ports.channels.0 = rt::value(rt::call(rt::IPC_CREATE, 0, 0, 0))?;
        ports.channels.1 = rt::value(rt::call(rt::IPC_CREATE, 0, 0, 0))?;
        child = Some(process::spawn(Program::Vi, args, ports.channels, 0)?);
        session.serve(ports.channels)
    })();
    let Session { fs, source, .. } = session;
    let closed = match source {
        Some(Source::Pages(p)) => fs.close(p.handle()),
        _ => Ok(()),
    };
    let released = ports.release(fs).and(closed);
    let Some(child) = child else {
        result?;
        return Err(rt::REFUSED);
    };
    let (fault, status) = process::wait(child)?;
    if test {
        console::write(
            tty::OUTPUT,
            &alloc::format!(
                "[statut {} {}]\n",
                if fault { "faute" } else { "sortie" },
                status
            ),
        )?;
    }
    if fault {
        return Ok(128);
    }
    result.and(released)?;
    Ok(status)
}
