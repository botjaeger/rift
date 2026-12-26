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

# The tests that need a part of Windows that Wine 10 does not have, one per
# line: binary, test, reason. They are skipped here by their exact name and
# need a Windows machine (scripts/gates.sh test runs there). A name that is no
# longer in its binary fails the gate.
not_in_wine() {
    cat <<'LIST'
rift_pty daemon::tests::a_list_answers_while_a_window_has_not_read_its_replay no Unix sockets (error 10047)
rift_pty daemon::tests::a_window_that_disconnects_leaves_an_idle_shell no Unix sockets (error 10047)
rift_pty daemon::tests::full_client_queue_disconnects_the_socket no Unix sockets (error 10047)
rift_pty daemon::tests::idle_exit_only_unlinks_the_socket_it_bound an open file cannot be replaced (error 5)
rift_pty daemon::tests::idle_writer_exits_even_while_a_sender_survives no Unix sockets (error 10047)
rift_pty daemon::tests::only_one_starter_holds_the_service_lock no Unix sockets (error 10047)
rift_pty daemon::tests::the_service_lists_the_privacy_feature_and_answers_for_itself no Unix sockets (error 10047)
rift_pty service::tests::a_dripping_service_cannot_extend_the_deadline no Unix sockets (error 10047)
rift_pty service::tests::a_prompt_answer_is_read_and_the_stream_stays_blocking no Unix sockets (error 10047)
rift_pty service::tests::a_service_running_shells_is_not_retired no Unix sockets (error 10047)
rift_pty service::tests::a_service_without_the_feature_is_outdated_and_is_not_asked no Unix sockets (error 10047)
rift_pty service::tests::a_silent_service_times_out no Unix sockets (error 10047)
rift_pty service::tests::the_answer_of_a_service_is_passed_on_and_a_silent_one_is_unreachable no Unix sockets (error 10047)
rift_pty service::tests::the_peer_pid_is_the_kernels no Unix sockets (error 10047)
rift_pty uds::tests::what_came_before_the_other_end_closed_is_still_read no Unix sockets (error 10047)
rift_terminal control::tests::a_stream_start_carries_the_panes_scrollback no Unix sockets (error 10047)
rift_terminal control::tests::delayed_split_and_repeated_requests_are_served no Unix sockets (error 10047)
rift_terminal control::tests::dropping_server_revokes_queued_work_and_open_connections no Unix sockets (error 10047)
rift_terminal control::tests::remote_access_opens_only_the_gateways_requests no Unix sockets (error 10047)
rift_terminal control::tests::socket_round_trip_and_permission_gate no Unix sockets (error 10047)
rift_core completion::windows_tests::powershell_lists_its_commands_and_completes_parameters powershell.exe is a stub
rift_core update::windows_tests::a_version_windows_refuses_to_start_is_rolled_back powershell.exe is a stub
rift_core update::windows_tests::the_helper_rolls_back_a_version_that_exits_unconfirmed powershell.exe is a stub
rift_core update::windows_tests::a_zip_is_unpacked_swapped_in_and_restored no tar.exe
rift_core update::windows_tests::digests_and_tokens certutil.exe is a stub
rift_core usage::tests::a_busy_child_shows_its_memory_and_processor no PrivateUsage, and a child's processor time is the caller's
LIST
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
    wine_test() { (cd "$repo/crates/$crate" && WINEDEBUG=err+all timeout 900 wine "$bins/$t" --test-threads=1 "$@" 2>&1); }
    not_in_wine | awk -v bin="${t%-*}" '$1 == bin' >"$tmp/skip"
    if [ -s "$tmp/skip" ]; then
        for _ in 1 2 3; do
            wine_test --list --format terse | tr -d '\r' | sed -n 's/: test$//p' >"$tmp/names"
            [ -s "$tmp/names" ] && break
        done
        gone=$(awk 'FILENAME == ARGV[1] { has[$0]; next } !($2 in has) { print $2 }' "$tmp/names" "$tmp/skip")
        if [ -n "$gone" ]; then
            printf '   (not a test of %s, correct the list in wine-tests.sh: %s)\n' "$t" "$gone"
            failed=1
        fi
        awk '{ name = $2; $1 = $2 = ""; print "   not run under Wine: " name " -" substr($0, 2) }' "$tmp/skip"
    fi
    # --exact: a skipped name never takes a longer one with it
    # shellcheck disable=SC2046 # two arguments per test name
    run() { wine_test --exact $(awk '{ print "--skip", $2 }' "$tmp/skip") "$@"; }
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
            out=$(run $(cat "$tmp/batch"))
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
