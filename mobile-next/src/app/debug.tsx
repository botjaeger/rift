// The benches (rift://debug): the batch 1 renderer spike and the Connection
// debug screen the verification scripts drive (src/debug), under the app's header,
// on the theme's ground.
import { router } from "expo-router";
import { View } from "react-native";
import Bench from "@/debug/Bench";
import { PageHeader } from "@/ui/Screen";
import { useColors } from "@/ui/theme";

export default function Debug() {
  const colors = useColors();
  return (
    <View style={{ flex: 1, backgroundColor: colors.bg }}>
      <PageHeader title="Benches" back={() => (router.canGoBack() ? router.back() : router.replace("/"))} />
      <Bench />
    </View>
  );
}
