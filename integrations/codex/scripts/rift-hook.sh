#!/bin/sh
# Rift plugin hook for Claude Code and Codex: tells the Rift pane the agent
# runs in what it is doing, as one OSC 777 notification titled
# rift://cli-agent whose body is a JSON object (see docs/features.md,
# "Agent plugins"). Outside Rift, or without jq, it does nothing.
#
# Usage: rift-hook.sh <agent: claude|codex> <event>, the hook's JSON on stdin.
# Events: session_start prompt_submit tool_complete permission_request
# notification stop stop_failure session_end (Claude Code only).
#
# This file is the same in integrations/claude-code and integrations/codex
# (a test checks it).

agent=${1:-claude}
event=${2:-}

# Codex reads a Stop hook's stdout as JSON: answer with an empty object
done_hook() {
    if [ "$agent" = codex ] && [ "$event" = stop ]; then
        printf '{}\n'
    fi
    exit 0
}

[ "${TERM_PROGRAM:-}" = rift ] || done_hook
# Rift before 0.46 shows the message raw: stay quiet there
rift_version=${TERM_PROGRAM_VERSION:-0.0}
rift_major=${rift_version%%.*}
rift_minor=${rift_version#*.}
rift_minor=${rift_minor%%.*}
case "$rift_major$rift_minor" in *[!0-9]*|'') done_hook ;; esac
[ "$rift_major" -gt 0 ] || [ "$rift_minor" -ge 46 ] || done_hook
command -v jq >/dev/null 2>&1 || done_hook
[ -n "$event" ] || done_hook

input=$(cat)

# the session's "notify me when done" flag (/rift-notify)
flag_dir="${TMPDIR:-/tmp}/rift-cli-agent-$(id -u)"
session=$(printf '%s' "$input" | jq -r '.session_id // empty' 2>/dev/null | tr -cd 'A-Za-z0-9._-')
flag="$flag_dir/${session:-none}.notify"
# the directory is yours alone: in a shared /tmp another user could plant it
# (or a link in it) and have the flag written through to a file of yours
flag_dir_ok() {
    [ -n "$(find "$flag_dir" -maxdepth 0 -type d -user "$(id -u)" 2>/dev/null)" ] && [ ! -L "$flag" ]
}

notify=false
case "$event" in
prompt_submit)
    prompt=$(printf '%s' "$input" | jq -r '.prompt // empty' 2>/dev/null)
    # /rift-notify, or asked in words
    if printf '%s' "$prompt" | grep -Eiq '^/(rift:)?rift-notify|(notify|tell|ping|alert) me when (it|this|you|that)?.{0,12}(done|finished|ready)'; then
        [ -e "$flag_dir" ] || [ -L "$flag_dir" ] || mkdir -m 700 "$flag_dir" 2>/dev/null
        if flag_dir_ok; then
            chmod 700 "$flag_dir" 2>/dev/null
            : >"$flag" 2>/dev/null
        fi
    fi
    ;;
session_start)
    # a flag left by a turn that never ended (the agent quit or was
    # interrupted) does not carry into the resumed session; stale ones go
    if flag_dir_ok; then
        rm -f "$flag"
        find "$flag_dir" -name '*.notify' -type f -mtime +1 -exec rm -f {} + 2>/dev/null
    fi
    # remember Claude Code's version for the session's other hooks (the
    # terminalSequence check below)
    if [ "$agent" = claude ] && [ -n "${CLAUDE_ENV_FILE:-}" ] && [ -z "${CLAUDE_CODE_VERSION:-}" ]; then
        v=$(claude --version 2>/dev/null | head -n 1 | grep -Eo '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1)
        if [ -n "$v" ]; then
            printf 'export CLAUDE_CODE_VERSION="%s"\n' "$v" >>"$CLAUDE_ENV_FILE"
            CLAUDE_CODE_VERSION=$v
        fi
    fi
    ;;
session_end)
    # the agent quit: a flag it never used goes with it
    if flag_dir_ok; then
        rm -f "$flag"
    fi
    ;;
stop | stop_failure)
    # a Stop hook that keeps the agent going is not the end of the turn
    if [ "$(printf '%s' "$input" | jq -r '.stop_hook_active // false' 2>/dev/null)" = true ]; then
        done_hook
    fi
    # taken once: of two stops at the same time only one removes it
    if flag_dir_ok && rm "$flag" 2>/dev/null; then
        notify=true
    fi
    ;;
esac

