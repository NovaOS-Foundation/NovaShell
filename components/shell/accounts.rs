//! Commandes de comptes. nsh porte la demande au service des comptes et en affiche la réponse.
//! Il ne voit aucun mot de passe : le noyau les fait saisir.
use alloc::{format, string::String, vec::Vec};
use nova_cli::{console, runtime as rt, tty};
use tty::accounts as w;

pub const COMMANDS: [&str; 17] = [
    "whoami", "id", "groups", "users", "useradd", "userdel", "usermod", "passwd", "groupadd", "groupdel", "login", "lock", "audit", "fido", "totp", "piv", "usb",
];

/// Réponse du service : état, nombre joint et texte.
struct Reply {
    state: u8,
    number: u32,
    text: String,
}

/// Compte d'une tâche planifiée, donné par le noyau : elle n'a pas accès au service.
static TASK: spin::Mutex<Option<String>> = spin::Mutex::new(None);
pub fn attested(who: String) {
    *TASK.lock() = Some(who);
}

fn request(op: u8, fields: &[&str]) -> rt::Result<Reply> {
    if let Some(who) = TASK.lock().as_ref()
        && (op == w::WHO || op == w::ID && fields == [who.split('\t').next().unwrap_or("")])
    {
        return Ok(Reply { state: w::OK, number: 0, text: who.clone() });
    }
    let (state, number, text) = exchange(op, fields, &[])?;
    Ok(Reply { state, number, text: String::from_utf8(text).map_err(|_| rt::BAD_ARGUMENT)? })
}

/// Demande et réponse telles quelles : `data` suit les champs, sans longueur.
fn exchange(op: u8, fields: &[&str], data: &[u8]) -> rt::Result<(u8, u32, Vec<u8>)> {
    let mut b = Vec::new();
    b.try_reserve_exact(tty::ACCOUNT_BYTES).map_err(|_| rt::NO_MEMORY)?;
    b.push(op);
    for field in fields {
        b.push(u8::try_from(field.len()).map_err(|_| rt::BAD_ARGUMENT)?);
        b.extend(field.as_bytes());
    }
    b.extend(data);
    let n = b.len();
    if n > tty::ACCOUNT_BYTES {
        return Err(rt::LIMIT);
    }
    b.resize(tty::ACCOUNT_BYTES, 0);
    let n = rt::value(rt::call(tty::CONSOLE, tty::ACCOUNTS.into(), b.as_mut_ptr() as u64, n as u64))? as usize;
    let b = b.get(..n).filter(|b| b.len() >= w::HEADER).ok_or(rt::BAD_ARGUMENT)?;
    Ok((b[0], u32::from_le_bytes(b[1..w::HEADER].try_into().unwrap()), b[w::HEADER..].to_vec()))
}

/// Table crontab d'un compte, vide pour le sien. `None` : il n'en a pas.
pub fn table(user: &str) -> rt::Result<Result<Option<Vec<u8>>, String>> {
    let mut table = Vec::new();
    loop {
        let (state, total, part) = exchange(w::TABLE_READ, &[user], &(table.len() as u32).to_le_bytes())?;
        match state {
            w::OK => (),
            w::NO_TABLE => return Ok(Ok(None)),
            _ => return Ok(Err(refusal(state, total))),
        }
        table.extend(&part);
        if table.len() >= total as usize {
            return Ok(Ok(Some(table)));
        }
        if part.is_empty() {
            return Err(rt::BAD_ARGUMENT);
        }
    }
}
/// Remplace la table. Rend la raison d'un refus.
pub fn install_table(user: &str, table: &[u8]) -> rt::Result<Option<String>> {
    let step = tty::ACCOUNT_BYTES - 64;
    let mut at = 0;
    loop {
        let part = &table[at..table.len().min(at + step)];
        let mut data = Vec::with_capacity(8 + part.len());
        data.extend((table.len() as u32).to_le_bytes());
        data.extend((at as u32).to_le_bytes());
        data.extend(part);
        let (state, number, _) = exchange(w::TABLE_WRITE, &[user], &data)?;
        if state != w::OK {
            return Ok(Some(refusal(state, number)));
        }
        at += part.len();
        if at == table.len() {
            return Ok(None);
        }
    }
}
pub fn delete_table(user: &str) -> rt::Result<Option<String>> {
    let (state, number, _) = exchange(w::TABLE_DELETE, &[user], &[])?;
    Ok((state != w::OK).then(|| refusal(state, number)))
}
/// Vrai si ce compte existe. Sinon, la raison.
pub fn exists(user: &str) -> rt::Result<Result<bool, String>> {
    let reply = request(w::ID, &[user])?;
    Ok(match reply.state {
        w::OK => Ok(true),
        w::MISSING | w::INVALID => Ok(false),
        _ => Err(explain(&reply)),
    })
}
/// Compte connecté et droit d'administration, ou la raison de son absence.
pub fn account() -> rt::Result<Result<(String, bool), String>> {
    let reply = request(w::WHO, &[])?;
    if reply.state != w::OK {
        return Ok(Err(explain(&reply)));
    }
    let mut fields = reply.text.trim_end().split('\t');
    Ok(Ok((String::from(fields.next().unwrap_or("")), fields.next() == Some("1"))))
}

