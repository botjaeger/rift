import { Redirect, useLocalSearchParams } from "expo-router";

/**
 * A computer's old page (rift://host/<key>): the All tabs sheet, where the computer is a group
 * with its state and its fix (the UxTabs board). Its alerts switch is on the computer's settings
 * page (Computers › the computer).
 */
export default function HostRedirect() {
  const { key } = useLocalSearchParams<{ key: string }>();
  return <Redirect href={{ pathname: "/tabs", params: { key } }} />;
}