# Claude Code's last prompt and answer come from its transcript; Codex
# (and newer Claude Code) hands the answer over as last_assistant_message
transcript=$(printf '%s' "$input" | jq -r '.transcript_path // empty' 2>/dev/null)
last_query=""
last_response=""
if [ "$agent" = claude ] && { [ "$event" = stop ] || [ "$event" = stop_failure ]; } &&
    [ -n "$transcript" ] && [ -f "$transcript" ]; then
    # the transcript is written as the turn ends
    sleep 0.3
    last_query=$(tail -n 400 "$transcript" | jq -rs '
        [.[] | select(.type == "user") |
            if (.message.content | type) == "string" then .message.content
            else ([.message.content[]? | select(.type == "text") | .text] | join(" "))
            end | select(. != "")] | last // ""' 2>/dev/null)
    last_response=$(tail -n 400 "$transcript" | jq -rs '
        [.[] | select(.type == "assistant") |
            [.message.content[]? | select(.type == "text") | .text] | join(" ") |
            select(. != "")] | last // ""' 2>/dev/null)
fi

plugin_version=$(cat "$(dirname "$0")/../.claude-plugin/plugin.json" "$(dirname "$0")/../.codex-plugin/plugin.json" 2>/dev/null | jq -rs 'map(.version // empty) | first // ""' 2>/dev/null)

# every text field cut (characters, not bytes): the whole message stays
# under Rift's 4 KiB OSC bound
body=$(printf '%s' "$input" | jq -c \
    --arg agent "$agent" \
    --arg event "$event" \
    --arg last_query "$last_query" \
    --arg last_response "$last_response" \
    --arg plugin_version "$plugin_version" \
    --argjson notify "$notify" '
    # control characters become spaces: JSON would spell each in six bytes
    def cut(n): if . == null then "" else tostring | gsub("[[:cntrl:]]"; " ") | if length > n then .[0:n-1] + "…" else . end end;
    def preview: if type == "object" then (.command // .file_path // .path // .url // (tostring)) else tostring end;
    {
        v: 1,
        agent: $agent,
        event: (if $event == "notification" then (.notification_type // "agent_needs_input") else $event end),
        session_id: (.session_id // "" | cut(80)),
        cwd: (.cwd // "" | cut(256)),
        project: ((.cwd // "") | split("/") | last // "" | cut(80))
    }
    + (if $event == "session_start" then {plugin_version: $plugin_version} else {} end)
    + (if $event == "prompt_submit" then {query: (.prompt | cut(200))} else {} end)
    + (if $event == "tool_complete" then {tool_name: (.tool_name | cut(80))} else {} end)
    + (if $event == "permission_request" then {
        tool_name: (.tool_name | cut(80)),
        summary: ("Wants to run \(.tool_name // "a tool")" +
            ((.tool_input // "" | preview | cut(120)) as $p | if $p == "" or $p == "{}" then "" else ": \($p)" end) | cut(200))
      } else {} end)
    + (if $event == "notification" then {summary: (.message // "Input needed" | cut(120))} else {} end)
    + (if $event == "stop" or $event == "stop_failure" then {
        query: ($last_query | cut(200)),
        response: ((if $last_response != "" then $last_response else .last_assistant_message end) | cut(200)),
        notify: $notify
      } else {} end)
    + (if $event == "stop_failure" then {error: (.error // "" | cut(200))} else {} end)
' 2>/dev/null) || done_hook
[ -n "$body" ] || done_hook

seq=$(printf '\033]777;notify;rift://cli-agent;%s\007' "$body")

# Claude Code 2.1.141 and later write a hook's terminalSequence to the
# terminal themselves; elsewhere the hook writes to the terminal
version=$(printf '%s' "${CLAUDE_CODE_VERSION:-}" | grep -Eo '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1)
at_least() {
    # $1 >= $2, both x.y.z
    printf '%s\n%s\n' "$2" "$1" | sort -t. -k1,1n -k2,2n -k3,3n -C
}
if [ "$agent" = claude ] && [ -n "$version" ] && at_least "$version" 2.1.141; then
    jq -nc --arg seq "$seq" '{terminalSequence: $seq}'
    exit 0
fi
# Codex runs hooks without a controlling terminal: write to the terminal of
# the nearest ancestor that has one (the agent itself), when it is ours
ancestor_tty() {
    pid=$PPID
    for _ in 1 2 3 4 5 6; do
        [ -n "$pid" ] && [ "$pid" -gt 1 ] 2>/dev/null || return 1
        t=$(ps -o tty= -p "$pid" 2>/dev/null | tr -d ' ')
        case "$t" in
            ''|'?'|'??') ;;
            *) t="/dev/${t#/dev/}"
               [ -c "$t" ] && [ -w "$t" ] \
                   && [ -n "$(find "$t" -maxdepth 0 -user "$(id -u)" 2>/dev/null)" ] && { printf '%s' "$t"; return 0; } ;;
        esac
        pid=$(ps -o ppid= -p "$pid" 2>/dev/null | tr -d ' ')
    done
    return 1
}
if ! { printf '%s' "$seq" >/dev/tty; } 2>/dev/null \
    && ! { [ "$agent" = codex ] && t=$(ancestor_tty) && printf '%s' "$seq" >"$t"; } 2>/dev/null; then
    if [ "$agent" = claude ]; then
        jq -nc --arg seq "$seq" '{terminalSequence: $seq}'
        exit 0
    fi
fi
done_hook
