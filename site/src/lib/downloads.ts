// What each platform downloads and types, for the home page's Get Rift and the download page.
import { LAST_INTEL_URL, LAST_INTEL_VERSION, type Download, type Release } from './release';

export type Platform = 'mac' | 'linux' | 'win';
export interface Package extends Download {
  title: string;
}
export interface PlatformDownloads {
  id: Platform;
  label: string;
  needs: string;
  /** The first one is the platform's main download. */
  packages: [Package, ...Package[]];
  /** First launch, one line each; a line that starts with # is a comment. */
  code: string;
  /** HTML. */
  note: string;
}

export function downloads(r: Release): PlatformDownloads[] {
  const out: PlatformDownloads[] = [
    {
      id: 'mac',
      label: 'macOS',
      needs: '11 or newer, Apple silicon',
      packages: [
        { title: 'Disk image', ...r.macArm },
        { title: 'Tarball', ...r.tarMacArm },
      ],
      code: '# first launch: Done, then System Settings ›\n# Privacy & Security › Open Anyway, or\nxattr -dr com.apple.quarantine /Applications/Rift.app',
      note: `macOS 11 or newer, Apple silicon. Updates itself and keeps your shells running. Intel Macs: <a class="u" href="${LAST_INTEL_URL}">${LAST_INTEL_VERSION}</a> is their last release.`,
    },
    {
      id: 'linux',
      label: 'Linux',
      needs: 'x86_64, X11 or Wayland',
      packages: [
        { title: 'AppImage', ...r.appImage },
        { title: 'Debian, Ubuntu', ...r.deb },
        { title: 'Tarball', ...r.tarLinux },
      ],
      code: `chmod +x ${r.appImage.name}\n./${r.appImage.name}\n# Ubuntu 24.04 needs FUSE 2 first\nsudo apt install libfuse2t64\n# or, for the Debian package\nsudo apt install ./${r.deb.name}`,
      note: 'x86_64, X11 or Wayland, with a Vulkan, OpenGL or Mesa driver. The AppImage updates itself.',
    },
  ];
  if (r.windows)
    out.push({
      id: 'win',
      label: 'Windows',
      needs: '10 (1809) or newer, x64 and ARM',
      packages: [{ title: 'Zip', ...r.windows }],
      code: '# unzip, then run\nRift.exe\n# first launch: More info › Run anyway',
      note: 'Windows 10 (1809) or newer. The zip is not signed, so Windows asks once on the first launch (More info, then Run anyway). Rift updates itself afterwards.',
    });
  return out;
}
