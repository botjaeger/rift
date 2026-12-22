#!/bin/sh
# Run every Windows test binary under Wine, each from its crate's folder:
# the `windows` gate's second half (scripts/gates.sh), inside
# packaging/windows-wine.Dockerfile. Usage: wine-tests.sh <repo>
# The binaries are listed one per line in
# target/x86_64-pc-windows-gnu/win-tests.txt. One test thread: the x86
# emulation under Docker on Apple silicon crashes Wine with several
# ("rosetta error: invalid gdt selector"). It still does so now and then with
# one, anywhere in a long binary: the tests that had not passed yet then run
# again, in batches. Each listed test has to pass; a test that fails, or a
# binary that crashes without the emulator's error, is never run again.
set -u
repo=$1
bins="$repo/target/x86_64-pc-windows-gnu/debug/deps"
failed=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# The tests a run's output shows as passed (or ignored). Wine's own log lines
# can stand between a test's name and its "ok".
passed_tests() {
    tr -d '\r' | awk '
        /^test .* \.\.\. / {
            name = $0; sub(/^test /, "", name); sub(/ \.\.\. .*/, "", name); sub(/ - should panic$/, "", name)
            if ($0 ~ / \.\.\. (ok|ignored.*)$/) { print name; name = "" }
            next
        }
        $0 == "ok" && name != "" { print name; name = "" }'
}
# Take the tests named in file $1 off the list of those left.
drop_tests() {
    awk 'FILENAME == ARGV[1] { gone[$0]; next } !($0 in gone)' "$1" "$tmp/left" >"$tmp/next"
    mv "$tmp/next" "$tmp/left"
}

while read -r t; do
    case $t in
        rift_core-*|shell_complete-*|completion_bench-*|remote_complete-*) crate=rift-core ;;
        rift_pty-*) crate=rift-pty ;;
        rift_renderer-*) crate=rift-renderer ;;
        rift_terminal-*) crate=rift-terminal ;;
        *) crate=rift-remote ;;
    esac
    echo "== $t"
    run() { (cd "$repo/crates/$crate" && WINEDEBUG=err+all timeout 900 wine "$bins/$t" --test-threads=1 "$@" 2>&1); }
    emulator_crashed() { [ "$rc" -ne 0 ] && printf '%s\n' "$out" | grep -q 'rosetta error'; }
    out=$(run)
    rc=$?
    if emulator_crashed; then
        # the tests still to pass, one per line
        for _ in 1 2 3; do
            run --list --format terse | tr -d '\r' | sed -n 's/: test$//p' >"$tmp/all"
            [ -s "$tmp/all" ] && break
        done
        cp "$tmp/all" "$tmp/left"
        crashes=0
        rm -f "$tmp/batch"
        while :; do
            if emulator_crashed; then
                before=$(wc -l <"$tmp/left")
                printf '%s\n' "$out" | passed_tests >"$tmp/passed"
                drop_tests "$tmp/passed"
                # three crashes in a row without one more test passed: give up
                if [ "$(wc -l <"$tmp/left")" -lt "$before" ]; then crashes=0; fi
                crashes=$((crashes + 1))
                [ "$crashes" -le 3 ] || break
                echo "   (x86 emulation crashed; $(wc -l <"$tmp/left" | tr -d ' ') of $(wc -l <"$tmp/all" | tr -d ' ') tests of $t left)"
            elif [ "$rc" -ne 0 ]; then
                break
            elif [ -f "$tmp/batch" ]; then
                # every test of the batch ran: a name that matched none
                # would leave the binary at exit 0 too
                ran=$(printf '%s\n' "$out" | tr -d '\r' |
                    sed -n 's/^test result: ok\. \([0-9]*\) passed; 0 failed; \([0-9]*\) ignored.*/\1 \2/p' |
                    awk '{ n += $1 + $2 } END { print n + 0 }')
                if [ "$ran" -ne "$(wc -l <"$tmp/batch")" ]; then
                    echo "   ($ran tests ran of the $(wc -l <"$tmp/batch" | tr -d ' ') asked for)"
                    rc=1
                    break
                fi
                drop_tests "$tmp/batch"
            fi
            [ -s "$tmp/left" ] || break
            head -n 25 "$tmp/left" >"$tmp/batch"
            # shellcheck disable=SC2046 # one argument per test name
            out=$(run --exact $(cat "$tmp/batch"))
            rc=$?
        done
        if [ ! -s "$tmp/all" ]; then
            echo "   (no test list from $t)"
            rc=1
        elif [ ! -s "$tmp/left" ]; then
            rc=0
            out="test result: ok. all $(wc -l <"$tmp/all" | tr -d ' ') tests passed or are ignored, over emulator crashes"
        fi
    fi
    printf '%s\n' "$out" | grep -E '^test .*FAILED|^test result|panicked at|^---- ' || true
    if [ "$rc" -ne 0 ]; then
        printf '%s\n' "$out" | tail -40
        echo "   ($t exited $rc)"
        failed=1
    fi
done < "$repo/target/x86_64-pc-windows-gnu/win-tests.txt"
exit "$failed"
