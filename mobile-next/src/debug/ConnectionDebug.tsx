// Connection debug screen: pairs with a desktop from a pairing link, follows
// the first pane of its topology into a RiftTermView, and shows the
// connection's state and events. The link comes from pair.json on the Mac
// (http://127.0.0.1:8765 on the iOS simulator) or is typed into the field.
// Every event and, every 2 s, the terminal's digest go to the console
// (`rift-conn …`) for the verification scripts.
import { useEffect, useRef, useState } from "react";
import { findNodeHandle, Platform, Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { RiftTermView } from "../../modules/rift-term";
import { Connection, type ConnEvent, type ConnState, newIdentity, parseLink } from "../../modules/rift-term/connection";
import { mono } from "@/ui/theme";

const PAIR_URL = "http://127.0.0.1:8765/pair.json";

export default function ConnectionDebug() {
  const [link, setLink] = useState("");
  const [state, setState] = useState<ConnState | null>(null);
  const [pane, setPane] = useState<number | null>(null);
  const [log, setLog] = useState<string[]>([]);
  const [error, setError] = useState("");
  const conn = useRef<Connection | null>(null);
  const term = useRef(null);
  const ids = useRef(0);

  const connect = (text: string = link) => {
    const l = parseLink(text.trim());
    if (!l) {
      setError("not a pairing link");
      return;
    }
    conn.current?.close();
    const id = newIdentity();
    const onEvent = (e: ConnEvent) => {
      if (e.e === "state") {
        setState(e.state);
        const rtt = e.state.paths.find((p) => p.latencyMs != null)?.latencyMs ?? null;
        console.log(`rift-conn state ${e.state.status} attempt=${e.state.attempt} retryInMs=${e.state.retryInMs} error=${e.state.error} failure=${e.state.failure} rtt=${rtt}`);
        return;
      }
      if (e.e === "msg") {
        const m = e.msg;
        if (m.t === "topology") {
          const first = (m as { windows?: { tabs?: { panes?: { id?: unknown }[] }[] }[] }).windows?.[0]?.tabs?.[0]?.panes?.[0]?.id;
          if (typeof first === "number") setPane((p) => p ?? first);
        }
        console.log(`rift-conn msg ${JSON.stringify(m).slice(0, 300)}`);
        setLog((g) => [`${m.t}`, ...g].slice(0, 8));
        return;
      }
      if (e.e === "echo") {
        console.log(`rift-conn echo ${e.what} ms=${e.ms}`);
        setLog((g) => [`${e.what} ${e.ms} ms`, ...g].slice(0, 8));
        return;
      }
      console.log(`rift-conn ${JSON.stringify(e).slice(0, 300)}`);
      setLog((g) => [e.e, ...g].slice(0, 8));
    };
    try {
      conn.current = new Connection(
        {
          addresses: l.addresses,
          relay: l.relay,
          identity: id.private,
          gatewayKey: l.key,
          hello: { name: `Rift Next ${Platform.OS}`, platform: Platform.OS, pair: l.secret },
        },
        onEvent,
      );
      conn.current.start();
      // a ping a second: the round trip beside Typing to screen
      conn.current.setProbing(true);
      setError("");
    } catch (e) {
      setError(String(e));
    }
  };

  // the link from the Mac, where the simulator can reach it, connects at once
  const connectRef = useRef(connect);
  useEffect(() => {
    connectRef.current = connect;
  });
  useEffect(() => {
    if (Platform.OS !== "ios") return;
    fetch(PAIR_URL)
      .then((r) => r.json())
      .then((j: { link: string }) => {
        setLink((l) => l || j.link);
        connectRef.current(j.link);
      })
      .catch(() => {});
  }, []);

  // follow the first pane into the view
  useEffect(() => {
    const c = conn.current;
    const tag = findNodeHandle(term.current);
    if (!c || pane == null || tag == null) return;
    c.attach(pane, tag).then((ok) => {
      console.log(`rift-conn attach pane=${pane} ok=${ok}`);
      c.follow(pane);
    });
  }, [pane]);

  useEffect(() => {
    const t = setInterval(() => {
      if (conn.current && pane != null) {
        console.log(`rift-conn digest pane=${pane} ${conn.current.digest(pane)}`);
      }
    }, 2000);
    return () => clearInterval(t);
  }, [pane]);

  useEffect(() => () => conn.current?.close(), []);

  const s = state;
  return (
    <View style={styles.root}>
      <View style={styles.bar}>
        <TextInput
          style={styles.input}
          value={link}
          onChangeText={setLink}
          placeholder="rift-remote://pair?…"
          placeholderTextColor="#707070"
          autoCapitalize="none"
          autoCorrect={false}
          accessibilityLabel="pairing link"
        />
        <Pressable style={styles.button} onPress={() => connect()} accessibilityRole="button" accessibilityLabel="Connect">
          <Text style={styles.text}>Connect</Text>
        </Pressable>
        <Pressable
          style={styles.button}
          onPress={() => conn.current?.restart(false)}
          accessibilityRole="button"
          accessibilityLabel="Try again"
        >
          <Text style={styles.text}>Try again</Text>
        </Pressable>
        <Pressable
          style={styles.button}
          onPress={() => {
            if (pane == null) return;
            const ok = conn.current?.send({ t: "text", id: `t${++ids.current}`, pane, text: "x" });
            console.log(`rift-conn typed sent=${ok}`);
          }}
          accessibilityRole="button"
          accessibilityLabel="type x"
        >
          <Text style={styles.text}>x</Text>
        </Pressable>
      </View>
      <Text style={styles.text} accessibilityLabel="connection status">
        {s
          ? `${s.status}${s.path ? ` · ${s.path.kind}` : ""} · attempt ${s.attempt}${s.retryInMs != null ? ` · retry ${s.retryInMs} ms` : ""}${s.failure ? ` · ${s.failure}` : ""}${s.error ? ` · ${s.error}` : ""}`
          : error || "not connected"}
        {pane != null ? ` · pane ${pane}` : ""}
      </Text>
      <Text style={styles.dim} numberOfLines={1}>
        {log.join(" · ")}
      </Text>
      <RiftTermView
        ref={term}
        style={styles.term}
        // a full-screen program's wheel and clicks go to the program on the desktop
        onWheel={(e) => {
          if (pane == null) return;
          const lines = e.nativeEvent.lines;
          const ok = conn.current?.send({ t: "scroll", id: `s${++ids.current}`, pane, lines });
          console.log(`rift-conn scroll lines=${lines} sent=${ok}`);
        }}
        onTapCell={(e) => {
          const { row, col, fullScreen } = e.nativeEvent;
          if (pane == null || !fullScreen || row < 0) return;
          const ok = conn.current?.send({ t: "mouse", id: `m${++ids.current}`, pane, col, row });
          console.log(`rift-conn mouse row=${row} col=${col} sent=${ok}`);
        }}
      />
    </View>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: "#050505" },
  bar: { flexDirection: "row", gap: 6, padding: 6 },
  input: { flex: 1, fontFamily: mono, color: "#e0e0e0", borderColor: "#333", borderWidth: 1, paddingHorizontal: 6, fontSize: 11 },
  button: { backgroundColor: "#1d3b4a", paddingHorizontal: 10, justifyContent: "center" },
  text: { fontFamily: mono, color: "#19aad8", fontSize: 11, paddingHorizontal: 6 },
  dim: { fontFamily: mono, color: "#707070", fontSize: 10, paddingHorizontal: 6 },
  term: { flex: 1 },
});
