import { useApp } from "@/runtime";
import { AddComputerRow, HostRow } from "@/ui/HostRow";
import { Note } from "@/ui/Notice";
import { PageGroup, SettingsPage } from "@/ui/Rows";
import { onlineFirst } from "@/ui/settingsText";

/**
 * Settings › All Computers: Add a Computer, then every paired one, the connected first; each opens
 * its page. The list that switches computers is Home's sheet (switch-computer.tsx).
 */
export default function ComputersPage() {
  const s = useApp();
  return (
    <SettingsPage title="Computers" flush>
      <PageGroup>
        <AddComputerRow />
        {onlineFirst(s.hosts).map((h) => (
          <HostRow key={h.record.key} host={h} />
        ))}
      </PageGroup>
      {s.hosts.length === 0 ? <Note>No computer is paired yet. Add one with the code Rift shows under Settings › Remote access › Pair a phone.</Note> : null}
    </SettingsPage>
  );
}
