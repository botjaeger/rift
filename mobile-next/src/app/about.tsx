import Constants from "expo-constants";
import * as Updates from "expo-updates";
import { useRouter } from "expo-router";
import { useMemo } from "react";
import { Text, View } from "react-native";
import { parseChangelog } from "@/changelog";
import { CHANGELOG } from "@/changelog.data";
import { APP_UPDATE } from "@/release";
import { fleet, updateChecks, useApp, useUpdateChecks } from "@/runtime";
import { Button } from "@/ui/Button";
import { appVersionText } from "@/ui/format";
import { Note } from "@/ui/Notice";
import { ReleaseList } from "@/ui/ReleaseNotes";
import { NavRow, PageGroup, RowCard, SettingsPage, SwitchRow } from "@/ui/Rows";
import { SaveError } from "@/ui/SaveError";
import { updateLine } from "@/ui/settingsText";
import { font, makeStyles } from "@/ui/theme";

/** The releases shown here; Earlier versions lists them all. */
const SHOWN_RELEASES = 3;

/**
 * Settings › About Rift: the build and the over-the-air update it runs, the update checks (by
 * hand, and by itself at launch and every 15 minutes), a downloaded update's restart, then the
 * newest releases' notes, with the rest a page further.
 */
export default function AboutScreen() {
  const styles = useStyles();
  const router = useRouter();
  const auto = useApp().settings.autoUpdate;
  const { currentlyRunning, isUpdatePending } = Updates.useUpdates();
  const check = useUpdateChecks();
  const version = appVersionText(Constants.expoConfig?.version ?? "?", {
    enabled: Updates.isEnabled,
    embedded: currentlyRunning.isEmbeddedLaunch,
    createdAt: currentlyRunning.createdAt ?? null,
    update: APP_UPDATE,
  });
  const line = updateLine(check, isUpdatePending);
  const busy = check.state === "checking" || check.state === "downloaded";
  const releases = useMemo(() => parseChangelog(CHANGELOG, true), []);
  return (
    <SettingsPage title="About" notice={<SaveError />} flush>
      <View style={styles.top}>
        <PageGroup>
          <RowCard>
            <NavRow label="Version" value={version} monoValue />
          </RowCard>
          {updateChecks.enabled ? (
            <>
              <RowCard>
                <NavRow
                  label="Check for updates"
                  value={line.value}
                  chevron={false}
                  hint="Looks for an update and downloads it"
                  // an update already here needs the restart, not another check
                  disabled={busy || isUpdatePending}
                  onPress={() => void updateChecks.run()}
                />
              </RowCard>
              <RowCard>
                <SwitchRow label="Check automatically" value={auto} onChange={(v) => void fleet.updateSettings({ autoUpdate: v })} />
              </RowCard>
            </>
          ) : null}
        </PageGroup>
        {line.detail ? <Note tone={line.failed ? "red" : "dim"}>{line.detail}</Note> : null}
        {isUpdatePending ? (
          <Button label="Restart now" variant="primary" accessibilityHint="Restarts the app on the downloaded update" onPress={() => void Updates.reloadAsync()} />
        ) : null}
      </View>
      <View>
        <Text style={styles.heading} accessibilityRole="header">
          What’s new
        </Text>
        <ReleaseList releases={releases.slice(0, SHOWN_RELEASES)} named />
      </View>
      {releases.length > SHOWN_RELEASES ? (
        <PageGroup>
          <RowCard>
            <NavRow label="Earlier versions" onPress={() => router.push("/changelog")} />
          </RowCard>
        </PageGroup>
      ) : null}
    </SettingsPage>
  );
}

const useStyles = makeStyles((colors) => ({
  top: { gap: 12 },
  heading: { ...font.name, color: colors.textBright },
}));
