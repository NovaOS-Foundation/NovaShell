# NovaShell · Extraction 06A

[English](README.en.md) · [Rejeu, vérification et restauration](replay.md) · [Périmètre nominatif](scope.json) · [Empreintes](SHA256SUMS)

[Contrôles des fournisseurs, durées et limites](evidence/checks.json) · [Cache Cargo](evidence/cache.json)

**Verdict.** Extraction de sources qualifiée pour la construction ordinaire comparée. Les 116 paires de produits concordent. Un ancien témoin mixte du catalogue reste en échec. La compilation complète dépend de l’assemblage externe. NovaOS conserve ses copies et ses cinq verrous à ce stade.

## Références et histoire

- [NovaOS de référence](https://github.com/NaviStorm/NovaOS/tree/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e), arbre `ea48e0668b91e56853f63163a984a9c7d7639aa0`.
- Projection NovaShell `de3276825dab515996b5da8b08866e06de646c7a`, arbre `f268d72b64eff4ed613eea4f07f7b0c1d12c8e76`. Le commit de livraison ajoute les outils et preuves. Le SHA complet de cette livraison, à relire sur GitHub, sera le point de verrouillage de production.
- [Inventaire](inventory.json) de 40 imports et de la [notice MIT](../components/LICENSE) partagée, à conserver en distribution. Chemins, modes, objets Git et SHA-256 concordent. Aucun changement de source ou de licence.
- [Correspondances](history.json) des 643 révisions accessibles depuis la base. La projection conserve 40 commits, rattache 558 états inchangés à leur ascendance projetée et marque 45 révisions hors périmètre. Comparaison indépendante des arbres, parents projetés, auteurs, commetteurs, dates, encodages et messages. Les SHA changent avec les arbres et parents. Les signatures éventuelles de l’original restent attachées à ses objets. Le périmètre suit les chemins sélectionnés, sans importer des branches latérales privées.
- [Conservation](evidence/conservation.json). La chaîne chiffrée restaurée depuis le SSD dans un magasin distinct couvre 124 références recensées, 10 états de travail, 1 131 commits dont 86 privés et 27 783 objets. Complément de 131 objets. Contrôle Git intégral strict réussi. La seconde projection depuis cette restauration reproduit le même commit et le même fichier de correspondance. Les 29 commits touchant ces chemins hors ascendance retenue, dont deux privés, restent archivés à part. Les caches ignorés et références automatiques de session sont hors inventaire. Aucune clé ni branche privée auxiliaire publiée.

## Frontières et dépendances

| Emplacement | Autorité et usage |
|---|---|
| `components/shell/` | 31 modules Rust de nsh. Entrée, lexeur, analyse, exécution, scripts, environnement, terminal, commandes internes, aide, clients de services et sondes. |
| `components/vi/` | Huit modules, ELF distinct. Dialogue privé avec nsh. Le shell garde la décision d’enregistrement. |
| `novaOS/tests/vi_memoire.rs` | Banc Darwin propre à vi. Compilation seule. |
| `components/LICENSE` | Notice contrôlée des deux côtés. L’assemblage conserve son exemplaire NovaOS. |
| `migration/`, `tools/` | Provenance, preuves et outils hors ligne propres à cette extraction. |

La [matrice](evidence/ownership.json) distingue les dépendances compilées des lectures mixtes identifiées. Les [fermetures rustc](evidence/comparison.json) donnent les chemins par cible. Elles ne prouvent aucune exécution. Le [verrou de preuve](source.lock.json) et le [reçu système](system-receipt.json) fixent les entrées.

- NovaOS assemble le manifeste et le verrou Cargo de `components` avec les 12 fichiers encore locaux de `nova-cli`. Plusieurs commandes CoreUtils, dont `more`, utilisent cette bibliothèque. Garder l’ensemble chez l’intégrateur et réexaminer son rattachement lors de la consolidation finale, notamment `focused_input`, `terminal_decode` et `terminal_key`. Le décodeur utilise aussi la disposition d’entrée. Le test mixte `nsh_6e/decoder.rs` lit les modules communs. Il reste hors projection.
- NovaSDK fournit seul `vi_wire`, les contrats et clients publics, les interfaces de fichiers et le client réseau. NovaKernel fournit les mécanismes EXEC, le noyau et son constructeur. Le constructeur orchestre les programmes utilisateur. Cette relation d’assemblage reste externe. Aucun verrou réciproque de production.
- NovaShell possède `netctl_command.rs`. Les lecteurs `novaOS/user/ethernet/client.rs` et `config_app.rs` restent dans NovaOS pour NovaNet. Aucun transfert de pile. Les protocoles de services, le tas utilisateur, les raccords de stockage et les recettes système restent dans leurs autorités. NovaFS et NovaDrivers restent verrouillés. Les pilotes, le VFS, les politiques et la distribution restent hors périmètre.
- Le shell garde son dialogue client. L’authentification, les signatures, les autorisations et R2 restent hors extraction. Les injections expérimentales de NovaAuth et les recettes transactionnelles T4/T5, dont les modifications privées de vi, doivent retrouver ces chemins dans leur assemblage ou leur révision historique. Aucune reprise de ces travaux.
- Les sept sondes sont `bail_client_lab`, `exec_reference_lab`, `exec_threads_lab`, `redirect_lab`, `selection_vfs_lab`, `session_auth_lab` et `transactions_probe`. Le module auxiliaire `stream_display` est également absent du profil ordinaire observé. Les 32 autres imports apparaissent dans les dépendances des programmes ou du banc mémoire.
- Les contrats, manuels et preuves système gardent leur provenance dans NovaOS, notamment [commandes](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/docs/cli-v0.15.1.md), [vi](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/docs/vi-v0.16.2.md), [6E](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/docs/nsh-6e.md) et [6F](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/docs/nsh-novafs-6f.md).

## Qualification différentielle

| Mesure nouvelle | AArch64 | x86_64 |
|---|---:|---:|
| Produits ordinaires identiques, dont noyau, nsh, alias shell, vi et un catalogue généré | 55/55 | 57/57 |
| Bibliothèque commune nova-cli identique | 1/1 | 1/1 |
| Exécutable Darwin vi_memoire identique, sans exécution | 1/1 | 1/1 |
| Compilation Darwin du témoin documentaire sur les deux arbres | échec historique | échec historique |

Deux constructions à froid successives au même chemin, mêmes outils et options. Les 112 produits ordinaires concordent aussi avec 05B. Réutilisation du comparateur et des empreintes antérieures comme contrôle supplémentaire. La nouvelle frontière, les lecteurs partagés et la provenance justifient les comparaisons fraîches. Les 8 140 entrées d’assemblage comparées, modes compris, concordent hors reçus JSON et sorties de construction. Le reçu système est identique. Le [reçu supplémentaire](evidence/overlay.json) atteste la projection sous l’hypothèse d’un outil et d’un verrou de confiance. Les sommes locales ne signent rien.

[Absence des 40 objets historiques](evidence/origin.json) démontrée dans le magasin de test. L’outil lit explicitement les seuls objets conservés de NovaOS. Un premier export par archive Git consultait encore un objet exclu pendant le traitement des attributs. La version finale utilise une liste d’objets et la comparaison a été reprise avec cette version. L’export avec la base complète donne le même reçu. [34 cas](evidence/negative.json), dont 31 refus avant Make et trois acceptations. Git peut rejeter lui-même les objets falsifiés avant le contrôle Python. Le banc distingue ces diagnostics. Un faux Make vérifie les arguments du passage autorisé. Les constructions réelles utilisent aussi `-j8`.

[Base](evidence/abi-ref.txt) et [projection](evidence/abi-final.txt) réussissent neuf contrôles ABI et cinq contrôles du registre à index privé. 862 chemins examinés, 48 sélecteurs, 257 fonctions, 17 domaines et 12 paires de fiches. Aucun contrat modifié.

**Lacune de couverture.** [Échec historique de compilation, tests non exécutés](evidence/catalogue.json). Le [changement 6E](https://github.com/NaviStorm/NovaOS/commit/bcc84c7ea1916a2e56d7a6428666500e7f458b2b) a ajouté `focused` à `doc_options::answer`. Le [témoin mixte](https://github.com/NaviStorm/NovaOS/blob/0a13fe404f891e7ddf6b88e80aa0db30d312ec5e/novaOS/tests/documentation_catalogue.rs#L126) conserve trois arguments aux lignes 126, 130 et 134. Un premier appel direct omettait aussi la version Cargo. Avec `CARGO_PKG_VERSION=0.20.0` issue du manifeste, les quatre compilations donnent exactement les trois mêmes E0061, octet pour octet, sans normalisation. La MOE accepte cette réserve pour la migration. Toute réparation exige une décision distincte. Aucune qualification supplémentaire de l’aide ou de man.

Les chemins influencent les empreintes. Les anciens ELF SDK 0.2.0 non reproduits, le profil Apple Clang requis pour le registre et l’écart libc++ Homebrew restent réservés. Les limites des profils expérimentaux, du format P9 et des validations matérielles antérieures demeurent. Aucun essai QEMU, physique, visuel, de performance ou d’exécution des programmes invités. L’identité des entrées et produits ne justifie aucun de ces rejeux. A8 fermé, gel de `33bfa7c6`, utilitaires suspendus et EXEC_TICKET inchangés.

## Raccordement proposé, soumis à revue

Ajouter à NovaOS un sixième verrou de livraison avec arbre, projection et inventaire. Exclure les 40 chemins de son export, vérifier les objets locaux, rétablir les chemins relatifs et contrôler la notice partagée. Refuser les recouvrements et publier le reçu après contrôle complet. Étendre le contrôle avant outil, le registre à index privé, les lecteurs réseau, les bancs hôtes et les recettes courantes. Garder les anciennes recettes à leur SHA. L’outil 06A fixe sa base et doit rester un outil de preuve. Prévoir une comparaison à chemin constant avant tout retrait séparé. Aucun raccordement, retrait ni changement du constructeur dans ce lot.
