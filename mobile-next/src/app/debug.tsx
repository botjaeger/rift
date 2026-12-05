// The benches (rift://debug): the batch 1 renderer spike and the Connection
// debug screen the verification scripts drive (src/debug), under the app's header.
import { router } from "expo-router";
import { View } from "react-native";
import Bench from "@/debug/Bench";
import { PageHeader } from "@/ui/Screen";

export default function Debug() {
  return (
    <View style={{ flex: 1, backgroundColor: "#050505" }}>
      <PageHeader title="Benches" back={() => (router.canGoBack() ? router.back() : router.replace("/"))} />
      <Bench />
    </View>
  );
}
