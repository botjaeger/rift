/**
 * Opening a link tapped in a pane: one on the computer itself (`http://localhost:5173`) goes
 * through the tunnel when the computer serves it to this phone (src/tunnel), anything else to
 * the system as before.
 */

import { Alert, Linking } from "react-native";
import { canTunnel } from "../fleet";
import { fleet } from "../runtime";
import { NOT_CONNECTED, openLocal, tunnelAvailable } from "./index";
import { localUrl } from "./url";

let opening = false;

function trouble(why: string): void {
  Alert.alert("Couldn't open the page", why);
}

/** Whether `url` opens through the tunnel from the pane on show (else the system opens it). */
export function opensThroughTunnel(url: string): boolean {
  const host = fleet.paneHost;
  return tunnelAvailable && localUrl(url) !== null && host !== null && canTunnel(fleet.host(host));
}

/** Open `url` from the pane on show: the computer's own pages through the tunnel. */
export function openLink(url: string): void {
  const local = localUrl(url);
  const host = fleet.paneHost;
  if (!local || !host || !opensThroughTunnel(url)) {
    void Linking.openURL(url);
    return;
  }
  void openPort(host, local.port, local.path);
}

/**
 * Open `localhost:port` + `path` of computer `host` in the browser sheet; resolves once the
 * browser has closed again (at once when one is already open).
 */
export function openPort(host: string, port: number, path = "/"): Promise<void> {
  if (opening) return Promise.resolve();
  // out of reach: the alert alone (the LocalPageAlert board), not a browser over it on a blank page
  if (fleet.tunnelTarget(host) === null) {
    trouble(NOT_CONNECTED);
    return Promise.resolve();
  }
  opening = true;
  return openLocal(port, path, () => fleet.tunnelTarget(host), trouble)
    .catch((e: unknown) => trouble(e instanceof Error ? e.message : String(e)))
    .finally(() => {
      opening = false;
    });
}
