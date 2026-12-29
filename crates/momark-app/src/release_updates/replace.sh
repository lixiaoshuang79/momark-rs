# Invoked with positional arguments only. The old process still owns session
# files and the instance lock until winit's exiting callbacks have finished.
set -eu
pid=$1 app=$2 work=$3 old=$4 new=$5
candidate="$work/墨记.app"
backup="$work/previous.app"
[ "$work" != "$app" ] && [ -d "$work" ] && [ ! -L "$work" ] || exit 1
case "$work" in "${app%/*}"/.momark-update-*) ;; *) exit 1 ;; esac
count=0
while kill -0 "$pid" 2>/dev/null; do
    count=$((count+1))
    [ "$count" -lt 120 ] || exit 1
    /bin/sleep 1
done

verified() {
    [ -d "$1" ] && [ ! -L "$1" ] &&
    /usr/bin/codesign --verify --deep --strict "$1" &&
    /usr/bin/codesign -dv --verbose=4 "$1" 2>&1 | /usr/bin/grep -Fxq "CDHash=$2"
}
reopen() {
    verified "$app" "$old" && /usr/bin/open -g -n "$app"
}
verified "$app" "$old" || exit 1
if ! verified "$candidate" "$new" || [ -e "$backup" ] || ! /bin/mv "$app" "$backup"; then
    reopen
    exit 1
fi
# Keep the backup until Launch Services has accepted the new app and it
# survives initial startup. Never delete the backup on a failed rollback.
if /bin/mv "$candidate" "$app"; then
    if verified "$app" "$new"; then
        /usr/bin/open -g -n -W "$app" &
        launch=$!
        /bin/sleep 5
        if kill -0 "$launch" 2>/dev/null; then
            /bin/rm -rf "$work"
            exit 0
        fi
    fi
    /bin/mv "$app" "$candidate"
fi
/bin/mv "$backup" "$app"
reopen
exit 1
