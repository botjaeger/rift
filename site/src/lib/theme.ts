export const PAPER = { dark: '#1C1B18', light: '#F6F3EC' } as const;

export function paintTheme(theme: 'dark' | 'light') {
  document.documentElement.dataset.theme = theme;
  document.querySelector('meta[name="theme-color"]')?.setAttribute('content', PAPER[theme]);
}
