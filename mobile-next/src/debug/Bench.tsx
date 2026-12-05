import { StatusBar } from "expo-status-bar";
import { useEffect, useRef, useState } from "react";
import { Pressable, StyleSheet, Text, View } from "react-native";
import ConnectionDebug from "./ConnectionDebug";
import { RiftTermView, type FrameStats, type RiftTermViewRef } from "../../modules/rift-term";
import { mono } from "@/ui/theme";

// Batch 1 spike: the native terminal view over a 5000-row busy document.
// Tapping the stats stalls every frame by 40 ms (and again turns it off):
// the negative control for the slow-frame and hitch counters. The last
// touch event (copy, link, tapped cell) shows under the stats; holding
// the stats copies the screen; tapping the last event switches to the
// Light Default palette (crates/rift-core/src/theme/light-default.toml).
const LIGHT =
  "#111111 #ffffff #00c2ff #707070 #76a7fa66 " +
  "#212121 #c30771 #10a778 #a89c14 #008ec4 #523c79 #20a5ba #e0e0e0 " +
  "#212121 #fb007a #5fd7af #f3e430 #20bbfc #6855de #4fb8cc #f1f1f1";

// The Connection debug screen (batch 3) or the batch 1 spike: the toggle at
// the top left; the Connection screen opens by itself when the Mac serves a
// pairing link (pair.json, the iOS simulator).
export default function Bench() {
  const [conn, setConn] = useState(false);
  useEffect(() => {
    fetch("http://127.0.0.1:8765/pair.json")
      .then((r) => r.ok && setConn(true))
      .catch(() => {});
  }, []);
  return (
    <View style={styles.root}>
      <StatusBar style="light" />
      <Pressable style={styles.toggle} onPress={() => setConn((c) => !c)} accessibilityRole="button">
        <Text style={styles.statsText}>{conn ? "Demo" : "Connection"}</Text>
      </Pressable>
      {conn ? <ConnectionDebug /> : <Spike />}
    </View>
  );
}

function Spike() {
  const [stats, setStats] = useState<FrameStats | null>(null);
  const [stall, setStall] = useState(0);
  const [last, setLast] = useState("");
  const term = useRef<RiftTermViewRef>(null);
  const [light, setLight] = useState(false);
  const [fullScreen, setFullScreen] = useState(false);
  const wheel = useRef({ total: 0, messages: 0 });
  return (
    <View style={styles.term}>
      <RiftTermView
        ref={term}
        palette={light ? LIGHT : undefined}
        style={styles.term}
        demoRows={5000}
        demoFullScreen={fullScreen}
        debugStallMs={stall}
        onStats={(e) => setStats(e.nativeEvent)}
        onCopy={(e) => setLast(`copied ${JSON.stringify(e.nativeEvent.text.slice(0, 40))}`)}
        onLink={(e) => setLast(`link ${e.nativeEvent.url}`)}
        onTapCell={(e) =>
          setLast(
            `${e.nativeEvent.fullScreen ? "click" : "tap"} row ${e.nativeEvent.row} col ${e.nativeEvent.col}`,
          )
        }
        onWheel={(e) => {
          const w = wheel.current;
          w.total += e.nativeEvent.lines;
          w.messages += 1;
          setLast(`wheel ${e.nativeEvent.lines} · total ${w.total} in ${w.messages}`);
        }}
      />
      <Pressable
        style={styles.fullScreen}
        accessibilityRole="button"
        accessibilityLabel="full-screen program"
        onPress={() => setFullScreen((f) => !f)}
      >
        <Text style={styles.statsText}>{fullScreen ? "leave full screen" : "full screen"}</Text>
      </Pressable>
      {stats && (
        <Pressable
          style={styles.stats}
          accessibilityRole="button"
          accessibilityLabel="frame stats"
          onPress={() => setStall((s) => (s ? 0 : 40))}
          onLongPress={() => term.current?.copyScreen()}
        >
          <Text style={styles.statsText}>
            {`${Math.round(stats.fps)} Hz · drawn ${stats.frames} · slow ${stats.slow} · max ${stats.maxMs.toFixed(1)} ms · hitches ${stats.hitches}/${stats.scrollTicks}${stall ? ` · stall ${stall} ms` : ""}`}
          </Text>
          {last ? (
            <Text style={styles.statsText} onPress={() => setLight((l) => !l)}>
              {last}
            </Text>
          ) : null}
        </Pressable>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: "#050505" },
  toggle: { alignSelf: "flex-start", padding: 6 },
  term: { flex: 1 },
  stats: {
    position: "absolute",
    top: 56,
    right: 8,
    backgroundColor: "#000000cc",
    padding: 4,
  },
  statsText: { fontFamily: mono, color: "#19aad8", fontSize: 11 },
  fullScreen: { position: "absolute", bottom: 40, right: 8, backgroundColor: "#000000cc", padding: 6 },
});
