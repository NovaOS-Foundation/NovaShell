//! La lecture différée reste attachée à l'objet ouvert, jamais à un chemin rouvert.
use alloc::{string::String, vec::Vec};
use nova_cli::{fileapi::Client, protocol as w, runtime as rt, vi_wire as wire};

/// Objet, révision et taille d'un fichier au dernier passage de l'éditeur.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub id: u64,
    pub rev: u64,
    pub len: u64,
}
impl Seen {
    pub fn from(stat: &w::Frame) -> Self {
        Self {
            id: w::word(stat, w::PAYLOAD),
            rev: w::word(stat, w::PAYLOAD + 8),
            len: w::word(stat, w::PAYLOAD + 16),
        }
    }
}

pub enum Source {
    Snapshot(String),
    Pages(Pages),
}
pub struct Pages {
    h: u64,
    id: u64,
    rev: u64,
    len: usize,
    /// Écart entre les offsets de l'éditeur, fixés à l'ouverture, et ceux du
    /// fichier depuis qu'il a été remplacé. Rien n'est relisible avant `floor`.
    shift: isize,
    floor: usize,
    start: Option<usize>,
    bytes: Vec<u8>,
    conflict: bool,
}
impl Source {
    pub fn open(fs: &mut Client, path: &str) -> rt::Result<(Self, Seen)> {
        let stat = fs.at(w::LOOKUP_AT, 0, path.as_bytes(), 0)?;
        let len = usize::try_from(w::word(&stat, w::PAYLOAD + 16)).map_err(|_| rt::LIMIT)?;
        if stat[w::PAYLOAD + 24] != 1 {
            return Err(w::IS_DIR);
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(w::READ_WINDOW)
            .map_err(|_| rt::NO_MEMORY)?;
        let h = fs.open_at(0, path.as_bytes(), w::READABLE)?;
        let mut p = Pages {
            h,
            id: w::word(&stat, w::PAYLOAD),
            rev: w::word(&stat, w::PAYLOAD + 8),
            len,
            shift: 0,
            floor: 0,
            start: None,
            bytes,
            conflict: false,
        };
        // Chaque fenêtre est liée à la révision précédente : le texte complet
        // d'un petit fichier est exactement celui de la révision retenue.
        let text = p.check(fs, path).and_then(|()| p.eager(fs));
        let seen = p.seen();
        match text {
            Ok(None) => Ok((Self::Pages(p), seen)),
            text => {
                fs.close(h)?;
                Ok((Self::Snapshot(text?.unwrap_or_default()), seen))
            }
        }
    }
    pub fn len(&self) -> usize {
        match self {
            Self::Snapshot(s) => s.len(),
            Self::Pages(p) => p.len.saturating_add_signed(-p.shift),
        }
    }
    pub fn read(&mut self, fs: &mut Client, at: usize, out: &mut [u8]) -> rt::Result<usize> {
        let tail = match self {
            Self::Snapshot(s) => s.as_bytes().get(at..).ok_or(rt::BAD_ARGUMENT)?,
            Self::Pages(p) => p.slice(fs, p.offset(at)?)?,
        };
        let n = tail.len().min(out.len());
        out[..n].copy_from_slice(&tail[..n]);
        Ok(n)
    }
}
impl Pages {
    pub fn seen(&self) -> Seen {
        Seen {
            id: self.id,
            rev: self.rev,
            len: self.len as u64,
        }
    }
    fn eager(&mut self, fs: &mut Client) -> rt::Result<Option<String>> {
        if self.len > wire::EAGER {
            return Ok(None);
        }
        let mut text = Vec::new();
        text.try_reserve_exact(self.len)
            .map_err(|_| rt::NO_MEMORY)?;
        while text.len() < self.len {
            text.extend_from_slice(self.slice(fs, text.len())?);
        }
        String::from_utf8(text)
            .map(Some)
            .map_err(|_| rt::BAD_ARGUMENT)
    }
    /// Offset de l'éditeur vers offset du fichier actuel.
    pub fn offset(&self, at: usize) -> rt::Result<usize> {
        if at < self.floor {
            return Err(rt::BAD_ARGUMENT);
        }
        at.checked_add_signed(self.shift).ok_or(rt::BAD_ARGUMENT)
    }
    /// Suivre le fichier qui vient de remplacer cette source. La suite non lue
    /// commençait à `off` dans l'éditeur et à `head` dans le nouveau fichier.
    /// L'enregistrement a réussi : un échec ici ne ferme que la suite.
    pub fn follow(
        &mut self,
        fs: &mut Client,
        path: &str,
        new: Option<Seen>,
        off: usize,
        head: usize,
    ) {
        self.start = None;
        self.conflict = true;
        let Some(new) = new else { return };
        let Ok(h) = fs.open_at(0, path.as_bytes(), w::READABLE) else {
            return;
        };
        let old = core::mem::replace(&mut self.h, h);
        let _ = fs.close(old);
        (self.id, self.rev, self.len) = (new.id, new.rev, new.len as usize);
        (self.shift, self.floor) = (head as isize - off as isize, off);
        self.conflict = false;
        let _ = self.check(fs, path);
    }
    pub fn can_compose(&self, original: usize, replacement: usize, credit: usize) -> bool {
        self.len <= credit
            && self
                .len
                .checked_sub(original)
                .and_then(|n| n.checked_add(replacement))
                .is_some_and(|n| n <= credit)
    }
    /// Compact splice over the already read, revision-bound first window.
    pub fn edit(
        &mut self,
        fs: &mut Client,
        offset: usize,
        data: &[u8],
    ) -> rt::Result<Option<w::Frame>> {
        if offset > w::READ_WINDOW || self.conflict {
            return Ok(None);
        }
        self.slice(fs, 0)?;
        let Some(old) = self.bytes.get(..offset) else {
            return Ok(None);
        };
        let (prefix, end, changed) = wire::splice(old, data);
        if changed.len() > 128 - w::EDIT_BODY {
            return Ok(None);
        }
        let mut q = w::frame(w::PUBLISH_TEXT, 1, 1);
        for (at, val) in [
            (24, self.id),
            (32, self.rev),
            (40, self.len as u64),
            (48, prefix as u64),
            (56, end as u64),
        ] {
            w::set(&mut q, at, val);
        }
        w::size(&mut q, changed.len());
        q[w::EDIT_BODY..w::EDIT_BODY + changed.len()].copy_from_slice(changed);
        Ok(Some(q))
    }
    pub fn handle(&self) -> u64 {
        self.h
    }
    pub fn check(&mut self, fs: &mut Client, path: &str) -> rt::Result<()> {
        if self.conflict {
            return Err(wire::CONFLICT);
        }
        match fs.at(w::LOOKUP_AT, 0, path.as_bytes(), 0) {
            Ok(s) if Seen::from(&s) == self.seen() => Ok(()),
            Ok(_) | Err(w::NOT_FOUND | rt::REVOKED) => {
                self.conflict = true;
                Err(wire::CONFLICT)
            }
            Err(e) => Err(e),
        }
    }
    fn slice(&mut self, fs: &mut Client, at: usize) -> rt::Result<&[u8]> {
        if self.conflict {
            return Err(wire::CONFLICT);
        }
        if at > self.len {
            return Err(rt::BAD_ARGUMENT);
        }
        if at == self.len {
            return Ok(&[]);
        }
        let start = at / w::READ_WINDOW * w::READ_WINDOW;
        if self.start != Some(start) {
            self.start = None;
            self.bytes.resize((self.len - start).min(w::READ_WINDOW), 0);
            match fs.read_version(self.h, start as u64, &mut self.bytes, self.rev) {
                Ok(rev) => self.rev = rev,
                Err(rt::REVOKED | w::NOT_FOUND) => {
                    self.conflict = true;
                    return Err(wire::CONFLICT);
                }
                Err(e) => return Err(e),
            }
            self.start = Some(start);
        }
        Ok(&self.bytes[at - start..])
    }
}

impl Pages {
    /// Slot 2 : source en lecture seule. Le groupe conserve exclusivement la main
    /// jusqu'à la publication ou à l'abandon de la candidate du slot 1.
    pub fn copy_tail(
        &mut self,
        view: &mut Client,
        dest: u64,
        mut pos: usize,
        mut dst: u64,
    ) -> rt::Result<()> {
        let stat = view.simple(w::STAT, 2)?;
        if Seen::from(&stat) != self.seen() {
            self.conflict = true;
            return Err(wire::CONFLICT);
        }
        if pos > self.len {
            return Err(rt::BAD_ARGUMENT);
        }
        self.start = None;
        while pos < self.len {
            // Terminer les lots intermédiaires à une frontière de page cible.
            // Une insertion d’un octet ne doit pas faire relire et republier
            // la même page de bord à chaque transaction suivante.
            let remaining = self.len - pos;
            let n = if remaining <= w::MAX_WRITE {
                remaining
            } else {
                w::MAX_WRITE - (dst % w::READ_WINDOW as u64) as usize
            };
            let mut q = w::frame(w::COPY_RANGE, view.session, dest);
            q[2] = w::TEXT_RANGE;
            w::set(&mut q, 24, pos as u64);
            w::set(&mut q, 32, dst);
            w::set(&mut q, 40, self.rev);
            w::set(&mut q, 48, n as u64);
            let a = match view.request(q) {
                Err(rt::REVOKED | w::NOT_FOUND) => {
                    self.conflict = true;
                    return Err(wire::CONFLICT);
                }
                r => r?,
            };
            let copied = usize::try_from(w::word(&a, 24)).map_err(|_| rt::BAD_ARGUMENT)?;
            if copied == 0 || copied > n {
                return Err(rt::BAD_ARGUMENT);
            }
            self.rev = w::word(&a, 32);
            pos += copied;
            dst = dst.checked_add(copied as u64).ok_or(rt::LIMIT)?;
        }
        Ok(())
    }
}