/// Compte connecté et droit d'administration. Rien hors d'un PC, ou sans compte.
pub fn who() -> Option<(String, bool)> {
    let reply = request(w::WHO, &[]).ok().filter(|r| r.state == w::OK)?;
    let mut fields = reply.text.trim_end().split('\t');
    Some((String::from(fields.next()?), fields.next()? == "1"))
}

/// Nom du compte connecté, ou rien. Une erreur ne dit rien du compte.
pub fn connected() -> rt::Result<Option<String>> {
    let reply = request(w::WHO, &[])?;
    Ok((reply.state == w::OK).then(|| String::from(reply.text.split('\t').next().unwrap_or(""))))
}

/// Identifiant d'un compte, ou la raison d'un refus.
pub fn reference(user: &str) -> rt::Result<Result<[u8; 16], String>> {
    let reply = request(w::REFERENCE, &[user])?;
    if reply.state != w::OK {
        return Ok(Err(explain(&reply)));
    }
    u128::from_str_radix(reply.text.trim_end(), 16).map(|id| Ok(id.to_be_bytes())).map_err(|_| rt::BAD_ARGUMENT)
}

fn explain(reply: &Reply) -> String {
    refusal(reply.state, reply.number)
}
fn refusal(state: u8, number: u32) -> String {
    String::from(match state {
        w::FORBIDDEN => "réservé à un administrateur",
        w::FAILED => "nom ou mot de passe faux",
        w::WAIT => return format!("trop d'essais, attends {number} s"),
        w::INVALID => "nom refusé : minuscules, chiffres et « - », 32 caractères au plus",
        w::EXISTS => "existe déjà",
        w::MISSING => "compte ou groupe introuvable",
        w::IN_USE => "impossible : dernier administrateur, ou groupe principal d'un compte",
        w::FULL => "plus de place pour un compte ou un groupe",
        w::NO_MEMORY => "mémoire insuffisante",
        w::NO_KEY => "clé des comptes fermée : branche la clé de démarrage, puis Ctrl+O",
        w::UNREADABLE => "comptes illisibles sur la clé, rien n'est ouvert",
        w::UNCERTAIN => "écriture non confirmée par la clé : rebranche-la, puis Ctrl+O, puis login",
        w::EMPTY => "aucun compte : crée le premier avec « useradd nom »",
        w::CANCELLED => "abandonné",
        w::MISMATCH => "les deux mots de passe diffèrent",
        w::CONNECTED => "un compte est déjà connecté : « logout » d'abord",
        w::NOBODY => "personne n'est connecté : « login nom »",
        w::PASSWORD_LENGTH => "mot de passe refusé : de 8 à 128 caractères",
        w::NO_TABLE => "aucune table crontab",
        w::NO_SECURITY_KEY => "aucune clé de sécurité de ce nom, ou ce compte n'en a pas",
        w::KEY_GONE => "clé de sécurité retirée, ou pas touchée à temps",
        w::KEY_UNSUITABLE => "cette clé ne convient pas : il lui faut FIDO2 et « hmac-secret », sans code à chaque usage",
        w::KEY_PIN => "cette clé demande son code PIN, que NovaOS ne sait pas encore saisir",
        w::KEY_KNOWN => "cette clé est déjà inscrite",
        w::KEY_UNKNOWN => "cette clé n'est pas inscrite pour ce compte",
        w::REQUIRED => "un administrateur exige cette méthode : elle ne peut pas être retirée",
        w::NO_TOTP => "ce compte n'utilise pas de codes à 6 chiffres",
        w::NO_CLOCK => "l'heure du PC est inconnue : règle-la avant d'utiliser des codes à 6 chiffres",
        w::PIN_FALSE => "code PIN faux",
        w::PIN_BLOCKED => "code PIN bloqué : débloque la clé avec son code PUK, sur un autre ordinateur",
        w::CARD_MANAGED => "la carte à puce de cette clé est déjà gérée ailleurs : NovaOS n'y crée pas de clé",
        w::CARD_UNSUITABLE => "cette clé ne convient pas : il lui faut une carte à puce PIV, sa clé P-256 en 9D et un code PIN",
        w::KEY_FALSE => "réponse de la clé refusée : elle ne prouve rien",
        _ => "réponse inconnue du service des comptes",
    })
}

