#!/usr/bin/env bash
# Runs vtebench (https://github.com/alacritty/vtebench) in the terminal you start it from, the way
# the numbers on Rift's performance page were measured: 12 tests, 3 rounds, a window of 120 x 40.
# Run it once in each terminal you want to compare, and leave the window alone meanwhile (about a
# minute after the first build). Needs git and Rust (cargo).
#
#   bash compare.sh                    run the tests, then print the medians
#   bash compare.sh --summary FILE...  print the medians of results you already have
set -euo pipefail

COMMIT=ead80032e57dee2e75f0b51f2ea67528647d9944
ROUNDS=3
WORK="${RIFT_BENCH_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/rift-vtebench}"

# Milliseconds to take in 1 MiB: the median of each round, then the median of the rounds.
summary() {
  awk -F'[ ]' '
    function median(a, n,   i, j, t) {
      for (i = 2; i <= n; i++) { t = a[i]; for (j = i - 1; j > 0 && a[j] > t; j--) a[j + 1] = a[j]; a[j + 1] = t }
      return n % 2 ? a[(n + 1) / 2] : (a[n / 2] + a[n / 2 + 1]) / 2
    }
    function round_ends(   i, k, v) {
      for (i = 1; i <= cols; i++) if (count[i]) {
        for (k = 1; k <= count[i]; k++) v[k] = sample[i, k]
        per_round[name[i], ++rounds[name[i]]] = median(v, count[i])
        count[i] = 0
      }
    }
    FNR == 1 { round_ends(); cols = NF; for (i = 1; i <= NF; i++) { name[i] = $i; if ($i != "" && !seen[$i]++) order[++tests] = $i }; next }
    { for (i = 1; i <= NF; i++) if (name[i] != "" && $i ~ /^[0-9.]+$/) sample[i, ++count[i]] = $i + 0 }
    END {
      round_ends()
      if (!tests) { print "no results" > "/dev/stderr"; exit 1 }
      for (t = 1; t <= tests; t++) {
        n = rounds[order[t]]
        if (!n) continue
        for (k = 1; k <= n; k++) v[k] = per_round[order[t], k]
        m = median(v, n)
        printf "%-32s %7.1f ms\n", order[t], m
        logs += log(m < 0.5 ? 0.5 : m); shown++
      }
      printf "%-32s %7.1f ms\n", "geometric mean", exp(logs / shown)
    }' "$@"
}

if [ "${1:-}" = --summary ]; then
  shift
  [ $# -gt 0 ] || { echo "usage: compare.sh --summary FILE..." >&2; exit 2; }
  summary "$@"
  exit
fi

for tool in git cargo; do
  command -v "$tool" > /dev/null || { echo "compare.sh needs $tool" >&2; exit 1; }
done
[ -t 0 ] && [ -t 1 ] || { echo "Run compare.sh in a terminal window, not through a pipe." >&2; exit 1; }
size=$(stty size)
if [ "$size" != "40 120" ]; then
  echo "The window has ${size% *} rows and ${size#* } columns. Make it 40 rows by 120 columns, then run this again." >&2
  exit 1
fi

if [ ! -d "$WORK/src/.git" ]; then
  mkdir -p "$WORK"
  git clone --quiet https://github.com/alacritty/vtebench "$WORK/src"
fi
git -C "$WORK/src" checkout --quiet --force "$COMMIT"
# macOS pads the output of ps, and seven of the tests then look for a terminal that does not exist.
for file in "$WORK"/src/benchmarks/*/*; do
  # shellcheck disable=SC2016 # the $$ is the benchmark's own
  sed 's/\$(ps -o tty= -p \$\$)/$(ps -o tty= -p $$ | tr -d " ")/' "$file" > "$WORK/fixed"
  cat "$WORK/fixed" > "$file" # keeps the file executable
done
cargo build --quiet --release --manifest-path "$WORK/src/Cargo.toml"

out="$WORK/results/$(date +%Y%m%d-%H%M%S)-${TERM_PROGRAM:-terminal}"
mkdir -p "$out"
for ((round = 1; round <= ROUNDS; round++)); do
  "$WORK/src/target/release/vtebench" --silent --benchmarks "$WORK/src/benchmarks" --max-secs 1 --dat "$out/$round.dat"
done
printf '\033[2J\033[H'
summary "$out"/*.dat
echo "Results: $out"
