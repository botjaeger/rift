import { useRouter } from "expo-router";
import { useMemo } from "react";
import { ScrollView } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { parseChangelog } from "@/changelog";
import { CHANGELOG } from "@/changelog.data";
import { ReleaseList } from "@/ui/ReleaseNotes";
import { PageHeader } from "@/ui/Screen";
import { makeStyles } from "@/ui/theme";

/** Settings › About Rift › Earlier versions (and rift://changelog): every release's notes, newest first, each named. */
export default function ChangelogScreen() {
  const styles = useStyles();
  const router = useRouter();
  const insets = useSafeAreaInsets();
  const releases = useMemo(() => parseChangelog(CHANGELOG, true), []);
  return (
    <>
      <PageHeader
        title="What’s new"
        back={() => (router.canGoBack() ? router.back() : router.replace("/about"))}
        backLabel="Back"
      />
      <ScrollView style={styles.fill} contentContainerStyle={[styles.content, { paddingBottom: insets.bottom + 24 }]}>
        <ReleaseList releases={releases} named />
      </ScrollView>
    </>
  );
}

const useStyles = makeStyles((colors) => ({
  fill: { flex: 1, backgroundColor: colors.bg },
  content: { paddingHorizontal: 20, paddingTop: 4 },
}));