fn say(text: &str) -> rt::Result<()> {
    console::printable(tty::OUTPUT, text)
}
fn fail(text: &str) -> rt::Result<u64> {
    console::write(tty::ERROR, &format!("{text}\n"))?;
    Ok(1)
}

/// Demande sans texte en retour : la phrase dit ce qui est fait.
fn act(op: u8, fields: &[&str], done: &str) -> rt::Result<u64> {
    let reply = request(op, fields)?;
    if reply.state != w::OK {
        return fail(&explain(&reply));
    }
    if !done.is_empty() {
        say(&format!("{done}\n"))?;
    }
    Ok(0)
}

/// Un administrateur retire la seconde preuve d'un compte qui l'a perdue.
fn free(user: &str) -> rt::Result<u64> {
    act(w::KEY_FREE, &[user], &format!(
        "{user} n'a plus ni clé de sécurité, ni codes à 6 chiffres.\n\
         S'il avait une clé, ses fichiers chiffrés demandent toujours son mot de passe et son code de secours."
    ))
}

/// Méthodes de connexion qu'un administrateur peut exiger.
const METHODS: [&str; 3] = ["yubikey", "totp", "piv"];

/// Nom, « 1 » pour un administrateur, et méthode exigée, dans n'importe quel ordre.
fn new_account<'a>(args: &[&'a str]) -> Option<(&'a str, &'static str, &'a str)> {
    let (mut user, mut admin, mut method) = (None, "", "");
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match *arg {
            "-a" => admin = "1",
            "--force" if method.is_empty() => method = args.next().filter(|m| METHODS.contains(m))?,
            arg if !arg.starts_with('-') && user.is_none() => user = Some(arg),
            _ => return None,
        }
    }
    Some((user?, admin, method))
}

/// Nouveau compte. Le premier est déjà connecté ; un autre choisira son mot de passe.
fn add(user: &str, fields: &[&str], done: &str) -> rt::Result<u64> {
    let status = act(w::ADD, fields, done)?;
    if status == 0 && connected()?.as_deref() != Some(user) {
        say(&format!("Son mot de passe est provisoire : {user} choisira le sien à sa première connexion.\n"))?;
    }
    Ok(status)
}

/// Durée des accords donnés aux programmes, en minutes.
pub fn duration(minutes: Option<&str>) -> rt::Result<u64> {
    let default = format!("{}", w::DURATION_DEFAULT);
    let minutes = minutes.map(|m| if m == "default" { &default } else { m });
    let reply = request(w::DURATION, minutes.as_slice())?;
    match reply.state {
        w::OK => {
            let n = minutes.map_or(reply.number, |m| m.parse().unwrap_or(0));
            say(&if n == 0 {
                String::from("Un programme demande ton accord à chaque lancement.\n")
            } else {
                format!("« [2] » vaut accord pour {n} minute{}, à un programme et pour une donnée.\n", if n == 1 { "" } else { "s" })
            })?;
            Ok(0)
        }
        w::INVALID => fail("durée refusée : de 0 à 60 minutes, ou « default »"),
        _ => fail(&explain(&reply)),
    }
}

