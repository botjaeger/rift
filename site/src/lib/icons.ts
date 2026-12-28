// The Paper icon set: 24 px grid, 1.5 px line (the phone app's is mobile-next/src/ui/Icon.tsx).
export const ICONS = {
  search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>',
  chevron: '<path d="M6 9l6 6 6-6"/>',
  list: '<path d="M4 7h16M4 12h16M4 17h16"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  computer: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M2 20h20"/>',
  relay: '<circle cx="6" cy="18" r="2.5"/><circle cx="18" cy="6" r="2.5"/><path d="M8.5 16.5C11 14 13 10 15.5 7.5"/>',
  phone: '<rect x="7" y="2.5" width="10" height="19" rx="2"/><path d="M11 18.5h2"/>',
  download: '<path d="M12 4v11M7 10.5l5 5 5-5M5 20h14"/>',
} as const;
export type IconName = keyof typeof ICONS;
