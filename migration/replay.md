# Rejeu et retour arrière / Replay and rollback

[FR](README.md) · [EN](README.en.md) · [Versions et produits / Versions and products](evidence/comparison.json) · [Cache](evidence/cache.json)

FR — Utiliser un checkout propre et vérifié de la livraison privée, un checkout NovaOS complet à la révision indiquée et les cinq magasins Git locaux nommés ci-dessous. Contrôler le SHA de livraison et l’empreinte du manifeste par un canal de confiance avant d’exécuter les scripts. Les outils et les fichiers de contrôle locaux sont supposés fiables. Aucune protection contre un écrivain concurrent hostile. Employer un répertoire privé neuf, sans espace dans le chemin pour les fichiers de dépendances, sur le même volume pour le renommage. Garder au moins 30 Gio libres en plus du pic, prévoir 10 Gio de travail. Ne réutiliser aucun cache de produits compilés. Les chemins des dépôts sont des paramètres.

EN — Use a clean verified private release, full NovaOS checkout at the stated revision and five local Git stores. Authenticate the delivery SHA and manifest digest independently before executing scripts. Local tools and checks are trusted. Concurrent hostile writers are outside this model. Use a fresh private directory without spaces for dep-info parsing, on one volume for the rename. Keep at least 30 GiB free beyond peak usage and allow 10 GiB for work. Start without compiled outputs. Repository paths are parameters.

Darwin ARM64 · Python 3.15 · Git 2.56.1 · GNU Make 3.81 · rustc/Cargo 1.99.1 stable · Apple Clang 21 pour le registre / for registry checks. Préinstaller les cibles / provision targets offline beforehand `aarch64-unknown-none-softfloat`, `x86_64-unknown-none`, `aarch64-apple-darwin`, `x86_64-apple-darwin`. Conserver les outils de liaison du profil NovaOS et les 35 archives Cargo vérifiées / retain NovaOS link tools and the 35 checked crate archives. Aucun téléchargement dans la recette / no downloads during replay.

## Comparaison / Comparison

```sh
set -eu
umask 077
: "${OS:?NovaOS}" "${REPOS:?Foundation repositories}" "${BUILD:?OS-build}"
s=$(pwd -P)
os=$(cd "$OS" && pwd -P)
repos=$(cd "$REPOS" && pwd -P)
build=$(cd "$BUILD" && pwd -P)
p=$(command -v python3.15)
base=0a13fe404f891e7ddf6b88e80aa0db30d312ec5e
test "$(git -C "$os" rev-parse HEAD)" = "$base"
test -z "$(git -C "$os" status --porcelain --untracked-files=no)"
shasum -a 256 -c migration/SHA256SUMS
w=$(mktemp -d "$build/shell06.XXXXXXXX")
a="$w/assembly"
b="$w/baseline"
export TMPDIR="$w/" NOVAOS_TMPDIR="$w" PYTHONDONTWRITEBYTECODE=1
export CARGO_NET_OFFLINE=true CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN=stable RUSTUP_AUTO_INSTALL=0
export GIT_NO_LAZY_FETCH=1 GIT_NO_REPLACE_OBJECTS=1 GIT_ALLOW_PROTOCOL='' GIT_OPTIONAL_LOCKS=0
unset CARGO_TARGET_DIR RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER
unset MAKEFLAGS GNUMAKEFLAGS MAKEFILES GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE
"$p" -IB migration/verify.py "$os"
u="$repos/NovaCoreUtils"
f="$repos/NovaFS"
k="$repos/NovaKernel"
d="$repos/NovaDrivers"
sdk="$repos/NovaSDK"
set -- --utils "$u" --fs "$f" --kernel "$k" --drivers "$d" --sdk "$sdk"
"$p" -IB tools/test_assembly.py --work "$w" --os "$os" "$@" > "$w/negative.json"
registry() {
  (cd "$a" && PATH="$(dirname "$p"):/usr/bin:$PATH" "$p" -B components/check_sdk_registry.py "$os")
}
(cd "$os" && "$p" -B components/novacoreutils.py assemble "$u" "$a" --revision "$base" \
  --novafs-repo "$f" --novasdk-repo "$sdk" --novakernel-repo "$k" --novadrivers-repo "$d")
"$p" -IB tools/cache.py "$a" > "$w/cache.json"
cmp migration/evidence/cache.json "$w/cache.json"
registry
for arch in aarch64 x86_64; do
  (cd "$a" && make -j8 -C "$a/novaOS" ARCH="$arch" kernel)
done
"$p" -IB tools/host.py "$a" --os "$os" --reference
test ! -e "$b"
mv "$a" "$b"
"$p" -IB tools/without_copies.py "$os" "$w/fixture" "$a" "$@" > "$w/origin.json"
cmp migration/evidence/origin.json "$w/origin.json"
registry
for arch in aarch64 x86_64; do
  (cd "$a" && "$p" -IB "$s/tools/assemble.py" build "$a" --os "$w/fixture" --arch "$arch")
done
"$p" -IB tools/host.py "$a" --os "$os"
"$p" -IB tools/compare.py "$b" "$a" --os "$os" > "$w/comparison.json"
"$p" -IB tools/ownership.py "$a" > "$w/ownership.json"
cmp migration/evidence/ownership.json "$w/ownership.json"
"$p" -IB tools/catalogue.py "$b" "$a" --os "$os" > "$w/failures.json"
cmp migration/evidence/catalogue.json "$w/failures.json"
"$p" -IB tools/assemble.py assemble "$w/full" --os "$os" "$@"
"$p" -IB tools/assemble.py check "$w/full" --os "$os"
cmp "$a/components/.novashell.json" "$w/full/components/.novashell.json"
```

