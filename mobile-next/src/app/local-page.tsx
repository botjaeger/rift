import { useLocalSearchParams, useRouter } from "expo-router";
import { useEffect, useMemo, useRef, useState } from "react";
import { View } from "react-native";
import { canOperate, hasFeature } from "@/fleet";
import { useApp } from "@/runtime";
import { tunnelAvailable } from "@/tunnel";
import { openPort } from "@/tunnel/open";
import { localLinksIn } from "@/tunnel/url";
import { Button } from "@/ui/Button";
import { Field } from "@/ui/Field";
import { Note } from "@/ui/Notice";
import { NavRow, PageGroup, RowCard, RowStack } from "@/ui/Rows";
import { SheetFrame } from "@/ui/SheetFrame";
import { makeStyles } from "@/ui/theme";

/** How far back in the open pane the sheet looks for pages it printed. */
const RECENT_BLOCKS = 6;

/**
 * Open a local page (from the computer menu): a page served on the computer's `localhost`
 * opens in the browser sheet through the tunnel (feature `tunnel`, src/tunnel). The pages the
 * open pane printed come first (a dev server's "Local: http://localhost:5173/"), then any port.
 */
export default function LocalPageSheet() {
  const { key } = useLocalSearchParams<{ key: string }>();
  const router = useRouter();
  const styles = useStyles();
  const s = useApp();
  const host = s.hosts.find((h) => h.record.key === key);
  const name = host?.record.name ?? "";
  const online = host?.conn.status === "open";
  const [port, setPort] = useState("");
  // closed by then (a lost connection), going back would leave the pane instead
  const shown = useRef(true);
  useEffect(
    () => () => {
      shown.current = false;
    },
    [],
  );
  const pane = s.pane?.host === key ? s.pane : null;
  const found = useMemo(() => {
    if (!pane) return [];
    const blocks = pane.state?.blocks.slice(-RECENT_BLOCKS).reverse() ?? [];
    const screen = pane.screen?.text ?? "";
    return localLinksIn([screen, ...blocks.map((b) => b.output)]);
  }, [pane]);
  const n = Number(port);
  const valid = /^\d{1,5}$/.test(port) && n >= 1 && n <= 65535;
  // The sheet stays under the browser and closes once it does: iOS presents the browser over the
  // topmost screen, and a sheet closed first (still dismissing) took the browser down with it.
  const open = (p: number, path = "/") => {
    void openPort(key, p, path).then(() => {
      if (shown.current) router.back();
    });
  };

  let body;
  let footer = null;
  // what stops it, as the boards' note (LocalPageOffline, ViewOnly, OldRift): the sheet as tall as the note
  const blocked = (text: string, tone: "dim" | "red" = "dim") => <Note tone={tone} style={styles.blocked}>{text}</Note>;
  if (!host) body = blocked("Computer not found.", "red");
  else if (!online) body = blocked(`${name} is offline. Open this again when it is back.`);
  else if (!canOperate(host)) body = blocked("This device can only view; it cannot open the computer's pages.");
  else if (!hasFeature(host, "tunnel")) body = blocked(`Update Rift on ${name} to open its local pages here.`);
  else if (!tunnelAvailable) body = blocked("Update this app to open the computer's local pages.");
  else {
    body = (
      <>
        {found.length > 0 ? (
          <PageGroup title="In this pane" bare>
            <RowStack>
              {found.map((l) => (
                // the board: the address and its path in JetBrains Mono, "/" shown too; each its own card (R13)
                <RowCard key={l.port}>
                  <NavRow first monoLabel monoValue label={`localhost:${l.port}`} value={l.path} hint={`Opens ${l.url}`} onPress={() => open(l.port, l.path)} />
                </RowCard>
              ))}
            </RowStack>
          </PageGroup>
        ) : null}
        <PageGroup title="Port" bare footer={`Opens http://localhost:PORT of ${name} in the browser. It reaches what runs on ${name}, nothing else on its network.`}>
          <View style={styles.field}>
            <Field
              icon="globe"
              mono
              label="Port"
              value={port}
              onChangeText={(t) => setPort(t.replace(/\D/g, "").slice(0, 5))}
              placeholder="5173"
              keyboardType="number-pad"
              returnKeyType="go"
              onSubmitEditing={() => valid && open(n)}
            />
          </View>
        </PageGroup>
      </>
    );
    footer = <Button label={valid ? `Open localhost:${n}` : "Open"} variant="primary" disabled={!valid} onPress={() => open(n)} />;
  }

  return (
    <SheetFrame
      board={footer === null ? "localPageBlocked" : "localPage"}
      title="Open a local page"
      subtitle={name ? `On ${name}` : "Computer not found"}
      onClose={() => router.back()}
      footer={footer}
      bodyStyle={styles.body}
    >
      {body}
    </SheetFrame>
  );
}

// the boards: lists 12 in from the sheet's edge; the field 4 further (16, the board's PORT field);
// a blocking note 20 in, 6 over
const useStyles = makeStyles(() => ({
  body: { paddingHorizontal: 16 },
  field: {},
  blocked: { paddingHorizontal: 4, paddingTop: 6 },
}));
