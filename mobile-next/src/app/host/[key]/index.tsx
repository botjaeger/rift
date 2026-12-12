import { Redirect, useLocalSearchParams } from "expo-router";

/**
 * A computer's old page (rift://host/<key>): that computer's Tabs sheet (with its state and Try
 * again when it cannot be reached). Its alerts switch is on the computer's settings page
 * (Computers › the computer).
 */
export default function HostRedirect() {
  const { key } = useLocalSearchParams<{ key: string }>();
  return <Redirect href={{ pathname: "/tabs", params: { key } }} />;
}
