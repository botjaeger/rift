#!/bin/sh
# Rift plugin hook for Claude Code and Codex: tells the Rift pane the agent
# runs in what it is doing, as one OSC 777 notification titled
# rift://cli-agent whose body is a JSON object (see docs/features.md,
# "Agent plugins"). Outside Rift, or without jq, it does nothing.
# Rift 0.49 and later also get the event itself, shortened, for the agent
# view: OSC 777 titled rift://agent-view, in parts "<id>;<n>/<m>;<part>".
#
# Usage: rift-hook.sh <agent: claude|codex> <event>, the hook's JSON on stdin.
# Events: session_start prompt_submit tool_complete permission_request
# notification stop stop_failure session_end (Claude Code only).
# For the view alone: message_display tool_start tool_failure.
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

# the view's events: 0.49 is the first Rift that knows them
view=false
if [ "$rift_major" -gt 0 ] || [ "$rift_minor" -ge 49 ]; then
    view=true
fi

# The hook's JSON on stdin as the view's messages: only the fields the view
# reads, each text cut to the lines it shows (their real number goes along
# in rift_lines), in parts under 4 KiB. $1 = true: as the hook's answer
# {"terminalSequence": …}. The names and limits belong to
# crates/rift-core/src/agent_view.
# shellcheck disable=SC2016
view_messages() {
    jq -rc --arg agent "$agent" --arg pid "$$" --argjson wrap "$1" '
    def rows: split("\n") | until(length == 0 or (last | . != "" and . != "\r"); .[:-1]);
    # a line as a terminal leaves it: \r starts it again
    def line: rtrimstr("\r") | (if contains("\r") then split("\r") | last else . end) | .[0:401];
    def head(n): .[0:n] | map(line) | join("\n");
    def bytes: tojson | utf8bytelength;
    def fit(n): until(bytes <= n; .[0:(length * 3 / 4 | floor)]);
    def is_patch: type == "string" and startswith("*** Begin Patch");
    def signs: {
        added: (map(select(startswith("+"))) | length),
        removed: (map(select(startswith("-"))) | length)
    };

    def input($tool):
        if type == "string" then .[0:2000]
        elif type != "object" then null
        elif $tool == "Edit" or $tool == "MultiEdit" or $tool == "Write" or $tool == "NotebookEdit"
            then {file_path, notebook_path}
        elif $tool == "Task" or $tool == "Agent" then {description}
        elif $tool == "AskUserQuestion" then {}
        elif $tool == "TodoWrite"
            then {todos: [.todos[:20][]? | {status, content: (.content | tostring | .[0:401])}]}
        else to_entries[:12] | map(
            if .key == "command" and (.value | is_patch) then .value |= (rows | head(200))
            elif .key == "command" and (.value | type) == "array"
                then .value |= (.[:20] | map(tostring | .[0:2000]))
            elif (.value | type) == "string" then .value |= .[0:2000]
            elif (.value | type) == "object" or (.value | type) == "array" then empty
            else . end) | from_entries
        end;

    def response:
        if type == "string" then {output: .} | response
        elif type == "array" then {content: .} | response
        elif type != "object" then null
        elif .type == "image" then {type}
        elif (.file | type) == "object" then {type, file: (.file | {numLines})}
        elif .isImage == true then {isImage}
        else . as $r
        | with_entries(select(.value | type == "number" or type == "boolean"))
        + ({type, mode, codeText, backgroundTaskId} | map_values(strings | .[0:80]))
        + ([(.metadata | objects | .exit_code | numbers | {exit_code: .})][0] // {})
        + (if (.answers | type) == "object"
            then {answers: (.answers | to_entries[:10] | from_entries | map_values(tostring | .[0:401]))}
            else {} end)
        + (reduce ("aggregated_output", "output", "result", "content", "stdout", "stderr", "text", "message") as $k ({};
            ($r[$k] | if type == "array" then [.[] | objects | .text | strings] | join("\n") else . end) as $text
            | if ($text | type) != "string" or $text == "" then .
              else ($text | rows) as $rows
              | .[$k] = ($rows | head(if $k == "content" then 12 else 5 end))
              | .rift_lines[$k] = ($rows | length) end))
        | if ($r.structuredPatch | type) != "array" or ($r.structuredPatch | length) == 0 then .
          else ([$r.structuredPatch[] | .lines[]? | strings | select(startswith("\\") | not)]) as $all
          | .structuredPatch = (reduce ($r.structuredPatch[] | objects) as $h ({n: 0, out: []};
                if .n >= 60 then . else ($h.lines[0:60 - .n] | map(.[0:402])) as $l
                | .n += ($l | length)
                | .out += [{oldStart: $h.oldStart, newStart: $h.newStart, lines: $l}] end) | .out)
          | .rift_lines += ($all | signs + {patch: length}) end
        end;

    def parts: if utf8bytelength <= 3800 then .
        else (length / 2 | floor) as $half | (.[0:$half] | parts), (.[$half:] | parts) end;

    # a subagent has its own conversation
    select((.agent_id // "") == "")
    | . as $e
    | {agent: $agent, session_id, transcript_path, cwd, prompt_id, turn_id, hook_event_name,
       message_id, index, final, tool_name, tool_use_id}
    + (if (.prompt | type) == "string" then {prompt: (.prompt | fit(16000))} else {} end)
    + (if (.delta | type) == "string"
        then (.delta | fit(48000)) as $d | {delta: $d, cut: ($d != .delta)} else {} end)
    + (if (.last_assistant_message | type) == "string"
        then {last_assistant_message: (.last_assistant_message | fit(48000))} else {} end)
    + (if .tool_name != null then {tool_input: (.tool_name as $t | .tool_input | input($t))} else {} end)
    + (if .tool_response != null then {tool_response: (.tool_response | response)} else {} end)
    + (if (.error | type) == "string"
        then (.error | rows) as $rows | {error: ($rows | head(12)), rift_lines: {error: ($rows | length)}} else {} end)
    + (if (.error_details | type) == "string" then {error_details: .error_details[0:2000]} else {} end)
    | if ($e.tool_input | type) == "object" and ($e.tool_input.command | is_patch) and .tool_response != null
        then .tool_response.rift_lines += ($e.tool_input.command | rows
            | map(select(startswith("+") or startswith("-") or startswith(" "))) | signs + {patch: length})
        else . end
    | with_entries(select(.value != null))
    | if bytes > 60000 then walk(if type == "string" then .[0:200] else . end) else . end
    | tojson
    # DEL and C1 are the only controls JSON leaves as they are
    | if test("[\u007f-\u009f]") then gsub("[\u007f-\u009f]"; "") else . end
    | [parts] as $parts
    | "\($pid).\(now * 1000 | floor % 1000000000)" as $id
    | [range($parts | length) | "\u001b]777;notify;rift://agent-view;\($id);\(. + 1)/\($parts | length);\($parts[.])\u0007"]
    | add
    | if $wrap then {terminalSequence: .} else . end' 2>/dev/null
}

# Messages and tool starts come often, and the agent waits for each hook:
# nothing but the one jq. Claude Code writes the sequence itself.
case "$event" in
message_display | tool_start | tool_failure)
    if [ "$view" = false ]; then
        done_hook
    fi
    if [ "$agent" = claude ]; then
        view_messages true
        exit 0
    fi
    ;;
esac

# Write $1 to the terminal, and end the hook.
#
# Claude Code 2.1.141 and later write a hook's terminalSequence to the
# terminal themselves; elsewhere the hook writes to the terminal
emit() {
    version=$(printf '%s' "${CLAUDE_CODE_VERSION:-}" | grep -Eo '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1)
    if [ "$agent" = claude ] && [ -n "$version" ] && at_least "$version" 2.1.141; then
        jq -nc --arg seq "$1" '{terminalSequence: $seq}'
        exit 0
    fi
    if ! { printf '%s' "$1" >/dev/tty; } 2>/dev/null \
        && ! { [ "$agent" = codex ] && t=$(ancestor_tty) && printf '%s' "$1" >"$t"; } 2>/dev/null; then
        if [ "$agent" = claude ]; then
            jq -nc --arg seq "$1" '{terminalSequence: $seq}'
            exit 0
        fi
    fi
    done_hook
}
at_least() {
    # $1 >= $2, both x.y.z
    printf '%s\n%s\n' "$2" "$1" | sort -t. -k1,1n -k2,2n -k3,3n -C
}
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

if [ "$event" = tool_start ]; then
    seq=$(view_messages false)
    [ -n "$seq" ] || done_hook
    emit "$seq"
fi

input=$(cat)

view_seq=""
if [ "$view" = true ] && [ "$event" != notification ]; then
    view_seq=$(printf '%s' "$input" | view_messages false)
fi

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
        [ -n "$view_seq" ] || done_hook
        emit "$view_seq"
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
emit "$seq$view_seq"