FR — La base du contrôle original était le dépôt de travail à la révision indiquée, avec des changements personnels hors entrées, jamais importés. La recette propose un checkout propre. Les chemins produits dépendent du préfixe. Le critère de rejeu sur un autre Mac est l’égalité interne des deux constructions au même chemin. Examiner séparément les écarts avec 05B. L’index temporaire du registre part de la base où les chemins shell sont encore suivis. Il sert à énumérer les chemins. Les lecteurs utilisent les octets de l’assemblage contrôlé. Au retrait futur, injecter ces chemins dans l’index privé.

EN — The original base had personal changes outside the inputs. None were imported. Replay uses a clean checkout. The prefix affects hashes. Compare the two builds at one path and examine historical differences from 05B separately. The temporary registry index enumerates shell paths still tracked at the baseline. Readers use the verified assembly bytes. Inject these paths into the private index when removing originals later.

## Défaut conservé / Preserved failure

Les quatre compilations initiales contrôlées ont utilisé le même chemin avant et après remplacement. Le comparateur de diagnostics les répète aussi sur les arbres côte à côte. Son succès exige quatre échecs identiques. Une invocation individuelle conserve le statut non nul de rustc. Aucune exécution du témoin.

The four controlled compilations first used the same path before and after replacement. The diagnostic comparator also repeats them side by side. It requires four identical failures. Each individual invocation preserves rustc failure. The witness never ran.

```sh
# Expected exit 1 each time. Run individually from the corresponding assembly/novaOS.
# Expected stderr SHA-256 be33633bd09d234f2184e1b496c378109e08d12210e1f66211780364da88ec84
# Set arch to aarch64 or x86_64. The version comes from components/Cargo.toml.
CARGO_PKG_VERSION=0.20.0 rustup run stable rustc --edition 2024 -O --test \
  --target "$arch-apple-darwin" tests/documentation_catalogue.rs \
  -o "$PWD/build/host06/$arch-catalogue"
```

## Histoire et retour arrière / History and rollback

```sh
"$p" -IB migration/project.py "$os" "$w/reprojection" "$w/history.json"
cmp migration/history.json "$w/history.json"
test "$(git -C "$w/reprojection" rev-parse HEAD)" = de3276825dab515996b5da8b08866e06de646c7a
git -C "$w/reprojection" fsck --full --strict
```

FR — La projection se reconstruit aussi depuis le dépôt nu restauré. Pour restituer toute la livraison, vérifier les empreintes chiffrées et le volume indépendant, déchiffrer le bundle dans un espace privé distinct, vérifier le bundle et restaurer main dans un dépôt vierge. Comparer SHA, arbre, manifeste et histoire. Garder la clé séparée. Les états privés relèvent de la procédure chiffrée distincte. Pour renoncer à cette extraction, continuer l’assemblage historique à la base sans superposition. Conserver la livraison pour revue, sans réécriture, suppression ni modification de NovaOS. Après vérification et conservation des preuves, retirer uniquement les temporaires sans lecteur de ce rejeu.

EN — The restored bare repository also reproduces the projection. To recover the complete delivery, verify independent volume identity and ciphertext digests, decrypt the bundle into a separate private location, verify it and restore main into an empty repository. Compare commit, tree, manifest and history. Keep the key separate. Private states have their own encrypted procedure. To roll back, keep using the baseline assembly without this overlay. Preserve the release for review without rewriting, deletion or changes to NovaOS. Once evidence is verified and retained, remove only unused replay intermediates.
