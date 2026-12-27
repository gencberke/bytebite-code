# Run by pkexec with /bin/sh -eu. The caller has checked the updater
# signature and version. Only the authenticated package crosses stdin.
umask 077
dir=$(/usr/bin/mktemp -d /var/tmp/bytebite-update.XXXXXXXX)
pkg="$dir/update.pkg.tar.zst"
trap '/usr/bin/rm -f -- "$pkg" "$dir/verify" "$dir/00-bytebite.hook"; /usr/bin/rmdir -- "$dir"' EXIT
/usr/bin/cat > "$pkg"

# Recheck ownership, version order and the actual target list inside the
# transaction lock. A concurrent upgrade must never turn into a downgrade.
/usr/bin/cat > "$dir/verify" <<'GUARD'
set -eu
test "$(/usr/bin/cat)" = bytebite-code
test "$(/usr/bin/pacman -Qoq -- /usr/bin/bytebite-code)" = bytebite-code
old=$(/usr/bin/pacman -Q bytebite-code)
new=$(/usr/bin/pacman -Qp -- "$1")
test "${new%% *}" = bytebite-code
test "$(/usr/bin/vercmp "${old#* }" "${new#* }")" = -1
GUARD
/usr/bin/cat > "$dir/00-bytebite.hook" <<HOOK
[Trigger]
Operation = Install
Operation = Upgrade
Operation = Remove
Type = Package
Target = *

[Action]
When = PreTransaction
Exec = /bin/sh $dir/verify $pkg
NeedsTargets
AbortOnFail
HOOK

umask 022
set -- --hookdir "$dir"
if [ -d /etc/pacman.d/hooks ]; then
    set -- --hookdir /etc/pacman.d/hooks "$@"
fi
/usr/bin/pacman -U "$@" --needed --noconfirm -- "$pkg" </dev/null
