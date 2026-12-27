import { useRouter } from "expo-router";
import { View } from "react-native";
import { roundTrip } from "@/computers";
import type { HostView } from "@/fleet";
import { refusal } from "@/ui/connStatus";
import { spokenLabel } from "@/ui/format";
import { hostDot } from "@/ui/hostDot";
import { RefusedPill } from "@/ui/RefusedPill";
import { NavRow, RowCard, RowGlyph } from "@/ui/Rows";
import { hostValue } from "@/ui/settingsText";
import { makeStyles, space, useColors } from "@/ui/theme";

/**
 * A computer in Settings' lists: its icon in its state's colour, its name and round trip, opening
 * its page. One that refused this phone says so in red instead; that word opens Connection.
 */
export function HostRow({ host }: { host: HostView }) {
  const colors = useColors();
  const styles = useStyles();
  const router = useRouter();
  const { key, name } = host.record;
  const refused = refusal(host.conn);
  const value = hostValue(host.conn, roundTrip(host.conn));
  return (
    <RowCard>
      <View style={styles.row}>
        <View style={styles.main}>
          <NavRow
            label={name}
            value={refused ? undefined : value.text}
            monoValue={value.mono}
            chevron={!refused}
            accessibilityLabel={refused ? spokenLabel(name, "Can’t connect to it") : undefined}
            hint="Opens its settings"
            leading={<RowGlyph name="computer" tint={colors[hostDot(host)]} />}
            onPress={() => router.push({ pathname: "/computer", params: { key } })}
          />
        </View>
        {refused ? (
          <View style={styles.refused}>
            <RefusedPill word={refused} name={name} onPress={() => router.push({ pathname: "/connection", params: { key } })} />
          </View>
        ) : null}
      </View>
    </RowCard>
  );
}

/** Add a computer by its code or by its link: the same rows wherever computers are listed. */
export function AddComputerRow() {
  const colors = useColors();
  const router = useRouter();
  return (
    <>
      <RowCard>
        <NavRow
          label="Add a Computer"
          leading={<RowGlyph name="add" tint={colors.accent} />}
          chevron={false}
          hint="Opens the camera to scan the code on your computer"
          onPress={() => router.push("/scan")}
        />
      </RowCard>
      <RowCard>
        <NavRow
          label="Paste a Pairing Link"
          leading={<RowGlyph name="paste" tint={colors.accent} />}
          chevron={false}
          hint="Adds a computer by the link under its code"
          onPress={() => router.push("/add")}
        />
      </RowCard>
    </>
  );
}

const useStyles = makeStyles(() => ({
  row: { flexDirection: "row", alignItems: "center" },
  main: { flex: 1, minWidth: 0 },
  refused: { marginRight: space.lg },
}));