/// Accord pour la demande que le service de fichiers vient de poser. Rien, ou la
/// raison d'un refus.
pub fn authorize() -> rt::Result<Option<String>> {
    let reply = request(w::AUTHORIZE, &[])?;
    Ok((reply.state != w::OK).then(|| explain(&reply)))
}

/// Clés de sécurité ou cartes PIV du compte connecté.
fn keys(op: u8) -> rt::Result<u64> {
    let reply = request(op, &[])?;
    if reply.state != w::OK {
        return fail(&explain(&reply));
    }
    if reply.number == 0 {
        say(if op == w::CARDS {
            "Aucune carte PIV. « piv --add nom » en inscrit une.\n"
        } else {
            "Aucune clé de sécurité. « fido --add nom » en inscrit une.\n"
        })?;
        return Ok(0);
    }
    say(&reply.text)?;
    if reply.number == 1 {
        say(if op == w::CARDS {
            "Une seule carte : inscris-en une seconde, et garde-la ailleurs.\n"
        } else {
            "Une seule clé : inscris-en une seconde, et garde-la ailleurs.\n"
        })?;
    }
    Ok(0)
}

/// Toutes les lignes, demandées par morceaux.
fn lines(op: u8, mut show: impl FnMut(&[&str]) -> rt::Result<()>) -> rt::Result<u64> {
    let mut seen = 0;
    loop {
        let reply = request(op, &[&format!("{seen}")])?;
        if reply.state != w::OK {
            return fail(&explain(&reply));
        }
        let before = seen;
        for line in reply.text.lines() {
            show(&line.split('\t').collect::<Vec<_>>())?;
            seen += 1;
        }
        if seen >= reply.number || seen == before {
            return Ok(0);
        }
    }
}

fn identity(name: &str, args: &[&str]) -> rt::Result<u64> {
    let reply = match args {
        [] => request(w::WHO, &[])?,
        [user] if name != "whoami" => request(w::ID, &[user])?,
        _ => return Err(rt::BAD_ARGUMENT),
    };
    if name == "whoami" && matches!(reply.state, w::NOBODY | w::NO_KEY | w::EMPTY) {
        say("anonyme\n")?;
        return fail(&explain(&reply));
    }
    if reply.state != w::OK {
        return fail(&explain(&reply));
    }
    let fields: Vec<_> = reply.text.trim_end().split('\t').collect();
    let [user, admin, groups] = fields[..] else { return Err(rt::BAD_ARGUMENT) };
    let groups = groups.replace(',', " ");
    match name {
        "whoami" => say(&format!("{user}\n"))?,
        "groups" => say(&format!("{groups}\n"))?,
        _ => say(&format!("compte={user} administrateur={} groupes={groups}\n", if admin == "1" { "oui" } else { "non" }))?,
    }
    Ok(0)
}

/// Mêmes numéros que `novaos_comptes::Action`.
fn action(number: &str) -> &'static str {
    match number {
        "1" => "premier compte",
        "2" => "compte créé",
        "3" => "compte supprimé",
        "4" => "compte suspendu",
        "5" => "compte rétabli",
        "6" => "mot de passe changé",
        "7" => "groupe créé",
        "8" => "groupe supprimé",
        "9" => "ajouté à un groupe",
        "10" => "retiré d'un groupe",
        "11" => "connexion",
        "12" => "mots de passe faux",
        "13" => "session verrouillée",
        "14" => "session déverrouillée",
        "15" => "déconnexion",
        "16" => "coffre créé",
        "17" => "coffre rouvert",
        "18" => "code de secours utilisé",
        "19" => "donnée surprotégée ouverte",
        "20" => "durée des accords changée",
        "21" => "code de secours remplacé",
        "22" => "table crontab installée",
        "23" => "table crontab supprimée",
        "24" => "table crontab lue",
        "25" => "table crontab refusée",
        "26" => "clé de sécurité ajoutée",
        "27" => "clé de sécurité retirée",
        "28" => "clés et codes retirés par un administrateur",
        "29" => "connexion avec le mot de passe et le code de secours",
        "30" => "méthode de connexion exigée",
        "31" => "méthode de connexion plus exigée",
        "32" => "codes à 6 chiffres ajoutés",
        "33" => "codes à 6 chiffres retirés",
        "34" => "carte PIV ajoutée",
        "35" => "carte PIV retirée",
        "36" => "ports USB bloqués",
        "37" => "ports USB débloqués",
        "38" => "ports USB du serveur bloqués",
        "39" => "ports USB du serveur débloqués",
        _ => "évènement inconnu",
    }
}

