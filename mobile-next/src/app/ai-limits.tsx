import { useLocalSearchParams } from "expo-router";
import { AiLimitsSheet } from "@/ui/AiLimitsSheet";

/** The AI limits of a computer over what is open: where an AI limit's alert leads. params: `key`. */
export default function AiLimitsScreen() {
  const { key } = useLocalSearchParams<{ key: string }>();
  return <AiLimitsSheet hostKey={key} />;
}