pub fn command(name: &str, args: &[&str]) -> rt::Result<u64> {
    let usage = |text: &str| fail(&format!("usage : {text}"));
    match (name, args) {
        ("whoami" | "id" | "groups", _) => identity(name, args),
        ("login", [user]) => act(w::LOGIN, &[user], ""),
        ("login", _) => usage("login nom"),
        ("logout", []) => act(w::LOGOUT, &[], ""),
        ("logout", _) => usage("logout"),
        ("lock", []) => act(w::LOCK, &[], ""),
        ("lock", _) => usage("lock"),
        ("useradd", args) => match new_account(args) {
            Some((user, admin, method)) => add(user, &[user, admin, method], &format!(
                "Compte {}{user} créé.", if admin.is_empty() { "" } else { "administrateur " },
            )),
            None => usage("useradd [-a] [--force yubikey|totp|piv] nom    (-a : administrateur)"),
        },
        ("userdel", [user]) => act(w::DELETE, &[user], &format!("Compte {user} supprimé.")),
        ("userdel", _) => usage("userdel nom"),
        ("passwd", []) => act(w::PASSWORD, &[], "Mot de passe changé."),
        ("passwd", ["--recovery"]) => act(w::RECOVERY, &[], "Code de secours remplacé. L'ancien ne marche plus : jette ton ancien papier."),
        ("passwd", [user]) if connected()?.as_deref() == Some(*user) => act(w::PASSWORD, &[user], "Mot de passe changé."),
        ("passwd", [user]) => act(w::PASSWORD, &[user], &format!(
            "Mot de passe provisoire donné à {user}, à changer dès la connexion.\n\
             Ses fichiers chiffrés ne se rouvrent qu'avec son ancien mot de passe ou son code de secours."
        )),
        ("passwd", _) => usage("passwd [nom], ou passwd --recovery pour un nouveau code de secours"),
        ("usermod", ["-aG", group, user]) => act(w::JOIN, &[user, group], &format!("{user} est dans le groupe {group}.")),
        ("usermod", ["-rG", group, user]) => act(w::LEAVE, &[user, group], &format!("{user} n'est plus dans le groupe {group}.")),
        ("usermod", ["-L", user]) => act(w::SUSPEND, &[user], &format!("Compte {user} suspendu.")),
        ("usermod", ["-U", user]) => act(w::RESUME, &[user], &format!("Compte {user} rétabli.")),
        ("usermod", ["--force", "none", user] | [user, "--force", "none"]) => act(w::REQUIRE, &[user, ""], &format!(
            "{user} peut de nouveau se passer de seconde méthode. S'il en a une, elle reste demandée jusqu'à son retrait."
        )),
        ("usermod", ["--force", method, user] | [user, "--force", method]) if METHODS.contains(method) => act(w::REQUIRE, &[user, method], &format!(
            "{user} devra utiliser la méthode {method}, à inscrire à sa prochaine connexion s'il ne l'a pas encore."
        )),
        ("usermod", _) => usage("usermod -aG|-rG groupe nom, usermod -L|-U nom, ou usermod --force yubikey|totp|piv|none nom"),
        ("groupadd", [group]) => act(w::GROUP_ADD, &[group], &format!("Groupe {group} créé.")),
        ("groupadd", _) => usage("groupadd groupe"),
        ("groupdel", [group]) => act(w::GROUP_DELETE, &[group], &format!("Groupe {group} supprimé.")),
        ("groupdel", _) => usage("groupdel groupe"),
        ("users", []) => lines(w::LIST, |fields| {
            let [user, admin, suspended, groups, method, usb] = fields else { return Err(rt::BAD_ARGUMENT) };
            let role = if *admin == "1" { "administrateur" } else { "utilisateur" };
            let state = if *suspended == "1" { ", suspendu" } else { "" };
            let required = if method.is_empty() { String::new() } else { format!("  exigé : {method}") };
            let usb = if *usb == "1" { "  USB bloqué" } else { "" };
            say(&format!("{user}  {role}{state}  groupes : {}{required}{usb}\n", groups.replace(',', " ")))
        }),
        ("users", _) => usage("users"),
        ("audit", []) => lines(w::AUDIT, |fields| {
            let [time, number, author, target, count] = fields else { return Err(rt::BAD_ARGUMENT) };
            // Zéro : la machine n'avait pas d'heure.
            let time = super::prompt::date("%F %T", time.parse().ok().filter(|t| *t != 0));
            let mut line = format!("{time}  {}  {target}", action(number));
            if author != target && *author != "?" {
                line.push_str(&format!("  par {author}"));
            }
            if *count != "1" {
                line.push_str(&format!("  ({count} fois)"));
            }
            line.push('\n');
            say(&line)
        }),
        ("audit", _) => usage("audit"),
        ("fido", []) => keys(w::KEYS),
        ("fido", ["-a" | "--add", key]) => act(w::KEY_ADD, &[key], &format!(
            "Clé {key} inscrite. La retirer du PC verrouille l'écran."
        )),
        ("fido", ["-d" | "--remove", key]) => act(w::KEY_REMOVE, &[key], &format!("Clé {key} retirée du compte.")),
        ("fido", ["-L" | "--release", user]) => free(user),
        ("totp", []) => {
            let reply = request(w::TOTP, &[])?;
            match (reply.state, reply.number) {
                (w::OK, 0) => say("Pas de codes à 6 chiffres. « totp --add » en demande à chaque connexion.\n"),
                (w::OK, _) => say("Un code à 6 chiffres est demandé à chaque connexion.\n"),
                _ => return fail(&explain(&reply)),
            }?;
            Ok(0)
        }
        ("totp", ["-a" | "--add"]) => act(w::TOTP_ADD, &[], "Un code de ton application est maintenant demandé à chaque connexion."),
        ("totp", ["-d" | "--remove"]) => act(w::TOTP_REMOVE, &[], "Plus aucun code à 6 chiffres n'est demandé."),
        ("totp", ["-L" | "--release", user]) => free(user),
        ("totp", _) => usage("totp, totp --add|--remove, ou totp --release nom"),
        ("piv", []) => keys(w::CARDS),
        ("piv", ["-a" | "--add", key]) => act(w::CARD_ADD, &[key], &format!(
            "Carte {key} inscrite. La retirer du PC verrouille l'écran."
        )),
        ("piv", ["-d" | "--remove", key]) => act(w::CARD_REMOVE, &[key], &format!("Carte {key} retirée du compte.")),
        ("piv", ["-L" | "--release", user]) => free(user),
        ("piv", _) => usage("piv, piv --add|--remove carte, ou piv --release nom"),
        ("usb", []) => {
            let reply = request(w::USB_STATE, &[])?;
            if reply.state != w::OK {
                return fail(&explain(&reply));
            }
            say(match reply.number {
                0 => "Ports USB ouverts : un nouvel appareil attend ton accord.\n",
                2 => "Ports USB bloqués pour ton compte.\n",
                _ => "Ports USB bloqués pour tout le serveur.\n",
            })?;
            if reply.number != 0 {
                say("Restent admis : le clavier déjà branché, ta clé de sécurité et la clé de démarrage.\n")?;
            }
            Ok(0)
        }
        ("usb", ["-b" | "--block"]) => act(w::USB_BLOCK, &[], "Ports USB bloqués pour tout le serveur, écran de connexion compris."),
        ("usb", ["-b" | "--block", user]) => act(w::USB_BLOCK, &[user], &format!("Ports USB bloqués pendant les sessions de {user}.")),
        ("usb", ["-u" | "--unblock"]) => act(w::USB_ALLOW, &[], "Ports USB du serveur débloqués. Un compte bloqué le reste."),
        ("usb", ["-u" | "--unblock", user]) => act(w::USB_ALLOW, &[user], &format!("Ports USB débloqués pour {user}.")),
        ("usb", _) => usage("usb, ou usb --block|--unblock [nom]    (sans nom : tout le serveur)"),
        ("fido", _) => usage("fido, fido --add|--remove clé, ou fido --release nom"),
        _ => Err(rt::BAD_ARGUMENT),
    }
}
